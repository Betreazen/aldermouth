//! Синтетический уровень для замера такта ядра без Godot.
//!
//! Такт повторяет `StealthDirector::physics_process` (`stealth_godot/src/director.rs`): шумы →
//! снимок целей → восприятие по планировщику → шкала тревоги. Затем мозг охраны
//! (`GuardBrain::think`), который сейчас зовёт фасад в Godot у каждого охранника каждый кадр. Всё это
//! М15 переносит в `World`.
//!
//! Лучи физики Godot заменены пересечением отрезка с коробками зданий: их цена другая, поэтому
//! лучи ещё и считаются. Движение охраны — по прямой к цели, без навигации и столкновений: в бюджете
//! это строка Godot, а не ядра.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::Arc;

use stealth_core::ai::brain::{BrainInput, GuardBrain, PatrolPoint};
use stealth_core::awareness::{AwarenessModel, AwarenessState, Stimulus};
use stealth_core::config::{
    BehaviourProfile, GameTuning, PerceptionBudget, PerceptionProfile, TargetKind, VisionTuning,
};
use stealth_core::glam::Vec3;
use stealth_core::hearing;
use stealth_core::locomotion::{self, Gait};
use stealth_core::noise::{Noise, NoiseEvent, NoiseMeaning};
use stealth_core::perception::bodies;
use stealth_core::scheduler::RoundRobinScheduler;
use stealth_core::vision::{self, Eye, VisibleSample};

/// Шаг физики Godot по умолчанию, 60 Гц: директор работает в `physics_process`.
pub const TICK_DT: f32 = 1.0 / 60.0;
/// Плотность охраны: 2,8–3,5 на 1000 м²; берётся середина. Площадь
/// уровня растёт с числом агентов, поэтому соседей у охранника столько же, сколько в гавани.
const GUARDS_PER_M2: f32 = 3.0 / 1000.0;
/// Квартал: шаг сетки, сторона и высота здания. Улица между зданиями — 8 м.
const CELL: f32 = 20.0;
const BUILDING: f32 = 12.0;
const BUILDING_HEIGHT: f32 = 8.0;
/// Наименьшая сетка: маршрут игрока внутри неё не вырождается в точку.
const MIN_CELLS: usize = 3;
/// Высота глаз и ушей охранника над ступнями, м.
const EYE_HEIGHT: f32 = 1.7;
/// Стоянка в точке патруля, с.
const PATROL_WAIT: f32 = 2.0;
/// Архетип охраны из поставляемого `guards.toml`.
const ARCHETYPE: &str = "guard";
/// Профили целей из поставляемого `perception.toml`.
const PLAYER_PROFILE: &str = "player";
const BODY_PROFILE: &str = "body";
/// Точки видимости от ступней: метки сцены игрока и тела (имена — ключи `samples` профиля). Тело
/// лежит: три точки вдоль тела.
const PLAYER_SAMPLES: [(&str, Vec3); 3] = [
    ("Head", Vec3::new(0.0, 1.7, 0.0)),
    ("Chest", Vec3::new(0.0, 1.3, 0.0)),
    ("Feet", Vec3::new(0.0, 0.1, 0.0)),
];
const BODY_SAMPLES: [(&str, Vec3); 3] = [
    ("Head", Vec3::new(0.8, 0.2, 0.0)),
    ("Torso", Vec3::new(0.0, 0.2, 0.0)),
    ("Legs", Vec3::new(-0.8, 0.2, 0.0)),
];
/// Игрок: обычный ход 4 м/с (`noise.toml`, комментарий к `walk_radius`); приседает 2 с из каждых 6.
const PLAYER_SPEED: f32 = 4.0;
const CROUCH_PERIOD: f32 = 6.0;
const CROUCH_TIME: f32 = 2.0;
/// Тела после двух тихих убийств — на перекрёстках вдоль маршрута игрока.
const BODY_CROSSINGS: [(usize, usize); 2] = [(1, 2), (2, 1)];
/// Зерно мозгов охраны: сцена одинакова от прогона к прогону.
const SEED: u64 = 0x4D32_31A0;
/// Ближе этого цель считается достигнутой (игрок, движение охраны), м.
const REACH: f32 = 0.05;

