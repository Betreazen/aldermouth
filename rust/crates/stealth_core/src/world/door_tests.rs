//! Двери мира: состояние, команда охранника, автозакрытие ядром.
//! Зрение и слух сквозь дверь решает физика Godot (створка на слое луча) — это проверяют
//! тесты GUT `test_doors.gd`; здесь — состояние, по которому створка включается и выключается.

use std::sync::Arc;

use glam::Vec3;

use super::*;
use crate::test_support::{self, BoxWorld};
use crate::vision::Eye;

const DT: f64 = 1.0 / 60.0;
const DOOR: &str = "house.d1";
const LOCKED: &str = "house.d2";
const KEY: &str = "k_parlor";
const AT: Vec3 = Vec3::new(10.0, 0.0, 0.0);
/// Далеко от обеих дверей: дальше радиуса удержания.
const FAR: Vec3 = Vec3::new(-50.0, 0.0, 0.0);

fn world() -> World {
    let mut w = World::new(Arc::new(test_support::tuning()), RunSeed(7));
    w.add_door(ContentId::new(DOOR), DoorZone::point(AT), None)
        .expect("дверь");
    w.add_door(
        ContentId::new(LOCKED),
        DoorZone::point(AT + Vec3::Z * 3.0),
        Some(ContentId::new(KEY)),
    )
    .expect("запертая дверь");
    w
}

fn step(dt: f64) -> TickDelta {
    TickDelta::unscaled(dt).expect("шаг такта")
}

fn after(w: &World) -> f64 {
    w.tuning().world.doors.auto_close_after
}

fn guard(w: &mut World, content: &str, at: Vec3) -> AgentIndex {
    let pose = Pose {
        position: at,
        forward: Vec3::NEG_Z,
    };
    let agent = w
        .spawn_agent(
            ContentId::new(content),
            ArchetypeId::new("guard"),
            pose,
            Vec::new(),
        )
        .expect("охранник");
    move_agent(w, agent, at);
    w.drain_events();
    agent
}

fn move_agent(w: &mut World, agent: AgentIndex, at: Vec3) {
    let pose = AgentPose {
        pose: Pose {
            position: at,
            forward: Vec3::NEG_Z,
        },
        eye: Eye {
            position: at + Vec3::Y * 1.62,
            forward: Vec3::NEG_Z,
        },
        chest: at + Vec3::Y * 0.9,
        reached: false,
    };
    w.report_agent_pose(agent, pose).expect("поза");
}

fn report_player(w: &mut World, at: Vec3) {
    w.report_target(
        TargetKey::Player,
        "player",
        at,
        1.0,
        [("Chest", at + Vec3::Y)],
    )
    .expect("цель игрока");
}

fn open(w: &mut World, agent: AgentIndex, door: &str) {
    w.push(Command::OpenDoor {
        agent,
        door: ContentId::new(door),
    })
    .expect("команда открыть");
}

/// Такт и события дверей этого такта.
fn tick(w: &mut World, dt: f64) -> (Vec<(String, bool, bool)>, TickReport) {
    let report = w.tick(step(dt), &BoxWorld::default());
    let doors = w
        .drain_events()
        .into_iter()
        .filter_map(|r| match r.event {
            WorldEvent::DoorStateChanged {
                door, open, locked, ..
            } => Some((door.as_str().to_owned(), open, locked)),
            _ => None,
        })
        .collect();
    (doors, report)
}

fn status(w: &World, door: &str) -> DoorStatus {
    w.door(&ContentId::new(door)).expect("дверь есть").status()
}

#[test]
fn door_with_key_starts_locked_and_without_key_closed() {
    let w = world();
    assert_eq!(status(&w, DOOR), DoorStatus::Closed);
    assert_eq!(status(&w, LOCKED), DoorStatus::Locked);
    assert_eq!(DoorStatus::Open.code(), 0);
    assert_eq!(DoorStatus::Closed.code(), 1);
    assert_eq!(DoorStatus::Locked.code(), 2);
}

