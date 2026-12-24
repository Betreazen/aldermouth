//! Восприятие ядра: правила такта на мире из коробок и тест частоты.

use std::cell::RefCell;

use glam::Vec3;

use super::*;
use crate::awareness::AwarenessState;
use crate::body::{self, HideKind};
use crate::noise::{Noise, NoiseEvent, NoiseMeaning, NoiseThreat};
use crate::test_support::{BoxWorld, tuning};
use crate::traversal::{BodyShape, LineChannel, RayHit, SpatialQuery};
use crate::world::ArchetypeId;

/// Шаг, на котором одиночный наблюдатель точно обновляется: 1 × 12 Гц × 0,1 с ≥ 1.
const COARSE_DT: f32 = 0.1;
const PHYSICS_DT: f32 = 1.0 / 60.0;
const EYE_HEIGHT: f32 = 1.6;
const HERO: TargetId = TargetId(1);
const BODY: TargetId = TargetId(2);

fn guard_at(id: u64, position: Vec3, forward: Vec3) -> Observer {
    Observer::new(
        ObserverId(id),
        ArchetypeId::new("guard"),
        Eye { position, forward },
    )
}

/// Охранник в начале координат на уровне глаз, смотрит по −Z.
fn watcher() -> Observer {
    guard_at(1, Vec3::new(0.0, EYE_HEIGHT, 0.0), Vec3::NEG_Z)
}

/// Герой стоя: точки профиля `player` (`Head`, `Chest`, `Feet`) над `feet`.
fn hero_at(t: &GameTuning, feet: Vec3, exposure: f32) -> PerceptionTarget {
    let profile = t.target_profile("player").expect("профиль player");
    PerceptionTarget::new(
        HERO,
        profile,
        feet,
        exposure,
        [
            ("Head", feet + Vec3::Y * 1.7),
            ("Chest", feet + Vec3::Y * 1.3),
            ("Feet", feet + Vec3::Y * 0.1),
        ],
    )
}

/// Высота точек лежащего тела над полом, м (как `body_point_lift` у `guard_visual.gd`).
const BODY_POINT_LIFT: f32 = 0.2;
/// Голова и ноги — на столько от туловища вдоль тела, м.
const BODY_HALF_LENGTH: f32 = 0.8;

/// Точки лежащего тела вдоль X: `Legs` — по −X, `Torso` — в `at`, `Head` — по +X.
fn body_points(at: Vec3) -> [(&'static str, Vec3); 3] {
    let lift = Vec3::Y * BODY_POINT_LIFT;
    let along = Vec3::X * BODY_HALF_LENGTH;
    [
        ("Head", at + lift + along),
        ("Torso", at + lift),
        ("Legs", at + lift - along),
    ]
}

/// Тело на суше лежит поперёк взгляда охранника.
fn body_at(t: &GameTuning, at: Vec3) -> PerceptionTarget {
    body_with(t, at, body::body_exposure(None))
}

fn body_with(t: &GameTuning, at: Vec3, exposure: f32) -> PerceptionTarget {
    let profile = t.target_profile("body").expect("профиль body");
    PerceptionTarget::new(BODY, profile, at, exposure, body_points(at))
}

/// Минорный шум — приземление, мажорный — падение тела: оба с линейным спадом (не шаг).
fn noise_at(position: Vec3, radius: f32, threat: NoiseThreat) -> HeardNoise {
    let event = match threat {
        NoiseThreat::Minor => NoiseEvent::Landing,
        NoiseThreat::Major => NoiseEvent::BodyFall,
    };
    HeardNoise {
        noise: Noise {
            position,
            radius,
            meaning: NoiseMeaning::Suspicious { threat, event },
        },
        source: None,
    }
}

/// Стена поперёк взгляда охранника в `z` (от −2 до 2 м по X, 3 м высотой).
fn wall_at_z(z: f32) -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-2.0, 0.0, z - 0.1), Vec3::new(2.0, 3.0, z + 0.1))
}

/// Прогон `ticks` тактов по `COARSE_DT` с одними целями; шумы — только в первом такте; часы идут
/// от нуля.
fn run(
    system: &mut PerceptionSystem,
    t: &GameTuning,
    observers: &mut [Observer],
    targets: &[PerceptionTarget],
    noises: &[HeardNoise],
    space: &impl SpatialQuery,
    ticks: usize,
) -> Vec<StepReport> {
    let dt = COARSE_DT;
    (0..ticks)
        .map(|i| {
            let input = PerceptionInput {
                now: f64::from(dt) * (i as f64 + 1.0),
                dt,
                targets,
                noises: if i == 0 { noises } else { &[] },
            };
            system.step(t, observers, &input, space)
        })
        .collect()
}