/// Здания уровня — осе-ориентированные коробки на сетке кварталов.
struct Level {
    boxes: Vec<(Vec3, Vec3)>,
    cells: usize,
}

impl Level {
    fn new(agents: usize) -> Self {
        let side = (agents as f32 / GUARDS_PER_M2).sqrt();
        let cells = ((side / CELL).ceil() as usize).max(MIN_CELLS);
        let margin = (CELL - BUILDING) / 2.0;
        let mut boxes = Vec::with_capacity(cells * cells);
        for i in 0..cells {
            for j in 0..cells {
                let min = Vec3::new(i as f32 * CELL + margin, 0.0, j as f32 * CELL + margin);
                boxes.push((min, min + Vec3::new(BUILDING, BUILDING_HEIGHT, BUILDING)));
            }
        }
        Self { boxes, cells }
    }

    /// Перекрёсток улиц: улицы идут по линиям сетки.
    fn crossing(i: usize, j: usize) -> Vec3 {
        Vec3::new(i as f32 * CELL, 0.0, j as f32 * CELL)
    }

    fn blocked(&self, from: Vec3, to: Vec3) -> bool {
        let dir = to - from;
        self.boxes
            .iter()
            .any(|&(min, max)| segment_hits_box(min, max, from, dir))
    }
}

/// Пересекает ли отрезок `from + t·dir`, `t ∈ [0, 1]`, коробку (метод плит).
fn segment_hits_box(min: Vec3, max: Vec3, from: Vec3, dir: Vec3) -> bool {
    let (mut enter, mut exit) = (0.0_f32, 1.0_f32);
    for axis in 0..3 {
        let (o, d) = (from[axis], dir[axis]);
        if d.abs() < 1e-9 {
            if o < min[axis] || o > max[axis] {
                return false;
            }
            continue;
        }
        let (a, b) = ((min[axis] - o) / d, (max[axis] - o) / d);
        enter = enter.max(a.min(b));
        exit = exit.min(a.max(b));
        if enter > exit {
            return false;
        }
    }
    true
}

/// Лучи такта: уровень и счётчик пущенных лучей (как `LineOfSight` директора).
struct Rays<'a> {
    level: &'a Level,
    count: Cell<u32>,
}

impl Rays<'_> {
    fn blocked(&self, from: Vec3, to: Vec3) -> bool {
        self.count.set(self.count.get() + 1);
        self.level.blocked(from, to)
    }
}

/// Шум в очереди и его источник (индекс охранника; сам себя источник не слышит).
#[derive(Clone)]
struct QueuedNoise {
    noise: Noise,
    source: Option<usize>,
}

/// Цель восприятия, снятая один раз за такт (как `TargetSnapshot` директора).
struct TargetSnapshot {
    id: usize,
    kind: TargetKind,
    exposure: f32,
    origin: Vec3,
    samples: Vec<(f32, Vec3)>,
    total_weight: f32,
    extent: f32,
    discovery_visibility: f32,
}

/// Охранник: датчик директора, модель тревоги и мозг.
#[derive(Clone)]
struct Guard {
    position: Vec3,
    forward: Vec3,
    awareness: AwarenessModel,
    brain: GuardBrain,
    pending: Vec<Stimulus>,
    known_bodies: BTreeSet<usize>,
    last_update: Option<f64>,
    move_target: Option<Vec3>,
}

impl Guard {
    fn eye(&self) -> Vec3 {
        self.position + Vec3::Y * EYE_HEIGHT
    }
}

/// Игрок обходит уровень по кругу улиц и шумит шагами.
#[derive(Clone)]
struct Player {
    route: Vec<Vec3>,
    leg: usize,
    position: Vec3,
    stride_progress: f32,
    crouching: bool,
}