#[test]
fn duplicate_and_non_finite_doors_are_refused() {
    let mut w = world();
    assert_eq!(
        w.add_door(ContentId::new(DOOR), DoorZone::point(AT), None),
        Err(WorldError::DuplicateDoor(ContentId::new(DOOR)))
    );
    assert!(matches!(
        w.add_door(ContentId::new("x"), DoorZone::point(Vec3::NAN), None),
        Err(WorldError::BadDoorZone { .. })
    ));
}

#[test]
fn open_unknown_door_is_refused_on_push() {
    let mut w = world();
    let agent = guard(&mut w, "g", FAR);
    let r = w.push(Command::OpenDoor {
        agent,
        door: ContentId::new("ghost"),
    });
    assert_eq!(r, Err(WorldError::UnknownDoor(ContentId::new("ghost"))));
    let r = w.push(Command::OpenDoor {
        agent: AgentIndex::new(9),
        door: ContentId::new(DOOR),
    });
    assert_eq!(r, Err(WorldError::UnknownAgent(AgentIndex::new(9))));
}

#[test]
fn guard_command_opens_closed_door_with_event() {
    let mut w = world();
    let agent = guard(&mut w, "g", FAR);
    open(&mut w, agent, DOOR);
    let (events, report) = tick(&mut w, DT);
    assert!(report.problems.is_empty(), "{report:?}");
    assert_eq!(events, [(DOOR.to_owned(), true, false)]);
    assert_eq!(status(&w, DOOR), DoorStatus::Open);
}

#[test]
fn locked_door_does_not_open_by_command_without_key() {
    let mut w = world();
    let agent = guard(&mut w, "g", FAR);
    open(&mut w, agent, LOCKED);
    let (events, report) = tick(&mut w, DT);
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(status(&w, LOCKED), DoorStatus::Locked);
    assert_eq!(
        report.problems,
        [TickProblem::DoorLocked {
            agent,
            door: ContentId::new(LOCKED)
        }]
    );
}

#[test]
fn key_holder_opens_locked_door_and_it_locks_again_on_close() {
    let mut w = world();
    let agent = guard(&mut w, "g", FAR);
    w.give_key(agent, ContentId::new(KEY)).expect("ключ");
    open(&mut w, agent, LOCKED);
    let (events, _) = tick(&mut w, DT);
    assert_eq!(events, [(LOCKED.to_owned(), true, true)]);
    assert_eq!(status(&w, LOCKED), DoorStatus::Open);
    let mut closed = Vec::new();
    for _ in 0..((after(&w) / DT) as usize + 2) {
        closed.extend(tick(&mut w, DT).0);
    }
    assert_eq!(closed, [(LOCKED.to_owned(), false, true)]);
    assert_eq!(status(&w, LOCKED), DoorStatus::Locked);
}

#[test]
fn give_key_to_unknown_agent_is_refused() {
    let mut w = world();
    assert_eq!(
        w.give_key(AgentIndex::new(3), ContentId::new(KEY)),
        Err(WorldError::UnknownAgent(AgentIndex::new(3)))
    );
}

/// Закрытие — в первом такте, где с открытия прошло не меньше `auto_close_after` времени мира, при
/// любом шаге физики: не раньше и не позже чем на шаг.
#[test]
fn door_closes_by_itself_after_auto_close_after_at_any_physics_step() {
    for dt in [1.0 / 30.0, 1.0 / 60.0, 1.0 / 144.0, 0.1, 0.7] {
        let mut w = world();
        let agent = guard(&mut w, "g", FAR);
        open(&mut w, agent, DOOR);
        tick(&mut w, dt);
        let opened = w.clock().world_time();
        let closed_at = loop {
            let (events, _) = tick(&mut w, dt);
            if !events.is_empty() {
                assert_eq!(events, [(DOOR.to_owned(), false, false)], "dt {dt}");
                break w.clock().world_time();
            }
            assert!(
                w.clock().world_time() - opened < 100.0,
                "dt {dt}: не закрылась"
            );
        };
        let elapsed = closed_at - opened;
        let limit = after(&w);
        assert!(
            elapsed >= limit - 1e-9,
            "dt {dt}: закрылась рано, {elapsed}"
        );
        assert!(
            elapsed < limit + dt + 1e-9,
            "dt {dt}: закрылась поздно, {elapsed}"
        );
        assert_eq!(status(&w, DOOR), DoorStatus::Closed);
    }
}