#[test]
fn sees_hero_in_the_open_and_wall_blocks_sight() {
    let t = tuning();
    let hero = [hero_at(&t, Vec3::new(0.0, 0.0, -3.0), 1.0)];

    let mut open = [watcher()];
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut open,
        &hero,
        &[],
        &BoxWorld::default(),
        5,
    );
    let seen = open[0].mind.snapshot();
    assert!(seen.suspicion > 0.0, "в открытую видит: {seen:?}");
    assert!(seen.sees_intruder);

    let mut walled = [watcher()];
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut walled,
        &hero,
        &[],
        &wall_at_z(-1.5),
        5,
    );
    let blind = walled[0].mind.snapshot();
    assert_eq!(blind.suspicion, 0.0, "за стеной не видит");
    assert_eq!(blind.state, AwarenessState::Unaware);
}

#[test]
fn wall_muffles_noise_through_hearing_channel() {
    let t = tuning();
    // Шум на 0,8 радиуса за спиной: в открытую слышен, стена сокращает радиус (occlusion_factor).
    let radius = 10.0;
    let noise = [noise_at(
        Vec3::new(0.0, EYE_HEIGHT, 8.0),
        radius,
        NoiseThreat::Minor,
    )];

    let mut open = [watcher()];
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut open,
        &[],
        &noise,
        &BoxWorld::default(),
        1,
    );
    assert!(open[0].mind.snapshot().suspicion > 0.0, "без стены слышит");

    let mut walled = [watcher()];
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut walled,
        &[],
        &noise,
        &wall_at_z(4.0),
        1,
    );
    assert_eq!(
        walled[0].mind.snapshot().suspicion,
        0.0,
        "за стеной не слышит"
    );
}

#[test]
fn source_does_not_hear_its_own_noise() {
    let t = tuning();
    let mut observers = [
        watcher(),
        guard_at(2, Vec3::new(3.0, EYE_HEIGHT, 0.0), Vec3::NEG_Z),
    ];
    let shout = HeardNoise {
        source: Some(ObserverId(1)),
        ..noise_at(Vec3::new(0.0, EYE_HEIGHT, 0.0), 20.0, NoiseThreat::Major)
    };
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut observers,
        &[],
        &[shout],
        &BoxWorld::default(),
        1,
    );
    assert_eq!(
        observers[0].mind.snapshot().suspicion,
        0.0,
        "свой шум не слышит"
    );
    assert!(observers[1].mind.snapshot().suspicion > 0.0, "сосед слышит");
}

#[test]
fn inactive_observer_neither_sees_nor_hears() {
    let t = tuning();
    let hero = [hero_at(&t, Vec3::new(0.0, 0.0, -3.0), 1.0)];
    let noise = [noise_at(
        Vec3::new(0.0, EYE_HEIGHT, 1.0),
        10.0,
        NoiseThreat::Major,
    )];
    let mut observers = [watcher()];
    observers[0].active = false;
    let reports = run(
        &mut PerceptionSystem::new(),
        &t,
        &mut observers,
        &hero,
        &noise,
        &BoxWorld::default(),
        5,
    );
    assert_eq!(observers[0].mind.snapshot().suspicion, 0.0);
    assert!(
        reports.iter().all(|r| r.updated.is_empty()),
        "выключенный не обновляется"
    );
}

#[test]
fn body_in_view_is_found_and_remembered() {
    let t = tuning();
    let body = [body_at(&t, Vec3::new(0.0, 0.0, -3.0))];
    let mut observers = [watcher()];
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut observers,
        &body,
        &[],
        &BoxWorld::default(),
        3,
    );
    assert!(
        observers[0].mind.knows_body(BODY),
        "тело замечено и запомнено"
    );
    assert_eq!(
        observers[0].mind.snapshot().state,
        AwarenessState::Searching,
        "нашёл тело — обыск"
    );
}