/// Сцена замера: состояние, которое такт меняет.
#[derive(Clone)]
pub struct Scene {
    tuning: Arc<GameTuning>,
    level: Arc<Level>,
    budget: PerceptionBudget,
    guards: Vec<Guard>,
    player: Player,
    bodies: Vec<Vec3>,
    noises: Vec<QueuedNoise>,
    scheduler: RoundRobinScheduler,
    clock: f64,
    rays: u32,
}

impl Scene {
    /// Сцена с `agents` охранниками. `budget` — бюджет восприятия: поставляемый или «все датчики».
    pub fn new(tuning: Arc<GameTuning>, agents: usize, budget: PerceptionBudget) -> Self {
        let level = Level::new(agents);
        let guards = (0..agents).map(|k| spawn_guard(&level, k)).collect();
        let player = Player::new(level.cells);
        let bodies = BODY_CROSSINGS
            .iter()
            .map(|&(i, j)| Level::crossing(i, j))
            .collect();
        Self {
            tuning,
            level: Arc::new(level),
            budget,
            guards,
            player,
            bodies,
            noises: Vec::new(),
            scheduler: RoundRobinScheduler::new(),
            clock: 0.0,
            rays: 0,
        }
    }

    /// Лучей за последний такт.
    pub fn rays(&self) -> u32 {
        self.rays
    }

    /// Сколько охранников сейчас не спокойны: проверка, что сцена вообще будит восприятие.
    pub fn aware_guards(&self) -> usize {
        self.guards
            .iter()
            .filter(|g| g.awareness.snapshot().state != AwarenessState::Unaware)
            .count()
    }

    /// Один такт физики: игрок, восприятие директора, мозг и движение охраны.
    pub fn tick(&mut self) {
        let dt = TICK_DT;
        self.clock += f64::from(dt);
        let tuning = Arc::clone(&self.tuning);
        let level = Arc::clone(&self.level);
        let rays = Rays {
            level: &level,
            count: Cell::new(0),
        };
        if let Some(noise) = self.player.step(&tuning, self.clock as f32, dt) {
            self.noises.push(noise);
        }
        self.propagate_noises(&tuning, &rays);
        let targets = self.snapshot_targets(&tuning);
        self.update_sensors(&tuning, &rays, &targets, dt);
        self.think(&tuning, dt);
        self.rays = rays.count.get();
    }

