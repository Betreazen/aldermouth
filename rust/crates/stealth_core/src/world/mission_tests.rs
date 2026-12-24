//! Миссия в мире (М17): старт, цели по состоянию мира, триггер, итог. Порядок кадра —
//! как в игре: шаг и отчёт тела игрока, такт, события такта.

use std::sync::Arc;

use glam::Vec3;

use super::*;
use crate::mission::{
    Area, Goal, Mission, MissionAction, MissionState, ObjectiveDef, ObjectiveStatus, TriggerDef,
    TriggerEvent,
};
use crate::test_support::{self, BoxWorld};

const DT: f64 = 1.0 / 60.0;
const TARGET: &str = "overseer";
const OTHER: &str = "yard_post";
/// Коробка эвакуации, как у полигона.
const AREA_MIN: Vec3 = Vec3::new(-3.0, 0.0, 28.0);
const AREA_MAX: Vec3 = Vec3::new(3.0, 3.0, 32.0);
const FAR: Vec3 = Vec3::new(20.0, 0.0, -20.0);

fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
}

fn step() -> TickDelta {
    TickDelta::unscaled(DT).expect("шаг такта")
}

fn guard(w: &mut World, content: &str, at: Vec3) -> AgentIndex {
    let pose = Pose {
        position: at,
        forward: Vec3::NEG_Z,
    };
    w.spawn_agent(
        ContentId::new(content),
        ArchetypeId::new("guard"),
        pose,
        Vec::new(),
    )
    .expect("охранник")
}

/// Мир с целью и вторым охранником далеко от игрока; события появления забраны.
fn world() -> (World, AgentIndex, AgentIndex) {
    let mut w = World::new(Arc::new(test_support::tuning()), RunSeed(5));
    let target = guard(&mut w, TARGET, Vec3::new(10.0, 0.0, -30.0));
    let other = guard(&mut w, OTHER, Vec3::new(-10.0, 0.0, -30.0));
    w.drain_events();
    (w, target, other)
}

fn objective(id: &str, requires: Vec<usize>, goal: Goal) -> ObjectiveDef {
    ObjectiveDef {
        id: ContentId::new(id),
        required: true,
        requires,
        goal,
    }
}

fn eliminate() -> Goal {
    Goal::Eliminate {
        target: ContentId::new(TARGET),
    }
}

fn reach() -> Goal {
    Goal::Reach {
        area: Area {
            id: ContentId::new("extraction"),
            min: AREA_MIN,
            max: AREA_MAX,
        },
    }
}

/// Миссия полигона: устранить цель, затем уйти к эвакуации.
fn polygon() -> Mission {
    Mission {
        id: ContentId::new("test_polygon_main"),
        objectives: vec![
            objective("kill", Vec::new(), eliminate()),
            objective("extract", vec![0], reach()),
        ],
        triggers: Vec::new(),
    }
}

/// Кадр: игрок стоит в `feet` (шаг и отчёт тела), такт, события такта.
fn frame(w: &mut World, feet: Vec3) -> Vec<WorldEvent> {
    let space = ground();
    let body = PlayerBody {
        feet,
        velocity: Vec3::ZERO,
        on_floor: true,
        floor_normal: Vec3::Y,
    };
    w.player_step(PlayerIntent::default(), body, DT, &space)
        .expect("шаг игрока");
    let pose = PlayerPose {
        feet,
        eye: feet + Vec3::Y * 1.65,
        aim: Vec3::NEG_Z,
    };
    w.report_player_pose(pose, DT, &space).expect("отчёт тела");
    w.tick(step(), &space);
    events(w)
}

fn events(w: &mut World) -> Vec<WorldEvent> {
    w.drain_events().into_iter().map(|r| r.event).collect()
}

/// События миссии из списка, по порядку.
fn mission_events(events: &[WorldEvent]) -> Vec<WorldEvent> {
    events
        .iter()
        .filter(|e| {
            matches!(
                e,
                WorldEvent::ObjectiveChanged { .. } | WorldEvent::MissionCompleted { .. }
            )
        })
        .cloned()
        .collect()
}

fn changed(objective: &str, status: ObjectiveStatus) -> WorldEvent {
    WorldEvent::ObjectiveChanged {
        objective: ContentId::new(objective),
        status,
    }
}