/// Находка попадает в отчёт такта один раз: кто нашёл и какое тело (вид тела добавляет мир).
#[test]
fn body_found_is_reported_once() {
    let t = tuning();
    let body = [body_at(&t, Vec3::new(0.0, 0.0, -3.0))];
    let reports = run(
        &mut PerceptionSystem::new(),
        &t,
        &mut [watcher()],
        &body,
        &[],
        &BoxWorld::default(),
        5,
    );
    let found: Vec<BodyFinding> = reports.iter().flat_map(|r| r.found.clone()).collect();
    assert_eq!(
        found,
        [BodyFinding {
            observer: 0,
            body: BODY
        }]
    );
}

/// Борт лодки между охранником и телом (тело в 3 м, борт — в 2,4–2,6 м), по X от `from_x` до
/// `to_x`, высотой 1 м: лучи к точкам тела под ним перекрыты. Лучи к точкам `Head`, `Torso`,
/// `Legs` проходят борт при x ≈ 0,67, 0 и −0,67.
fn boat_rim(from_x: f32, to_x: f32) -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(from_x, 0.0, -2.6), Vec3::new(to_x, 1.0, -2.4))
}

/// Найдёт ли охранник тело в 3 м перед собой за `rim` за 0,5 с.
fn finds_body_behind(rim: &BoxWorld, exposure: f32) -> bool {
    let t = tuning();
    let body = [body_with(&t, Vec3::new(0.0, 0.0, -3.0), exposure)];
    let mut observers = [watcher()];
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut observers,
        &body,
        &[],
        rim,
        5,
    );
    observers[0].mind.knows_body(BODY)
}

/// п. 4: борт закрывает середину тела (`Torso`, 0,5), голова и ноги видны — видна ровно
/// половина, порог `discovery_visibility` 0,5 — тело замечено. Множителя «в лодке» нет.
#[test]
fn body_half_hidden_by_boat_rim_is_seen() {
    assert!(finds_body_behind(&boat_rim(-0.3, 0.3), 1.0));
}

/// п. 4: борт закрывает туловище и ноги (0,75) — видна только голова, тело не замечено.
#[test]
fn body_two_thirds_hidden_is_not_seen() {
    assert!(!finds_body_behind(&boat_rim(-1.2, 0.3), 1.0));
}

/// тело в воде спрятано полностью, хотя лучи к нему открыты.
#[test]
fn hidden_body_is_invisible() {
    let water = body::body_exposure(Some(HideKind::Water));
    assert!(!finds_body_behind(&BoxWorld::default(), water));
    assert!(finds_body_behind(
        &BoxWorld::default(),
        body::body_exposure(None)
    ));
}

/// Пространство, которое записывает лучи и ничего не перекрывает.
#[derive(Default)]
struct RecordingSpace {
    rays: RefCell<Vec<(Vec3, Vec3, LineChannel)>>,
}

impl SpatialQuery for RecordingSpace {
    fn cast_ray(&self, _from: Vec3, _to: Vec3) -> Option<RayHit> {
        None
    }

    fn body_fits(&self, _feet: Vec3, _body: BodyShape) -> bool {
        true
    }

    fn line_blocked(&self, from: Vec3, to: Vec3, channel: LineChannel) -> bool {
        self.rays.borrow_mut().push((from, to, channel));
        false
    }
}

/// Лучи те же, что у датчика директора: слух — от шума к уху, зрение — от глаза к каждой точке
/// цели в зоне зрения, в порядке точек профиля.
#[test]
fn rays_match_the_old_sensor() {
    let t = tuning();
    let hero = hero_at(&t, Vec3::new(0.0, 0.0, -3.0), 1.0);
    let noise = noise_at(Vec3::new(0.0, EYE_HEIGHT, 2.0), 10.0, NoiseThreat::Minor);
    let mut observers = [watcher()];
    let eye = observers[0].eye.position;
    let space = RecordingSpace::default();
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut observers,
        &[hero],
        &[noise],
        &space,
        1,
    );

    let feet = Vec3::new(0.0, 0.0, -3.0);
    let mut expected = vec![(noise.noise.position, eye, LineChannel::Hearing)];
    // Точки — в том порядке, в котором их отдала цель (у директора — порядок дочерних узлов).
    for point in [
        feet + Vec3::Y * 1.7,
        feet + Vec3::Y * 1.3,
        feet + Vec3::Y * 0.1,
    ] {
        expected.push((eye, point, LineChannel::Vision));
    }
    assert_eq!(*space.rays.borrow(), expected);
}

