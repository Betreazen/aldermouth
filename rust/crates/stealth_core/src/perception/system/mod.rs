//! Такт восприятия в ядре: слух, зрение и тела наблюдателей по плану.
//!
//! Порядок такта:
//! 1. шумы такта — всем активным наблюдателям, в очередь раздражителей (луч глушения — канал
//!    `Hearing`, от шума к уху);
//! 2. план обновлений по кругу (`sensor_update_hz` каждому; потолок за такт — только предохранитель);
//! 3. каждый наблюдатель из плана смотрит на цели (до луча — отбор по дальности и зоне зрения, луч —
//!    канал `Vision`, от глаза к точке) и обновляет осведомлённость накопленным.
//!
//! Состояние наблюдателя ([`ObserverMind`]) хранит вызывающий: — тень `StealthDirector`, с
//! агент `World`. Откуда пришли позы, цели и шумы, такт не знает.

mod rays;

use std::collections::BTreeSet;
use std::fmt;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use self::rays::RayBudget;
use crate::awareness::{AwarenessModel, AwarenessSnapshot, AwarenessState, Stimulus};
use crate::config::{GameTuning, PerceptionProfile, TargetKind, TargetProfile, VisionTuning};
use crate::hearing;
use crate::noise::{Noise, NoiseMeaning};
use crate::perception::bodies;
use crate::scheduler::RoundRobinScheduler;
use crate::traversal::{LineChannel, SpatialQuery};
use crate::vision::{self, Eye, VisibleSample};
use crate::world::ArchetypeId;

/// Кто наблюдает. В — id датчика Godot, — индекс агента `World`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ObserverId(pub u64);

/// Что можно увидеть: игрок или тело. Тело наблюдатель запоминает по этому id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TargetId(pub i64);

/// Память восприятия одного наблюдателя между тактами.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ObserverMind {
    model: AwarenessModel,
    /// Раздражители с прошлого обновления (услышанное между обновлениями).
    pending: Vec<Stimulus>,
    /// Время мира прошлого обновления, с.
    last_update: Option<f64>,
    known_bodies: BTreeSet<TargetId>,
}

impl ObserverMind {
    pub fn snapshot(&self) -> AwarenessSnapshot {
        self.model.snapshot()
    }

    /// Видел ли наблюдатель это тело (второй раз тело тревоги не поднимает).
    pub fn knows_body(&self, body: TargetId) -> bool {
        self.known_bodies.contains(&body)
    }

    /// Тела, которые наблюдатель уже видел, по возрастанию id.
    pub fn known_bodies(&self) -> impl Iterator<Item = TargetId> + '_ {
        self.known_bodies.iter().copied()
    }
}

/// Наблюдатель на этот такт: поза, архетип и память.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observer {
    pub id: ObserverId,
    /// Архетип из `guards.toml`: по нему — профиль восприятия.
    pub archetype: ArchetypeId,
    pub eye: Eye,
    /// Выключенный (обезвреженный) не видит и не слышит.
    pub active: bool,
    pub mind: ObserverMind,
}

impl Observer {
    pub fn new(id: ObserverId, archetype: ArchetypeId, eye: Eye) -> Self {
        Self {
            id,
            archetype,
            eye,
            active: true,
            mind: ObserverMind::default(),
        }
    }
}

/// Цель на этот такт: точки видимости уже сопоставлены с весами профиля.
#[derive(Debug, Clone, PartialEq)]
pub struct PerceptionTarget {
    pub id: TargetId,
    pub kind: TargetKind,
    /// Заметность: стойка, походка, свет (у игрока считает его модель). У тела — множитель видимой
    /// доли (`body::body_exposure`): в воде 0, тело не находится.
    pub exposure: f32,
    pub origin: Vec3,
    /// Вес и мировая позиция каждой точки профиля, в порядке, в котором их отдал движок.
    samples: Vec<(f32, Vec3)>,
    total_weight: f32,
    /// Как далеко от `origin` лежат точки — для грубого отсечения по дальности.
    extent: f32,
    discovery_visibility: f32,
}