    fn propagate_noises(&mut self, tuning: &GameTuning, rays: &Rays) {
        let noises = std::mem::take(&mut self.noises);
        if noises.is_empty() {
            return;
        }
        for (index, guard) in self.guards.iter_mut().enumerate() {
            let ear = guard.eye();
            let profile = perception_of(tuning);
            for queued in noises
                .iter()
                .filter(|q| hearing::hears_noise_from(&index, q.source.as_ref()))
            {
                let noise = &queued.noise;
                if ear.distance(noise.position) > hearing::audible_distance(&profile.hearing, noise)
                {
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
                guard.pending.push(match noise.meaning {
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

    fn snapshot_targets(&self, tuning: &GameTuning) -> Vec<TargetSnapshot> {
        let exposure = locomotion::exposure(
            &tuning.player,
            self.player.crouching,
            if self.player.crouching {
                Gait::Sneak
            } else {
                Gait::Walk
            },
        );
        let mut snapshots = Vec::with_capacity(1 + self.bodies.len());
        snapshots.push(snapshot(
            tuning,
            0,
            PLAYER_PROFILE,
            &PLAYER_SAMPLES,
            self.player.position,
            exposure,
        ));
        for (k, &origin) in self.bodies.iter().enumerate() {
            snapshots.push(snapshot(
                tuning,
                k + 1,
                BODY_PROFILE,
                &BODY_SAMPLES,
                origin,
                1.0,
            ));
        }
        snapshots
    }

    fn update_sensors(
        &mut self,
        tuning: &GameTuning,
        rays: &Rays,
        targets: &[TargetSnapshot],
        dt: f32,
    ) {
        let planned = self.scheduler.plan(&self.budget, self.guards.len(), dt);
        let fallback_dt = 1.0 / self.budget.sensor_update_hz;
        for index in planned {
            let guard = &mut self.guards[index];
            let eye = Eye {
                position: guard.eye(),
                forward: guard.forward,
            };
            let profile = perception_of(tuning);
            let since = guard
                .last_update
                .map_or(fallback_dt, |t| (self.clock - t) as f32);
            guard.last_update = Some(self.clock);
            let mut stimuli = std::mem::take(&mut guard.pending);
            let state = guard.awareness.snapshot().state;
            look(
                &profile.vision,
                &eye,
                rays,
                targets,
                state,
                &mut guard.known_bodies,
                &mut stimuli,
            );
            guard
                .awareness
                .update(&profile.awareness, &profile.hearing, since, &stimuli);
        }
    }

    /// Мозг и движение каждого охранника каждый такт; крик — шум на следующий такт.
    fn think(&mut self, tuning: &GameTuning, dt: f32) {
        let behaviour = behaviour_of(tuning);
        let shout_radius = tuning.noise.events.get(NoiseEvent::Shout.key()).copied();
        let player_at = self.player.position;
        for (index, guard) in self.guards.iter_mut().enumerate() {
            let reached_target = guard.move_target.is_none_or(|target| {
                flat(target - guard.position).length() <= behaviour.arrive_distance
            });
            let awareness = guard.awareness.snapshot();
            let intent = guard.brain.think(
                behaviour,
                &BrainInput {
                    awareness,
                    position: guard.position,
                    reached_target,
                    dt,
                },
            );
            guard.move_target = intent.move_target;
            move_guard(guard, intent.move_target, intent.look_at, intent.speed * dt);
            if intent.shout
                && let Some(radius) = shout_radius
            {
                let noise = Noise {
                    position: guard.eye(),
                    radius,
                    meaning: NoiseMeaning::Alarm {
                        intruder_at: awareness.focus.unwrap_or(player_at),
                    },
                };
                self.noises.push(QueuedNoise {
                    noise,
                    source: Some(index),
                });
            }
        }
    }
}

impl Player {
    fn new(cells: usize) -> Self {
        let far = cells - 1;
        let route = vec![
            Level::crossing(1, 1),
            Level::crossing(far, 1),
            Level::crossing(far, far),
            Level::crossing(1, far),
        ];
        Self {
            position: route[0],
            route,
            leg: 1,
            stride_progress: 0.0,
            crouching: false,
        }
    }

    /// Шаг игрока по маршруту. Возвращает шум шага, когда пройдена длина шага.
    fn step(&mut self, tuning: &GameTuning, clock: f32, dt: f32) -> Option<QueuedNoise> {
        self.crouching = clock % CROUCH_PERIOD < CROUCH_TIME;
        let target = self.route[self.leg];
        let moved = step_towards(&mut self.position, target, PLAYER_SPEED * dt);
        if self.position.distance(target) <= REACH {
            self.leg = (self.leg + 1) % self.route.len();
        }
        let steps = &tuning.noise.footsteps;
        let (stride, radius) = if self.crouching {
            (steps.crouch_stride, steps.crouch_radius)
        } else {
            (steps.walk_stride, steps.walk_radius)
        };
        self.stride_progress += moved;
        if self.stride_progress < stride {
            return None;
        }
        self.stride_progress -= stride;
        if radius <= 0.0 {
            return None;
        }
        let threat = tuning
            .noise
            .threat_of(NoiseEvent::Footstep)
            .expect("проверенные настройки задают класс угрозы шагов");
        Some(QueuedNoise {
            noise: Noise {
                position: self.position,
                radius,
                meaning: NoiseMeaning::Suspicious {
                    threat,
                    event: NoiseEvent::Footstep,
                },
            },
            source: None,
        })
    }
}

/// Охранник `k` ходит вокруг квартала; лишние охранники того же квартала начинают с другого угла.
fn spawn_guard(level: &Level, k: usize) -> Guard {
    let blocks = level.cells * level.cells;
    let block = k % blocks;
    let (i, j) = (block / level.cells, block % level.cells);
    let mut corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
    let turn = (k / blocks) % corners.len();
    corners.rotate_left(turn);
    let route: Vec<PatrolPoint> = corners
        .iter()
        .map(|&(a, b)| PatrolPoint {
            position: Level::crossing(a, b),
            wait: PATROL_WAIT,
            facing: None,
        })
        .collect();
    let home = route[0].position;
    Guard {
        position: home,
        forward: Vec3::NEG_Z,
        awareness: AwarenessModel::new(),
        brain: GuardBrain::new(route, home, SEED ^ k as u64),
        pending: Vec::new(),
        known_bodies: BTreeSet::new(),
        last_update: None,
        move_target: None,
    }
}

fn snapshot(
    tuning: &GameTuning,
    id: usize,
    profile_id: &str,
    marks: &[(&str, Vec3)],
    origin: Vec3,
    exposure: f32,
) -> TargetSnapshot {
    let profile = tuning
        .target_profile(profile_id)
        .unwrap_or_else(|e| panic!("профиль цели «{profile_id}»: {e}"));
    let samples: Vec<(f32, Vec3)> = marks
        .iter()
        .filter_map(|&(name, offset)| Some((*profile.samples.get(name)?, origin + offset)))
        .collect();
    let extent = samples
        .iter()
        .map(|(_, p)| p.distance(origin))
        .fold(0.0, f32::max);
    TargetSnapshot {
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

/// Зрение одного наблюдателя по всем целям (как `StealthDirector::look`).
fn look(
    vision_tuning: &VisionTuning,
    eye: &Eye,
    rays: &Rays,
    targets: &[TargetSnapshot],
    state: AwarenessState,
    known_bodies: &mut BTreeSet<usize>,
    stimuli: &mut Vec<Stimulus>,
) {
    for target in targets {
        if target.origin.distance(eye.position) > vision_tuning.max_range() + target.extent {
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
                let seen = vision::visible_fraction(&visible, target.total_weight);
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
                }
            }
        }
    }
}

/// Профиль восприятия архетипа: директор ищет его у каждого датчика каждый такт.
fn perception_of(tuning: &GameTuning) -> &PerceptionProfile {
    tuning
        .archetype(ARCHETYPE)
        .and_then(|a| tuning.perception_profile(&a.perception))
        .unwrap_or_else(|e| panic!("профиль восприятия «{ARCHETYPE}»: {e}"))
}

fn behaviour_of(tuning: &GameTuning) -> &BehaviourProfile {
    tuning
        .archetype(ARCHETYPE)
        .and_then(|a| tuning.behaviour_profile(&a.behaviour))
        .unwrap_or_else(|e| panic!("профиль поведения «{ARCHETYPE}»: {e}"))
}

/// Движение без навигации: по прямой к цели; взгляд — на `look_at` или по ходу.
fn move_guard(guard: &mut Guard, target: Option<Vec3>, look_at: Option<Vec3>, distance: f32) {
    let before = guard.position;
    if let Some(target) = target {
        step_towards(&mut guard.position, flat_at(target, before.y), distance);
    }
    let facing = look_at.map_or(guard.position - before, |p| p - guard.position);
    if let Some(forward) = flat(facing).try_normalize() {
        guard.forward = forward;
    }
}

/// Сдвигает `position` к `target` не дальше `distance`; возвращает пройденное.
fn step_towards(position: &mut Vec3, target: Vec3, distance: f32) -> f32 {
    let offset = target - *position;
    let length = offset.length();
    if length <= distance {
        *position = target;
        return length;
    }
    *position += offset / length * distance;
    distance
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

fn flat_at(v: Vec3, y: f32) -> Vec3 {
    Vec3::new(v.x, y, v.z)
}