fn rays_on(space: &RecordingSpace, channel: LineChannel) -> usize {
    space
        .rays
        .borrow()
        .iter()
        .filter(|(_, _, c)| *c == channel)
        .count()
}

/// Одиночный охранник: герой перед ним (3 луча зрения) и два шума за спиной (2 луча слуха).
fn capped_run(t: &GameTuning) -> (RecordingSpace, PerceptionSystem, StepReport) {
    let hero = [hero_at(t, Vec3::new(0.0, 0.0, -3.0), 1.0)];
    let noises = [
        noise_at(Vec3::new(0.0, EYE_HEIGHT, 2.0), 10.0, NoiseThreat::Minor),
        noise_at(Vec3::new(1.0, EYE_HEIGHT, 2.0), 10.0, NoiseThreat::Minor),
    ];
    let space = RecordingSpace::default();
    let mut system = PerceptionSystem::new();
    let mut reports = run(&mut system, t, &mut [watcher()], &hero, &noises, &space, 1);
    (space, system, reports.remove(0))
}

#[test]
fn vision_ray_cap_refuses_rays_and_reports_fuse() {
    let mut t = tuning();
    t.simulation.perception.max_vision_rays_per_tick = 1;
    let (space, system, report) = capped_run(&t);
    assert_eq!(
        rays_on(&space, LineChannel::Vision),
        1,
        "сверх потолка лучи зрения не пускаются"
    );
    assert!(report.problems.contains(&PerceptionProblem::RayFuse {
        channel: LineChannel::Vision,
        cap: 1
    }));
    assert_eq!(system.stats().vision.fuse_trips, 1);
}

/// Потолки каналов независимы: исчерпанный слух не слепит зрение, исчерпанное зрение не глушит слух.
#[test]
fn ray_caps_are_per_channel() {
    let mut deaf = tuning();
    deaf.simulation.perception.max_hearing_rays_per_tick = 1;
    let (space, system, report) = capped_run(&deaf);
    assert_eq!(
        rays_on(&space, LineChannel::Hearing),
        1,
        "слух упёрся в свой потолок"
    );
    assert_eq!(
        rays_on(&space, LineChannel::Vision),
        3,
        "зрение пустило все лучи"
    );
    assert_eq!(
        report.problems,
        [PerceptionProblem::RayFuse {
            channel: LineChannel::Hearing,
            cap: 1
        }]
    );
    assert_eq!(
        (
            system.stats().hearing.fuse_trips,
            system.stats().vision.fuse_trips
        ),
        (1, 0)
    );

    let mut blind = tuning();
    blind.simulation.perception.max_vision_rays_per_tick = 1;
    let (space, system, _) = capped_run(&blind);
    assert_eq!(
        rays_on(&space, LineChannel::Hearing),
        2,
        "слух пустил все лучи"
    );
    assert_eq!(
        (
            system.stats().hearing.fuse_trips,
            system.stats().vision.fuse_trips
        ),
        (0, 1)
    );
}

#[test]
fn unknown_archetype_is_reported_not_panicked() {
    let t = tuning();
    let mut observers = [Observer::new(
        ObserverId(9),
        ArchetypeId::new("nobody"),
        Eye {
            position: Vec3::ZERO,
            forward: Vec3::NEG_Z,
        },
    )];
    let reports = run(
        &mut PerceptionSystem::new(),
        &t,
        &mut observers,
        &[],
        &[],
        &BoxWorld::default(),
        1,
    );
    assert!(
        reports[0].problems.iter().any(|p| matches!(
            p,
            PerceptionProblem::Profile {
                observer: ObserverId(9),
                ..
            }
        )),
        "{:?}",
        reports[0].problems
    );
}

// ---: частота восприятия не зависит от числа агентов -----------------------------------------

/// Наибольшее запланированное число активных агентов.
const MAX_ACTIVE_AGENTS: usize = 80;
/// Расстояние от героя до кольца охраны, м: внутри дальности зрения и слуха.
const RING_RADIUS: f32 = 10.0;
const SECONDS: usize = 5;
/// Секунда разгона: кредит планировщика набирается с нуля.
const WARMUP_TICKS: usize = 60;
/// Худший случай `simulation.toml`: тел в зоне зрения одного охранника и шумов за такт.
const WORST_BODIES: usize = 8;
const WORST_NOISES: usize = 4;
/// Лучей за такт в худшем случае (расчёт — в `simulation.toml`): 16 обновлений × (3 точки героя +
/// 8 тел × 3 точки); 4 шума × 80 слушателей.
const WORST_VISION_RAYS: u32 = 16 * (3 + WORST_BODIES as u32 * body::BODY_POINTS.len() as u32);
const WORST_HEARING_RAYS: u32 = WORST_NOISES as u32 * MAX_ACTIVE_AGENTS as u32;