/// пока рядом кто-то есть, отсчёт стоит; отошли — дверь закрывается через
/// `auto_close_after` после ухода (не сразу и не раньше), при любом шаге физики. Держит и агент,
/// и герой.
#[test]
fn door_closes_auto_close_after_since_hold_ended_at_any_physics_step() {
    for dt in [1.0 / 30.0, 1.0 / 60.0, 1.0 / 144.0, 0.1, 0.7] {
        let mut w = world();
        let radius = w.tuning().world.doors.hold_radius;
        let near = AT + Vec3::X * (radius * 0.5);
        let agent = guard(&mut w, "g", near);
        open(&mut w, agent, DOOR);
        let mut events = Vec::new();
        let mut elapsed = 0.0;
        while elapsed < 10.0 {
            // Первая половина — держит охранник, вторая — герой.
            if elapsed >= 5.0 {
                move_agent(&mut w, agent, FAR);
                report_player(&mut w, near);
            }
            events.extend(tick(&mut w, dt).0);
            elapsed += dt;
        }
        assert_eq!(events, [opened(DOOR)], "dt {dt}: держали — открыта");
        report_player(&mut w, FAR);
        // Такт ухода: удержания уже нет, отсчёт пошёл с этого времени мира.
        let (gone, _) = tick(&mut w, dt);
        assert!(gone.is_empty(), "dt {dt}: закрылась в такте ухода");
        let left = w.clock().world_time();
        let closed_at = loop {
            let (events, _) = tick(&mut w, dt);
            if !events.is_empty() {
                assert_eq!(events, [closed(DOOR)], "dt {dt}");
                break w.clock().world_time();
            }
        };
        let after = after(&w);
        let since = closed_at - left;
        assert!(since >= after - 1e-9, "dt {dt}: рано, {since} после ухода");
        assert!(
            since < after + dt + 1e-9,
            "dt {dt}: поздно, {since} после ухода"
        );
    }
}

/// Герой этажом выше, прямо над порогом, дверь не держит: полоса этажа `hold_height`.
#[test]
fn player_above_door_outside_floor_band_does_not_hold() {
    let mut w = world();
    let band = w.tuning().world.doors.hold_height;
    let agent = guard(&mut w, "g", FAR);
    open(&mut w, agent, DOOR);
    report_player(&mut w, AT + Vec3::Y * (band + 0.1));
    let seconds = after(&w) + 2.0 * DT;
    assert_eq!(run_for(&mut w, seconds), [opened(DOOR), closed(DOOR)]);
}

#[test]
fn downed_agent_does_not_open_door() {
    let mut w = world();
    let agent = guard(&mut w, "g", AT);
    w.push(Command::Incapacitate { agent }).expect("устранение");
    open(&mut w, agent, DOOR);
    let (events, _) = tick(&mut w, DT);
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(status(&w, DOOR), DoorStatus::Closed);
}

/// Дверь шириной 1,2 м, створка ходит вперёд на свою ширину, проём — 0,15 м назад.
fn swing_zone() -> DoorZone {
    DoorZone {
        center: AT,
        along: Vec3::X,
        facing: Vec3::Z,
        half_width: 0.6,
        front: 1.2,
        back: 0.15,
    }
}

/// Мир с одной дверью с зоной хода и телом в `body`; дверь открыл далёкий охранник.
fn world_with_body_at(body: Vec3) -> World {
    let mut w = World::new(Arc::new(test_support::tuning()), RunSeed(7));
    w.add_door(ContentId::new(DOOR), swing_zone(), None)
        .expect("дверь");
    let victim = guard(&mut w, "body", body);
    w.push(Command::Incapacitate { agent: victim })
        .expect("устранение");
    tick(&mut w, DT);
    let opener = guard(&mut w, "opener", FAR);
    open(&mut w, opener, DOOR);
    w
}