fn completed() -> WorldEvent {
    WorldEvent::MissionCompleted {
        mission: ContentId::new("test_polygon_main"),
    }
}

fn status(w: &World, objective: &str) -> Option<ObjectiveStatus> {
    w.mission()?.status(&ContentId::new(objective))
}

#[test]
fn start_opens_objectives_without_requires() {
    let (mut w, _, _) = world();
    w.start_mission(polygon()).expect("старт");
    assert_eq!(
        events(&mut w),
        [changed("kill", ObjectiveStatus::Active)],
        "открыта только первая цель; закрытая цель события не даёт"
    );
    assert_eq!(status(&w, "extract"), Some(ObjectiveStatus::Locked));
}

#[test]
fn start_rejects_unknown_target_and_second_start() {
    let (mut w, _, _) = world();
    let mut mission = polygon();
    mission.objectives[0].goal = Goal::Eliminate {
        target: ContentId::new("ghost"),
    };
    assert_eq!(
        w.start_mission(mission),
        Err(WorldError::UnknownMissionTarget {
            objective: ContentId::new("kill"),
            target: ContentId::new("ghost"),
        })
    );
    assert!(w.mission().is_none(), "отказ не начинает миссию");
    w.start_mission(polygon()).expect("старт");
    assert_eq!(
        w.start_mission(polygon()),
        Err(WorldError::MissionAlreadyStarted)
    );
}

#[test]
fn kill_of_target_closes_objective_and_opens_next_in_same_tick() {
    let (mut w, target, _) = world();
    w.start_mission(polygon()).expect("старт");
    events(&mut w);
    w.push(Command::Incapacitate { agent: target })
        .expect("команда");
    let tick = mission_events(&frame(&mut w, FAR));
    assert_eq!(
        tick,
        [
            changed("kill", ObjectiveStatus::Done),
            changed("extract", ObjectiveStatus::Active),
        ]
    );
}

#[test]
fn knock_out_of_target_does_not_count() {
    let (mut w, target, _) = world();
    w.start_mission(polygon()).expect("старт");
    w.push(Command::Takedown {
        victim: target,
        kind: DownKind::KnockOut,
    })
    .expect("команда");
    frame(&mut w, FAR);
    assert_eq!(status(&w, "kill"), Some(ObjectiveStatus::Active));
}

#[test]
fn kill_of_another_guard_does_not_count() {
    let (mut w, _, other) = world();
    w.start_mission(polygon()).expect("старт");
    w.push(Command::Incapacitate { agent: other })
        .expect("команда");
    frame(&mut w, FAR);
    assert_eq!(status(&w, "kill"), Some(ObjectiveStatus::Active));
}

#[test]
fn reach_counts_body_touching_area_only_when_open() {
    let (mut w, target, _) = world();
    let radius = w.tuning().player.body.radius;
    w.start_mission(polygon()).expect("старт");
    let edge = Vec3::new(AREA_MAX.x + radius * 0.5, 0.0, 30.0);
    frame(&mut w, edge);
    assert_eq!(
        status(&w, "extract"),
        Some(ObjectiveStatus::Locked),
        "до устранения цели зона не засчитывается"
    );
    w.push(Command::Incapacitate { agent: target })
        .expect("команда");
    let tick = mission_events(&frame(&mut w, edge));
    assert_eq!(
        tick,
        [
            changed("kill", ObjectiveStatus::Done),
            changed("extract", ObjectiveStatus::Active),
            changed("extract", ObjectiveStatus::Done),
            completed(),
        ],
        "капсула касается зоны: цель открывается и выполняется в том же такте"
    );
}

#[test]
fn reach_ignores_body_beside_or_above_area() {
    let (mut w, target, _) = world();
    let radius = w.tuning().player.body.radius;
    w.start_mission(polygon()).expect("старт");
    w.push(Command::Incapacitate { agent: target })
        .expect("команда");
    frame(&mut w, Vec3::new(AREA_MAX.x + radius + 0.05, 0.0, 30.0));
    frame(&mut w, Vec3::new(0.0, AREA_MAX.y + 0.05, 30.0));
    assert_eq!(status(&w, "extract"), Some(ObjectiveStatus::Active));
}