impl PerceptionTarget {
    /// Цель по профилю из `perception.toml`. `points` — имя точки-метки и её мировая позиция;
    /// точки с именами, которых нет в профиле, не учитываются.
    pub fn new<S: AsRef<str>>(
        id: TargetId,
        profile: &TargetProfile,
        origin: Vec3,
        exposure: f32,
        points: impl IntoIterator<Item = (S, Vec3)>,
    ) -> Self {
        let samples: Vec<(f32, Vec3)> = points
            .into_iter()
            .filter_map(|(name, point)| Some((*profile.samples.get(name.as_ref())?, point)))
            .collect();
        let extent = samples
            .iter()
            .map(|(_, p)| p.distance(origin))
            .fold(0.0, f32::max);
        Self {
            id,
            kind: profile.kind,
            exposure,
            origin,
            samples,
            total_weight: profile.samples.values().sum(),
            extent,
            discovery_visibility: profile.discovery_visibility,
        }
    }
}

/// Шум такта и его источник: свой шум источник не слышит.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HeardNoise {
    pub noise: Noise,
    pub source: Option<ObserverId>,
}

/// Входы такта восприятия.
#[derive(Debug, Clone, Copy)]
pub struct PerceptionInput<'a> {
    /// Время мира, с.
    pub now: f64,
    /// Шаг такта, с.
    pub dt: f32,
    pub targets: &'a [PerceptionTarget],
    pub noises: &'a [HeardNoise],
}

/// Счётчики лучей одного канала.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RayStats {
    pub rays: u64,
    pub max_in_tick: u32,
    /// Тактов, в которых сработал потолок лучей канала.
    pub fuse_trips: u64,
}

impl RayStats {
    fn record<Q: SpatialQuery>(&mut self, budget: &RayBudget<'_, Q>) {
        self.rays += u64::from(budget.cast());
        self.max_in_tick = self.max_in_tick.max(budget.cast());
        self.fuse_trips += u64::from(budget.refused());
    }
}

/// Счётчики для телеметрии стенда.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerceptionStats {
    pub ticks: u64,
    /// Обновлений осведомлённости активных наблюдателей.
    pub updates: u64,
    /// Тактов, в которых сработал предохранитель обновлений.
    pub sensor_fuse_trips: u64,
    pub vision: RayStats,
    pub hearing: RayStats,
}

/// Проблема такта. Правила не пишут в журнал: пишет слой движка, о каждой один раз.
#[derive(Debug, Clone, PartialEq)]
pub enum PerceptionProblem {
    /// Нет профиля восприятия для архетипа наблюдателя.
    Profile {
        observer: ObserverId,
        message: String,
    },
    /// Хотелось обновить больше наблюдателей, чем позволяет предохранитель (дефект).
    SensorFuse { wanted: usize, cap: u32 },
    /// Лучей канала понадобилось больше его потолка: лишние не пущены (дефект).
    RayFuse { channel: LineChannel, cap: u32 },
}

impl fmt::Display for PerceptionProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Profile { observer, message } => {
                write!(f, "наблюдатель {}: {message}", observer.0)
            }
            Self::SensorFuse { wanted, cap } => write!(
                f,
                "предохранитель восприятия: за такт нужно {wanted} обновлений, потолок \
                 max_sensor_updates_per_tick = {cap} — охрана обновляется реже 12 Гц"
            ),
            Self::RayFuse { channel, cap } => {
                let (name, effect) = match channel {
                    LineChannel::Vision => ("max_vision_rays_per_tick", "охрана не видит"),
                    LineChannel::Hearing => ("max_hearing_rays_per_tick", "звук приглушён"),
                };
                write!(
                    f,
                    "потолок лучей восприятия {name} = {cap} исчерпан — лишние лучи считаются \
                     перекрытыми, {effect}"
                )
            }
        }
    }
}