/// 80 охранников кольцом вокруг героя, все смотрят на него; 8 тел вокруг героя; каждый такт 4 шума:
/// шаг героя, падение тела и два крика охраны (кричавший свой крик не слышит).
struct Crowd {
    observers: Vec<Observer>,
    targets: Vec<PerceptionTarget>,
    noises: Vec<HeardNoise>,
    world: BoxWorld,
}

fn crowd(t: &GameTuning) -> Crowd {
    let center = Vec3::ZERO;
    let on_circle = |i: usize, n: usize, r: f32| {
        let angle = i as f32 / n as f32 * std::f32::consts::TAU;
        Vec3::new(angle.cos(), 0.0, angle.sin()) * r
    };
    let observers: Vec<Observer> = (0..MAX_ACTIVE_AGENTS)
        .map(|i| {
            let position = on_circle(i, MAX_ACTIVE_AGENTS, RING_RADIUS) + Vec3::Y * EYE_HEIGHT;
            let forward = (center + Vec3::Y * EYE_HEIGHT - position).normalize();
            guard_at(i as u64, position, forward)
        })
        .collect();
    let mut targets = vec![hero_at(t, center, 1.0)];
    let body = t.target_profile("body").expect("профиль body");
    for k in 0..WORST_BODIES {
        let at = center + on_circle(k, WORST_BODIES, 2.0);
        targets.push(PerceptionTarget::new(
            TargetId(10 + k as i64),
            body,
            at,
            1.0,
            body_points(at),
        ));
    }
    let loud = 2.0 * RING_RADIUS;
    let shout = |from: usize| HeardNoise {
        noise: Noise {
            position: observers[from].eye.position,
            radius: 2.0 * loud,
            meaning: NoiseMeaning::Alarm {
                intruder_at: center,
            },
        },
        source: Some(observers[from].id),
    };
    let noises = vec![
        noise_at(center + Vec3::Y * 0.9, loud, NoiseThreat::Minor),
        noise_at(center + Vec3::Y * 0.2, loud, NoiseThreat::Major),
        shout(0),
        shout(MAX_ACTIVE_AGENTS / 2),
    ];
    assert_eq!(noises.len(), WORST_NOISES);
    // Колонна у героя: часть лучей зрения перекрыта, как на уровне.
    let world = BoxWorld::default().with_box(Vec3::new(3.0, 0.0, -0.5), Vec3::new(4.0, 3.0, 0.5));
    Crowd {
        observers,
        targets,
        noises,
        world,
    }
}

/// Мир кольца, который считает лучи зрения: всего и перекрытых.
struct CountingSpace<'w> {
    world: &'w BoxWorld,
    vision: RefCell<(u64, u64)>,
}

impl SpatialQuery for CountingSpace<'_> {
    fn cast_ray(&self, from: Vec3, to: Vec3) -> Option<RayHit> {
        self.world.cast_ray(from, to)
    }

    fn body_fits(&self, feet: Vec3, body: BodyShape) -> bool {
        self.world.body_fits(feet, body)
    }

    fn line_blocked(&self, from: Vec3, to: Vec3, channel: LineChannel) -> bool {
        let blocked = self.world.line_blocked(from, to, channel);
        if channel == LineChannel::Vision {
            let mut v = self.vision.borrow_mut();
            v.0 += 1;
            v.1 += u64::from(blocked);
        }
        blocked
    }
}

struct CrowdRun {
    /// Номера тактов, в которых обновлялся каждый наблюдатель.
    updates: Vec<Vec<usize>>,
    system: PerceptionSystem,
    /// Лучей зрения: всего и перекрытых.
    vision_rays: (u64, u64),
}