/// тело в ходе створки держит дверь открытой сколько угодно (60 с мира) — створка сквозь
/// тело была бы видимым дефектом, а закрытие поверх тела сделало бы порог тайником.
#[test]
fn body_in_door_swing_holds_door_open() {
    let mut w = world_with_body_at(AT + Vec3::Z * 0.5);
    let events = run_for(&mut w, 60.0);
    assert_eq!(events, [opened(DOOR)]);
    assert_eq!(status(&w, DOOR), DoorStatus::Open);
}

/// тело в 3 м от двери, вне проёма и хода створки, дверь не держит — она закрывается через
/// `auto_close_after`. Радиус удержания живых (4 м) к телу не относится.
#[test]
fn body_outside_door_zone_does_not_hold_door() {
    let mut w = world_with_body_at(AT + Vec3::X * 3.0);
    let seconds = after(&w) + 2.0 * DT;
    assert_eq!(run_for(&mut w, seconds), [opened(DOOR), closed(DOOR)]);
}

/// Агента вывели из строя в том же такте после его `OpenDoor`: команды идут по порядку, дверь
/// открывает ещё живой агент, а тело вне зоны двери её потом не держит.
#[test]
fn agent_downed_after_open_in_same_tick_opens_and_body_does_not_hold() {
    let mut w = world();
    let agent = guard(&mut w, "g", AT + Vec3::X);
    open(&mut w, agent, DOOR);
    w.push(Command::Incapacitate { agent }).expect("устранение");
    let seconds = after(&w) + 2.0 * DT;
    let events = run_for(&mut w, seconds);
    assert_eq!(events, [opened(DOOR), closed(DOOR)]);
}

/// Охранник без ключа у уже открытой запертой двери: ни `DoorLocked`, ни продления таймера —
/// дверь закрывается в срок ключника.
#[test]
fn keyless_guard_at_open_locked_door_neither_fails_nor_extends() {
    let mut w = world();
    let holder = guard(&mut w, "holder", FAR);
    w.give_key(holder, ContentId::new(KEY)).expect("ключ");
    let plain = guard(&mut w, "plain", FAR + Vec3::Z);
    open(&mut w, holder, LOCKED);
    let (events, _) = tick(&mut w, DT);
    assert_eq!(events, [(LOCKED.to_owned(), true, true)]);
    let opened_at = w.clock().world_time();
    let half = (after(&w) * 0.5 / DT) as usize;
    run_for(&mut w, half as f64 * DT);
    open(&mut w, plain, LOCKED);
    let (events, report) = tick(&mut w, DT);
    assert!(events.is_empty(), "{events:?}");
    assert!(report.problems.is_empty(), "ложный DoorLocked: {report:?}");
    let closed_at = loop {
        let (events, _) = tick(&mut w, DT);
        if !events.is_empty() {
            assert_eq!(events, [(LOCKED.to_owned(), false, true)]);
            break w.clock().world_time();
        }
    };
    assert!(
        closed_at - opened_at < after(&w) + DT + 1e-9,
        "чужая просьба продлила таймер"
    );
}

/// `OpenDoor` в такте, где время двери вышло: команды идут до автозакрытия, поэтому дверь
/// продлевается, а не закрывается. Открыть и закрыть дверь в одном такте нельзя.
#[test]
fn open_in_due_tick_extends_instead_of_closing() {
    let mut w = world();
    let agent = guard(&mut w, "g", FAR);
    open(&mut w, agent, DOOR);
    tick(&mut w, DT);
    let closes_at = w.clock().world_time() + after(&w);
    while w.clock().world_time() + DT < closes_at {
        assert!(tick(&mut w, DT).0.is_empty());
    }
    open(&mut w, agent, DOOR);
    let (events, _) = tick(&mut w, DT);
    assert!(w.clock().world_time() >= closes_at, "такт, где время вышло");
    assert!(events.is_empty(), "не закрылась: {events:?}");
    assert_eq!(status(&w, DOOR), DoorStatus::Open);
    // Закрытая дверь и `OpenDoor`: в такте только открытие.
    let mut fresh = world();
    let a = guard(&mut fresh, "g", FAR);
    open(&mut fresh, a, DOOR);
    assert_eq!(tick(&mut fresh, DT).0, [opened(DOOR)]);
}