/// Находка тела в такте: кто нашёл (индекс в срезе наблюдателей такта) и какое тело. Каждый
/// наблюдатель находит тело один раз (`ObserverMind::knows_body`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyFinding {
    pub observer: usize,
    pub body: TargetId,
}

/// Итог такта.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StepReport {
    /// Индексы наблюдателей, чья осведомлённость обновилась.
    pub updated: Vec<usize>,
    /// Находки тел в порядке обновлений.
    pub found: Vec<BodyFinding>,
    pub problems: Vec<PerceptionProblem>,
}

/// Восприятие ядра: план обновлений и счётчики. Память наблюдателей — у вызывающего.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerceptionSystem {
    scheduler: RoundRobinScheduler,
    stats: PerceptionStats,
}

impl PerceptionSystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stats(&self) -> &PerceptionStats {
        &self.stats
    }

    /// Такт восприятия. Порядок наблюдателей задаёт круг планировщика: он должен быть стабильным.
    pub fn step(
        &mut self,
        tuning: &GameTuning,
        observers: &mut [Observer],
        input: &PerceptionInput<'_>,
        space: &impl SpatialQuery,
    ) -> StepReport {
        let budget = &tuning.simulation.perception;
        let mut hearing_rays = RayBudget::new(
            space,
            LineChannel::Hearing,
            budget.max_hearing_rays_per_tick,
        );
        let mut vision_rays =
            RayBudget::new(space, LineChannel::Vision, budget.max_vision_rays_per_tick);
        let mut problems = Vec::new();

        hear(
            tuning,
            observers,
            input.noises,
            &mut hearing_rays,
            &mut problems,
        );

        let plan = self.scheduler.plan_fused(budget, observers.len(), input.dt);
        if plan.fuse_tripped() {
            self.stats.sensor_fuse_trips += 1;
            problems.push(PerceptionProblem::SensorFuse {
                wanted: plan.wanted,
                cap: budget.max_sensor_updates_per_tick,
            });
        }

        let fallback_dt = 1.0 / budget.sensor_update_hz;
        let mut updated = Vec::with_capacity(plan.indices.len());
        let mut found = Vec::new();
        for index in plan.indices {
            let observer = &mut observers[index];
            let profile = match profile_of(tuning, observer) {
                Ok(p) => p,
                Err(problem) => {
                    problems.push(problem);
                    continue;
                }
            };
            if let Some(bodies) =
                update_observer(profile, observer, input, fallback_dt, &mut vision_rays)
            {
                updated.push(index);
                found.extend(bodies.into_iter().map(|body| BodyFinding {
                    observer: index,
                    body,
                }));
            }
        }

        for rays in [&hearing_rays, &vision_rays] {
            if rays.refused() {
                problems.push(PerceptionProblem::RayFuse {
                    channel: rays.channel(),
                    cap: rays.cap(),
                });
            }
        }
        self.stats.ticks += 1;
        self.stats.updates += updated.len() as u64;
        self.stats.hearing.record(&hearing_rays);
        self.stats.vision.record(&vision_rays);
        StepReport {
            updated,
            found,
            problems,
        }
    }
}

fn profile_of<'t>(
    tuning: &'t GameTuning,
    observer: &Observer,
) -> Result<&'t PerceptionProfile, PerceptionProblem> {
    tuning
        .archetype(observer.archetype.as_str())
        .and_then(|a| tuning.perception_profile(&a.perception))
        .map_err(|e| PerceptionProblem::Profile {
            observer: observer.id,
            message: e.to_string(),
        })
}