#[test]
fn mission_completes_once() {
    let (mut w, target, _) = world();
    w.start_mission(polygon()).expect("старт");
    w.push(Command::Incapacitate { agent: target })
        .expect("команда");
    let inside = Vec3::new(0.0, 0.0, 30.0);
    let first = mission_events(&frame(&mut w, inside));
    assert_eq!(first.last(), Some(&completed()));
    assert!(mission_events(&frame(&mut w, inside)).is_empty());
    assert!(w.mission().is_some_and(MissionState::is_completed));
}

#[test]
fn optional_objective_is_not_needed_for_completion() {
    let (mut w, _, _) = world();
    let mut mission = polygon();
    mission.objectives[0].required = false;
    mission.objectives[1].requires.clear();
    w.start_mission(mission).expect("старт");
    assert_eq!(
        events(&mut w),
        [
            changed("kill", ObjectiveStatus::Active),
            changed("extract", ObjectiveStatus::Active),
        ]
    );
    let tick = mission_events(&frame(&mut w, Vec3::new(0.0, 0.0, 30.0)));
    assert_eq!(
        tick,
        [changed("extract", ObjectiveStatus::Done), completed()]
    );
    assert_eq!(status(&w, "kill"), Some(ObjectiveStatus::Active));
}

#[test]
fn trigger_sets_flag_on_agent_down() {
    let (mut w, _, other) = world();
    let mut mission = polygon();
    mission.triggers = vec![TriggerDef {
        on: TriggerEvent::AgentDown {
            agent: ContentId::new(OTHER),
        },
        actions: vec![MissionAction::SetFlag("post_down".into())],
    }];
    w.start_mission(mission).expect("старт");
    frame(&mut w, FAR);
    assert!(!w.mission().is_some_and(|m| m.has_flag("post_down")));
    w.push(Command::Incapacitate { agent: other })
        .expect("команда");
    frame(&mut w, FAR);
    assert!(w.mission().is_some_and(|m| m.has_flag("post_down")));
}

#[test]
fn world_without_mission_has_no_mission_events() {
    let (mut w, target, _) = world();
    w.push(Command::Incapacitate { agent: target })
        .expect("команда");
    let tick = frame(&mut w, Vec3::new(0.0, 0.0, 30.0));
    assert!(mission_events(&tick).is_empty());
    assert!(w.mission().is_none());
    let json = serde_json::to_value(&w).expect("json");
    assert!(
        json.get("mission").is_none(),
        "без миссии сохранение прежнее"
    );
}

#[test]
fn target_killed_before_start_closes_objective_but_fires_no_trigger() {
    let (mut w, target, _) = world();
    w.push(Command::Incapacitate { agent: target })
        .expect("команда");
    frame(&mut w, FAR);
    let mut mission = polygon();
    mission.triggers = vec![TriggerDef {
        on: TriggerEvent::AgentDown {
            agent: ContentId::new(TARGET),
        },
        actions: vec![MissionAction::SetFlag("target_down".into())],
    }];
    w.start_mission(mission).expect("старт");
    assert_eq!(
        events(&mut w),
        [
            changed("kill", ObjectiveStatus::Active),
            changed("kill", ObjectiveStatus::Done),
            changed("extract", ObjectiveStatus::Active),
        ],
        "цель решается по состоянию мира: убитый до старта засчитан"
    );
    frame(&mut w, FAR);
    assert!(
        !w.mission().is_some_and(|m| m.has_flag("target_down")),
        "триггер видит только события после старта"
    );
}

#[test]
fn tick_without_body_report_does_not_use_stale_body() {
    let (mut w, target, _) = world();
    w.start_mission(polygon()).expect("старт");
    let inside = Vec3::new(0.0, 0.0, 30.0);
    frame(&mut w, inside);
    w.push(Command::Incapacitate { agent: target })
        .expect("команда");
    w.tick(step(), &ground());
    assert_eq!(
        mission_events(&events(&mut w)),
        [
            changed("kill", ObjectiveStatus::Done),
            changed("extract", ObjectiveStatus::Active),
        ],
        "такт без отчёта тела в этом кадре не засчитывает зону по телу прошлого кадра"
    );
    let tick = mission_events(&frame(&mut w, inside));
    assert_eq!(
        tick,
        [changed("extract", ObjectiveStatus::Done), completed()]
    );
}