fn run_crowd(t: &GameTuning) -> CrowdRun {
    let Crowd {
        mut observers,
        targets,
        noises,
        world,
    } = crowd(t);
    let profile = t.perception_profile("guard").expect("профиль guard");
    assert!(
        RING_RADIUS < profile.vision.max_range(),
        "кольцо в радиусе зрения"
    );

    let space = CountingSpace {
        world: &world,
        vision: RefCell::new((0, 0)),
    };
    let mut system = PerceptionSystem::new();
    let mut updates = vec![Vec::new(); observers.len()];
    for tick in 0..WARMUP_TICKS + SECONDS * 60 {
        let input = PerceptionInput {
            now: f64::from(PHYSICS_DT) * (tick as f64 + 1.0),
            dt: PHYSICS_DT,
            targets: &targets,
            noises: &noises,
        };
        let report = system.step(t, &mut observers, &input, &space);
        for index in report.updated {
            updates[index].push(tick);
        }
    }
    CrowdRun {
        updates,
        system,
        vision_rays: space.vision.into_inner(),
    }
}

/// при 80 активных агентах каждый наблюдатель в радиусе восприятия героя обновляется ровно
/// `sensor_update_hz`, предохранители не срабатывают, лучей за такт не больше худшего случая.
#[test]
fn r105_every_observer_updates_at_target_rate_with_max_agents() {
    let t = tuning();
    let budget = &t.simulation.perception;
    let hz = budget.sensor_update_hz;
    let run = run_crowd(&t);

    // За 5 с — 60 обновлений (±1 на округление кредита), между обновлениями не больше 60 / 12 = 5.
    let expected = (hz * SECONDS as f32).round() as usize;
    let max_gap = (1.0 / (hz * PHYSICS_DT)).round() as usize;
    for (index, ticks) in run.updates.iter().enumerate() {
        let steady: Vec<usize> = ticks
            .iter()
            .copied()
            .filter(|&k| k >= WARMUP_TICKS)
            .collect();
        assert!(
            steady.len().abs_diff(expected) <= 1,
            "наблюдатель {index}: {} обновлений за {SECONDS} с, ждали {expected} ± 1",
            steady.len()
        );
        let worst = steady
            .windows(2)
            .map(|w| w[1] - w[0])
            .max()
            .unwrap_or(usize::MAX);
        assert!(
            worst <= max_gap,
            "наблюдатель {index}: перерыв {worst} тактов"
        );
    }

    let stats = run.system.stats();
    // Худший случай честный: в первом круге обновлений все тела новые и на суше.
    assert_eq!(
        stats.vision.max_in_tick, WORST_VISION_RAYS,
        "худший случай лучей зрения достигнут"
    );
    assert_eq!(
        stats.sensor_fuse_trips, 0,
        "предохранитель обновлений не срабатывает"
    );
    assert_eq!(
        (stats.vision.fuse_trips, stats.hearing.fuse_trips),
        (0, 0),
        "потолки лучей не срабатывают"
    );
    assert!(
        stats.vision.max_in_tick <= WORST_VISION_RAYS
            && WORST_VISION_RAYS < budget.max_vision_rays_per_tick,
        "лучей зрения за такт {} (худший случай {WORST_VISION_RAYS}, потолок {})",
        stats.vision.max_in_tick,
        budget.max_vision_rays_per_tick
    );
    assert!(
        stats.hearing.max_in_tick <= WORST_HEARING_RAYS
            && WORST_HEARING_RAYS < budget.max_hearing_rays_per_tick,
        "лучей слуха за такт {} (худший случай {WORST_HEARING_RAYS}, потолок {})",
        stats.hearing.max_in_tick,
        budget.max_hearing_rays_per_tick
    );
    let (cast, blocked) = run.vision_rays;
    assert!(
        0 < blocked && blocked < cast,
        "колонна перекрывает часть лучей зрения: {blocked} из {cast}"
    );
}

/// Потолок ниже худшего случая — предохранитель срабатывает и сообщает об этом, а не молчит.
#[test]
fn r105_low_cap_trips_fuse_loudly() {
    let mut t = tuning();
    t.simulation.perception.max_sensor_updates_per_tick = 8;
    let run = run_crowd(&t);
    assert!(
        run.system.stats().sensor_fuse_trips > 0,
        "80 × 12 / 60 = 16 > 8"
    );
}

/// Множитель радиуса шага по металлу. Поверхностей в настройках пока нет: стенд задаёт маршрут
/// из металла сам, как модельный прогон И1.
const METAL_STEP_FACTOR: f32 = 1.4;
/// Фаз шага на один промежуток между шагами: где именно звучит первый услышанный шаг.
const STEP_PHASES: usize = 8;