/// Шумы такта — в очередь раздражителей каждого активного наблюдателя, который их слышит.
fn hear<Q: SpatialQuery>(
    tuning: &GameTuning,
    observers: &mut [Observer],
    noises: &[HeardNoise],
    rays: &mut RayBudget<'_, Q>,
    problems: &mut Vec<PerceptionProblem>,
) {
    if noises.is_empty() {
        return;
    }
    for observer in observers.iter_mut().filter(|o| o.active) {
        let profile = match profile_of(tuning, observer) {
            Ok(p) => p,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        let ear = observer.eye.position;
        for heard in noises
            .iter()
            .filter(|n| hearing::hears_noise_from(&observer.id, n.source.as_ref()))
        {
            let noise = &heard.noise;
            if ear.distance(noise.position) > hearing::audible_distance(&profile.hearing, noise) {
                continue;
            }
            let occluded = rays.blocked(noise.position, ear);
            let Some(intensity) = hearing::perceived_intensity(
                &tuning.noise.propagation,
                &profile.hearing,
                ear,
                noise,
                occluded,
            ) else {
                continue;
            };
            observer.mind.pending.push(match noise.meaning {
                NoiseMeaning::Suspicious { threat, event } => Stimulus::Sound {
                    amount: hearing::suspicion_from(&profile.hearing, intensity, event),
                    position: noise.position,
                    threat,
                },
                NoiseMeaning::Alarm { intruder_at } => Stimulus::Alarm {
                    position: intruder_at,
                },
            });
        }
    }
}

/// Обновление наблюдателя из плана: тела, найденные в этом обновлении. `None` — выключен: накопленное
/// сброшено, осведомлённость та же.
fn update_observer<Q: SpatialQuery>(
    profile: &PerceptionProfile,
    observer: &mut Observer,
    input: &PerceptionInput<'_>,
    fallback_dt: f32,
    rays: &mut RayBudget<'_, Q>,
) -> Option<Vec<TargetId>> {
    let mind = &mut observer.mind;
    let since = mind
        .last_update
        .map_or(fallback_dt, |t| (input.now - t) as f32);
    mind.last_update = Some(input.now);
    let mut stimuli = std::mem::take(&mut mind.pending);
    if !observer.active {
        return None;
    }
    let state = mind.model.snapshot().state;
    let found = look(
        &profile.vision,
        &observer.eye,
        rays,
        input.targets,
        state,
        &mut mind.known_bodies,
        &mut stimuli,
    );
    mind.model
        .update(&profile.awareness, &profile.hearing, since, &stimuli);
    Some(found)
}

/// Зрение: какие точки целей видны и что из этого следует. Возвращает тела, найденные впервые.
fn look<Q: SpatialQuery>(
    vision_tuning: &VisionTuning,
    eye: &Eye,
    rays: &mut RayBudget<'_, Q>,
    targets: &[PerceptionTarget],
    state: AwarenessState,
    known_bodies: &mut BTreeSet<TargetId>,
    stimuli: &mut Vec<Stimulus>,
) -> Vec<TargetId> {
    let mut found = Vec::new();
    for target in targets {
        if target.origin.distance(eye.position) > vision_tuning.max_range() + target.extent {
            continue;
        }
        // Лучи к телу впустую, если этот наблюдатель его уже нашёл (второй раз тело не находится)
        // или тело спрятано водой (заметность 0).
        if target.kind == TargetKind::Body
            && (target.exposure <= 0.0 || known_bodies.contains(&target.id))
        {
            continue;
        }
        let visible: Vec<VisibleSample> = target
            .samples
            .iter()
            .filter_map(|&(weight, point)| {
                let gain = vision::zone_gain(vision_tuning, eye, point);
                (gain > 0.0 && !rays.blocked(eye.position, point))
                    .then_some(VisibleSample { gain, weight })
            })
            .collect();
        if visible.is_empty() {
            continue;
        }
        match target.kind {
            TargetKind::Intruder => stimuli.push(Stimulus::Sight {
                rate: vision::sight_rate(&visible, target.total_weight, target.exposure),
                position: target.origin,
            }),
            TargetKind::Body => {
                // Видимая доля × заметность тела: в воде тело спрятано.
                let seen = vision::visible_fraction(&visible, target.total_weight)
                    * target.exposure.max(0.0);
                if bodies::discover_body(
                    known_bodies,
                    target.id,
                    state,
                    seen,
                    target.discovery_visibility,
                ) {
                    stimuli.push(Stimulus::BodyFound {
                        position: target.origin,
                    });
                    found.push(target.id);
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