/// Героя ни разу не присылали: держать дверь некому, она закрывается в срок.
#[test]
fn door_closes_when_player_never_reported() {
    let mut w = world();
    let agent = guard(&mut w, "g", FAR);
    open(&mut w, agent, DOOR);
    let seconds = after(&w) + 2.0 * DT;
    let events = run_for(&mut w, seconds);
    assert_eq!(events, [opened(DOOR), closed(DOOR)]);
}

/// Двери, закрывшиеся в одном такте, дают события по порядку `ContentId`, а не порядку команд.
#[test]
fn doors_closing_in_one_tick_report_in_content_order() {
    let mut w = World::new(Arc::new(test_support::tuning()), RunSeed(7));
    for id in ["c.d1", "a.d1", "b.d1"] {
        w.add_door(ContentId::new(id), DoorZone::point(AT), None)
            .expect("дверь");
    }
    let agent = guard(&mut w, "g", FAR);
    for id in ["c.d1", "a.d1", "b.d1"] {
        open(&mut w, agent, id);
    }
    let (events, _) = tick(&mut w, DT);
    assert_eq!(events, [opened("c.d1"), opened("a.d1"), opened("b.d1")]);
    let seconds = after(&w) + DT;
    let events = run_for(&mut w, seconds);
    assert_eq!(events, [closed("a.d1"), closed("b.d1"), closed("c.d1")]);
}

#[test]
fn blank_door_and_key_ids_are_refused() {
    let mut w = world();
    for id in ["", "   "] {
        assert!(matches!(
            w.add_door(ContentId::new(id), DoorZone::point(AT), None),
            Err(WorldError::BlankId { .. })
        ));
        assert!(matches!(
            w.add_door(
                ContentId::new("x.d9"),
                DoorZone::point(AT),
                Some(ContentId::new(id))
            ),
            Err(WorldError::BlankId { .. })
        ));
    }
    let agent = guard(&mut w, "g", FAR);
    assert!(matches!(
        w.give_key(agent, ContentId::new("  ")),
        Err(WorldError::BlankId { .. })
    ));
}

fn opened(door: &str) -> (String, bool, bool) {
    (door.to_owned(), true, false)
}

fn closed(door: &str) -> (String, bool, bool) {
    (door.to_owned(), false, false)
}

/// Такты на `seconds` времени мира; события дверей по порядку.
fn run_for(w: &mut World, seconds: f64) -> Vec<(String, bool, bool)> {
    let mut events = Vec::new();
    for _ in 0..(seconds / DT).ceil() as usize {
        events.extend(tick(w, DT).0);
    }
    events
}

#[test]
fn repeated_open_extends_timer() {
    let mut w = world();
    let agent = guard(&mut w, "g", FAR);
    open(&mut w, agent, DOOR);
    tick(&mut w, DT);
    let half = (after(&w) * 0.5 / DT) as usize;
    for _ in 0..half {
        assert!(tick(&mut w, DT).0.is_empty());
    }
    open(&mut w, agent, DOOR);
    let (events, _) = tick(&mut w, DT);
    assert!(events.is_empty(), "повтор открытой двери — без события");
    for _ in 0..half + 2 {
        assert!(tick(&mut w, DT).0.is_empty(), "таймер продлён");
    }
}