/// Как в И1: герой шагом догоняет патрульного со спины. Охранник в начале координат смотрит по −Z,
/// герой сзади (по +Z) сближается со скоростью «ход − патруль», шаг звучит раз в
/// `walk_stride / walk_speed`. Подозрение к моменту, когда до охранника ближе дальности выбора
/// жертвы: уровень внимания охранника в этот момент.
fn approach_from_behind(t: &GameTuning, step_radius: f32, start: f32) -> AwarenessState {
    let walk = t.player.locomotion.walk_speed;
    let patrol = t
        .behaviour_profile("guard")
        .expect("поведение guard")
        .patrol_speed;
    let closing = walk - patrol;
    assert!(
        closing > 0.0,
        "герой шагом не догоняет патрульного: {closing}"
    );
    let step_period = t.noise.footsteps.walk_stride / walk;
    let engage = t.abilities.takedown.engage_distance;
    let mut system = PerceptionSystem::new();
    let mut observers = [watcher()];
    let mut next_step = 0.0_f32;
    let mut tick = 0_u32;
    loop {
        let now = PHYSICS_DT * tick as f32;
        let distance = start - closing * now;
        if distance <= engage {
            return observers[0].mind.snapshot().state;
        }
        let mut noises = Vec::new();
        if now >= next_step {
            next_step += step_period;
            let at = Vec3::new(0.0, EYE_HEIGHT, distance);
            noises.push(HeardNoise {
                noise: Noise {
                    position: at,
                    radius: step_radius,
                    meaning: NoiseMeaning::Suspicious {
                        threat: NoiseThreat::Minor,
                        event: NoiseEvent::Footstep,
                    },
                },
                source: None,
            });
        }
        tick += 1;
        let input = PerceptionInput {
            now: f64::from(PHYSICS_DT) * f64::from(tick),
            dt: PHYSICS_DT,
            targets: &[],
            noises: &noises,
        };
        system.step(t, &mut observers, &input, &BoxWorld::default());
    }
}

/// шаги за спиной охранника, как в И1 по металлу, доводят его до «проверить» раньше, чем
/// герой окажется на дальности устранения, при любой фазе шага. Особого правила «со спины» нет.
#[test]
fn walking_past_guard_turns_him() {
    let t = tuning();
    let radius = t.noise.footsteps.walk_radius * METAL_STEP_FACTOR;
    let walk = t.player.locomotion.walk_speed;
    let closing = walk
        - t.behaviour_profile("guard")
            .expect("поведение guard")
            .patrol_speed;
    let spacing = closing * t.noise.footsteps.walk_stride / walk;
    for phase in 0..STEP_PHASES {
        // Первый шаг — за радиусом, на доле промежутка дальше края: фаза решает, где прозвучит
        // первый услышанный.
        let start = radius + spacing * (phase as f32 + 0.5) / STEP_PHASES as f32;
        let state = approach_from_behind(&t, radius, start);
        assert!(
            state >= AwarenessState::Suspicious,
            "фаза {phase}: на дальности устранения охранник {state:?}"
        );
    }
}

/// Лучи к телу не пускаются, если тело спрятано водой или этот охранник его уже нашёл: второй
/// находки не бывает, лучи были бы впустую.
#[test]
fn hidden_or_known_body_costs_no_vision_rays() {
    let t = tuning();
    let at = Vec3::new(0.0, 0.0, -3.0);
    let water = [body_with(
        &t,
        at,
        body::body_exposure(Some(HideKind::Water)),
    )];
    let space = RecordingSpace::default();
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut [watcher()],
        &water,
        &[],
        &space,
        3,
    );
    assert_eq!(rays_on(&space, LineChannel::Vision), 0, "в воде — ни луча");

    let land = [body_at(&t, at)];
    let space = RecordingSpace::default();
    let mut observers = [watcher()];
    run(
        &mut PerceptionSystem::new(),
        &t,
        &mut observers,
        &land,
        &[],
        &space,
        4,
    );
    assert!(observers[0].mind.knows_body(BODY));
    assert_eq!(
        rays_on(&space, LineChannel::Vision),
        body::BODY_POINTS.len(),
        "лучи — только в обновлении находки"
    );
}