#[test]
fn doors_order_does_not_depend_on_registration_order() {
    let tuning = Arc::new(test_support::tuning());
    let ids = ["c.d1", "a.d1", "b.d1"];
    let mut forward = World::new(tuning.clone(), RunSeed(7));
    let mut backward = World::new(tuning, RunSeed(7));
    for id in ids {
        forward
            .add_door(ContentId::new(id), DoorZone::point(AT), None)
            .expect("дверь");
    }
    for id in ids.iter().rev() {
        backward
            .add_door(ContentId::new(*id), DoorZone::point(AT), None)
            .expect("дверь");
    }
    let order =
        |w: &World| -> Vec<String> { w.doors().map(|d| d.content().as_str().to_owned()).collect() };
    assert_eq!(order(&forward), ["a.d1", "b.d1", "c.d1"]);
    assert_eq!(order(&forward), order(&backward));
}

/// Зона двери проверяется при регистрации: оси сплющиваются в пол и нормируются, нулевые,
/// вертикальные и не перпендикулярные оси, отрицательные и не конечные размеры отвергаются.
#[test]
fn door_zone_is_checked_on_add() {
    let tuning = Arc::new(test_support::tuning());
    let bad = [
        DoorZone {
            along: Vec3::ZERO,
            ..swing_zone()
        },
        DoorZone {
            facing: Vec3::Y,
            ..swing_zone()
        },
        DoorZone {
            facing: Vec3::new(1.0, 0.0, 1.0),
            ..swing_zone()
        },
        DoorZone {
            half_width: -0.1,
            ..swing_zone()
        },
        DoorZone {
            front: f32::NAN,
            ..swing_zone()
        },
        DoorZone {
            back: f32::INFINITY,
            ..swing_zone()
        },
    ];
    for zone in bad {
        let mut w = World::new(tuning.clone(), RunSeed(7));
        let r = w.add_door(ContentId::new(DOOR), zone, None);
        assert!(
            matches!(r, Err(WorldError::BadDoorZone { .. })),
            "{zone:?}: {r:?}"
        );
    }
    let mut w = World::new(tuning, RunSeed(7));
    let tilted = DoorZone {
        along: Vec3::new(3.0, 0.5, 0.0),
        facing: Vec3::new(0.0, -0.2, 2.0),
        ..swing_zone()
    };
    w.add_door(ContentId::new(DOOR), tilted, None)
        .expect("оси сплющены и нормированы");
    assert_eq!(
        w.door(&ContentId::new(DOOR)).expect("дверь").zone(),
        &swing_zone()
    );
}

/// Границы зоны тела: края проёма и хода створки входят (с точностью до округления), шаг за ними
/// — нет.
#[test]
fn door_zone_covers_its_edges_only() {
    let zone = swing_zone();
    let eps = 1e-3;
    let round = 1e-4;
    let band = 1.0;
    for inside in [
        AT + Vec3::Z * (zone.front - round),
        AT - Vec3::Z * (zone.back - round),
        AT + Vec3::X * (zone.half_width - round),
        AT - Vec3::X * (zone.half_width - round) + Vec3::Y * (band - round),
    ] {
        assert!(zone.covers(inside, band), "{inside} в зоне");
    }
    for outside in [
        AT + Vec3::Z * (zone.front + eps),
        AT - Vec3::Z * (zone.back + eps),
        AT + Vec3::X * (zone.half_width + eps),
        AT + Vec3::Y * (band + eps),
    ] {
        assert!(!zone.covers(outside, band), "{outside} вне зоны");
    }
}

/// Пара к `player_above_door_outside_floor_band_does_not_hold`: герой на краю полосы этажа ещё
/// держит дверь.
#[test]
fn player_at_edge_of_floor_band_holds() {
    let mut w = world();
    let band = w.tuning().world.doors.hold_height;
    let agent = guard(&mut w, "g", FAR);
    open(&mut w, agent, DOOR);
    report_player(&mut w, AT + Vec3::Y * (band - 0.01));
    let seconds = after(&w) + 10.0 * DT;
    assert_eq!(run_for(&mut w, seconds), [opened(DOOR)]);
}
