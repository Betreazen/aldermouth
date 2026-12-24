//! Такт мира с охраной: восприятие, мозг, команды агентам, крики и устранение на мире из
//! коробок. Правила восприятия и мозга проверяют их собственные тесты; здесь — сборка входов
//! такта и порядок.

use std::sync::Arc;

use glam::Vec3;

use super::*;
use crate::ai::brain::PatrolPoint;
use crate::awareness::AwarenessState;
use crate::noise::{NoiseEvent, NoiseThreat};
use crate::test_support::{self, BoxWorld};
use crate::vision::Eye;

const DT: f64 = 1.0 / 60.0;
const EYE_HEIGHT: f32 = 1.62;
const CHEST_HEIGHT: f32 = 0.9;

fn world() -> World {
    World::new(Arc::new(test_support::tuning()), RunSeed(7))
}

fn open() -> BoxWorld {
    BoxWorld::default()
}

fn step() -> TickDelta {
    TickDelta::unscaled(DT).expect("шаг такта")
}

/// Охранник в `at`, смотрит по `forward`, без маршрута (стоит дома). Событие появления забрано.
fn guard(w: &mut World, content: &str, at: Vec3, forward: Vec3) -> AgentIndex {
    let agent = w
        .spawn_agent(
            ContentId::new(content),
            ArchetypeId::new("guard"),
            Pose {
                position: at,
                forward,
            },
            Vec::new(),
        )
        .expect("охранник");
    report_pose(w, agent, at, forward, false);
    let spawned = w.drain_events();
    assert!(matches!(
        spawned.as_slice(),
        [EventRecord {
            event: WorldEvent::AgentSpawned { .. },
            ..
        }]
    ));
    agent
}

fn report_pose(w: &mut World, agent: AgentIndex, at: Vec3, forward: Vec3, reached: bool) {
    w.report_agent_pose(
        agent,
        AgentPose {
            pose: Pose {
                position: at,
                forward,
            },
            eye: Eye {
                position: at + Vec3::Y * EYE_HEIGHT,
                forward,
            },
            chest: at + Vec3::Y * CHEST_HEIGHT,
            reached,
        },
    )
    .expect("поза агента");
}

/// Игрок стоя в `feet`: точки профиля `player`.
fn report_player(w: &mut World, feet: Vec3) {
    w.report_target(
        TargetKey::Player,
        "player",
        feet,
        1.0,
        [
            ("Head", feet + Vec3::Y * 1.62),
            ("Chest", feet + Vec3::Y * 0.9),
            ("Feet", feet + Vec3::Y * 0.35),
        ],
    )
    .expect("цель игрока");
}

/// Тело охранника: три точки у земли рядом со ступнями, вдоль X.
fn report_body(w: &mut World, agent: AgentIndex, feet: Vec3) {
    w.report_target(TargetKey::Body(agent), "body", feet, 1.0, body_points(feet))
        .expect("цель тела");
}

fn body_points(feet: Vec3) -> [(&'static str, Vec3); 3] {
    let lift = feet + Vec3::Y * 0.3;
    [
        ("Head", lift + Vec3::X * 0.8),
        ("Torso", lift),
        ("Legs", lift - Vec3::X * 0.8),
    ]
}

fn run(w: &mut World, ticks: usize, space: &BoxWorld) -> Vec<EventRecord> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        let report = w.tick(step(), space);
        assert!(report.problems.is_empty(), "проблемы такта: {report:?}");
        events.extend(w.drain_events());
    }
    events
}

fn awareness(w: &World, agent: AgentIndex) -> AwarenessState {
    w.agents()
        .get(agent)
        .expect("агент")
        .command()
        .display
        .awareness
}

fn shouts_of(events: &[EventRecord], agent: AgentIndex) -> usize {
    events
        .iter()
        .filter(|r| {
            matches!(
                r.event,
                WorldEvent::Noise {
                    event: NoiseEvent::Shout,
                    threat: None,
                    source: Some(s),
                    ..
                } if s == agent
            )
        })
        .count()
}

#[test]
fn spawned_guard_patrols_its_route() {
    let mut w = world();
    let route = vec![
        PatrolPoint {
            position: Vec3::new(5.0, 0.0, 0.0),
            wait: 1.0,
            facing: None,
        },
        PatrolPoint {
            position: Vec3::new(5.0, 0.0, 5.0),
            wait: 1.0,
            facing: None,
        },
    ];
    let agent = w
        .spawn_agent(
            ContentId::new("patrol"),
            ArchetypeId::new("guard"),
            Pose {
                position: Vec3::ZERO,
                forward: Vec3::NEG_Z,
            },
            route,
        )
        .expect("патруль");
    run(&mut w, 1, &open());
    let command = *w.agents().get(agent).expect("агент").command();
    let tuning = test_support::tuning();
    let behaviour = tuning.behaviour_profile("guard").expect("профиль guard");
    assert_eq!(command.move_to, Some(Vec3::new(5.0, 0.0, 0.0)));
    assert_eq!(command.speed, behaviour.patrol_speed);
    assert_eq!(command.display.awareness, AwarenessState::Unaware);
    assert!(!command.catch_intruder);
}

#[test]
fn player_in_front_raises_alarm_and_shout_is_heard_next_tick() {
    let mut w = world();
    let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
    // Союзник далеко сбоку, отвернулся: игрока не видит, крик слышит.
    let buddy = guard(&mut w, "buddy", Vec3::new(15.0, 0.0, 0.0), Vec3::X);
    report_player(&mut w, Vec3::new(0.0, 0.0, -3.0));

    let mut events = Vec::new();
    let mut alarm_tick = None;
    for tick in 0..240 {
        events.extend(run(&mut w, 1, &open()));
        if shouts_of(&events, watcher) > 0 {
            alarm_tick = Some(tick);
            break;
        }
    }
    let alarm_tick = alarm_tick.expect("Watcher поднял тревогу и крикнул");
    assert_eq!(awareness(&w, watcher), AwarenessState::Alerted);
    assert_eq!(
        awareness(&w, buddy),
        AwarenessState::Unaware,
        "крик слышен только в следующем такте (было на такте {alarm_tick})"
    );
    let shout = events
        .iter()
        .find_map(|r| match r.event {
            WorldEvent::Noise {
                event: NoiseEvent::Shout,
                position,
                ..
            } => Some(position),
            _ => None,
        })
        .expect("крик");
    assert_eq!(
        shout,
        Vec3::Y * EYE_HEIGHT,
        "крик звучит из глаз кричавшего"
    );

    // Следующие такты: союзник обыскивает место, кричавший свой крик не слышит и не кричит снова.
    let after = run(&mut w, 5, &open());
    assert_eq!(awareness(&w, buddy), AwarenessState::Searching);
    assert_eq!(awareness(&w, watcher), AwarenessState::Alerted);
    assert_eq!(
        shouts_of(&after, watcher),
        0,
        "до паузы между криками — один крик"
    );
}

#[test]
fn takedown_downs_agent_and_body_is_found() {
    let mut w = world();
    let victim = guard(&mut w, "victim", Vec3::new(0.0, 0.0, -6.0), Vec3::NEG_Z);
    let buddy = guard(&mut w, "buddy", Vec3::ZERO, Vec3::NEG_Z);
    report_player(&mut w, Vec3::new(40.0, 0.0, 40.0));
    run(&mut w, 30, &open());
    assert_eq!(w.observer_count(), 2);

    report_body(&mut w, victim, Vec3::new(0.0, 0.0, -6.0));
    w.push(Command::Takedown {
        victim,
        kind: DownKind::Kill,
    })
    .expect("устранение");
    let events = run(&mut w, 1, &open());
    let kinds: Vec<_> = events
        .iter()
        .map(|r| match r.event {
            WorldEvent::AgentDown {
                agent,
                kind,
                cause,
                by,
            } => format!("down {agent} {kind:?} {cause:?} {by:?}"),
            WorldEvent::Noise { event, .. } => format!("noise {}", event.key()),
            ref other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "down #0 Kill Takedown Some(Player)",
            "noise body_fall",
            "noise takedown"
        ],
        "сначала падение, затем шумы в прежнем порядке"
    );
    assert_eq!(w.observer_count(), 1, "устранённый больше не наблюдает");
    assert!(matches!(
        w.agents().get(victim).expect("агент").life(),
        Life::Down {
            kind: DownKind::Kill,
            cause: DownCause::Takedown
        }
    ));
    run(&mut w, 30, &open());
    assert_eq!(
        awareness(&w, buddy),
        AwarenessState::Searching,
        "союзник видит тело (и слышал падение)"
    );

    w.push(Command::Takedown {
        victim,
        kind: DownKind::Kill,
    })
    .expect("повтор принят");
    assert!(
        run(&mut w, 1, &open()).is_empty(),
        "устранённого не устранить второй раз"
    );
}

#[test]
fn incapacitate_has_no_takedown_noise() {
    let mut w = world();
    let agent = guard(&mut w, "victim", Vec3::ZERO, Vec3::NEG_Z);
    w.push(Command::Incapacitate { agent })
        .expect("сценарий стенда");
    let events = run(&mut w, 1, &open());
    assert!(matches!(
        events[0].event,
        WorldEvent::AgentDown {
            cause: DownCause::Scripted,
            by: None,
            ..
        }
    ));
    let noises: Vec<_> = events
        .iter()
        .filter_map(|r| match r.event {
            WorldEvent::Noise { event, threat, .. } => Some((event, threat)),
            _ => None,
        })
        .collect();
    let tuning = test_support::tuning();
    assert_eq!(
        noises,
        [(
            NoiseEvent::BodyFall,
            tuning.noise.threat_of(NoiseEvent::BodyFall)
        )]
    );
}

/// Сценарное устранение (команда стенда) исполняется, не перепроверяя правило тихого убийства:
/// жертва в тревоге всё равно падает, отказа нет. Своё устранение игрок решает в ядре (
/// `world::player`).
#[test]
fn takedown_is_not_rechecked_when_victim_alerts_next_tick() {
    let mut w = world();
    let victim = guard(&mut w, "victim", Vec3::ZERO, Vec3::NEG_Z);
    report_player(&mut w, Vec3::new(0.0, 0.0, -3.0));
    let mut alerted = false;
    for _ in 0..240 {
        run(&mut w, 1, &open());
        if awareness(&w, victim) == AwarenessState::Alerted {
            alerted = true;
            break;
        }
    }
    assert!(alerted, "жертва в тревоге к такту применения команды");
    w.push(Command::Takedown {
        victim,
        kind: DownKind::Kill,
    })
    .expect("устранение");
    let events = run(&mut w, 1, &open());
    assert!(
        events.iter().any(|r| r.event
            == WorldEvent::AgentDown {
                agent: victim,
                kind: DownKind::Kill,
                cause: DownCause::Takedown,
                by: Some(Actor::Player),
            }),
        "устранение прошло"
    );
    assert!(
        !events
            .iter()
            .any(|r| matches!(r.event, WorldEvent::TakedownRefused { .. })),
        "отказа нет"
    );
}

#[test]
fn raise_alarm_is_heard_by_allies_but_not_by_shouter() {
    let mut w = world();
    let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
    let buddy = guard(&mut w, "buddy", Vec3::new(6.0, 0.0, 0.0), Vec3::X);
    w.push(Command::RaiseAlarm {
        agent: watcher,
        intruder_at: Vec3::new(0.0, 0.0, -5.0),
    })
    .expect("крик стенда");
    let events = run(&mut w, 10, &open());
    assert_eq!(shouts_of(&events, watcher), 1);
    assert_eq!(awareness(&w, buddy), AwarenessState::Searching);
    assert_eq!(awareness(&w, watcher), AwarenessState::Unaware);
}

#[test]
fn wall_blocks_sight() {
    let mut w = world();
    let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
    report_player(&mut w, Vec3::new(0.0, 0.0, -5.0));
    let wall = BoxWorld::default().with_box(Vec3::new(-2.0, 0.0, -2.6), Vec3::new(2.0, 3.0, -2.4));
    run(&mut w, 120, &wall);
    assert_eq!(awareness(&w, watcher), AwarenessState::Unaware);
}

#[test]
fn noise_from_command_reaches_guard_in_the_same_tick() {
    let mut w = world();
    let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
    w.push(Command::EmitNoise {
        event: NoiseEvent::Landing,
        position: Vec3::new(0.0, EYE_HEIGHT, 1.5),
        radius: Some(20.0),
        source: None,
    })
    .expect("шум");
    // Один наблюдатель обновляется по кругу 12 Гц: за пять тактов — хотя бы раз.
    run(&mut w, 5, &open());
    assert_ne!(awareness(&w, watcher), AwarenessState::Unaware);
    let snapshot = w.agent_awareness(watcher).expect("осведомлённость живого");
    assert_eq!(snapshot.focus, Some(Vec3::new(0.0, EYE_HEIGHT, 1.5)));
}

#[test]
fn brain_thinks_every_tick_at_physics_rate() {
    let mut w = world();
    let route = vec![
        PatrolPoint {
            position: Vec3::new(3.0, 0.0, 0.0),
            wait: 0.5,
            facing: None,
        },
        PatrolPoint {
            position: Vec3::new(30.0, 0.0, 0.0),
            wait: 0.5,
            facing: None,
        },
    ];
    let agent = w
        .spawn_agent(
            ContentId::new("post"),
            ArchetypeId::new("guard"),
            Pose {
                position: Vec3::ZERO,
                forward: Vec3::NEG_Z,
            },
            route,
        )
        .expect("пост");
    // Стоит в первой точке маршрута: пауза 0,5 с идёт по шагу каждого такта (30 тактов при 60 Гц),
    // затем команда — идти ко второй.
    report_pose(&mut w, agent, Vec3::new(3.0, 0.0, 0.0), Vec3::NEG_Z, false);
    let mut waited = 0;
    for _ in 0..60 {
        run(&mut w, 1, &open());
        let command = *w.agents().get(agent).expect("агент").command();
        if command.move_to.is_none() {
            waited += 1;
        }
    }
    assert!(
        (29..=31).contains(&waited),
        "пауза в точке — 30 тактов по 1/60 с: {waited}"
    );
}

#[test]
fn same_seed_and_tape_give_same_events_and_state() {
    let tape = || {
        let mut w = world();
        let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
        let buddy = guard(&mut w, "buddy", Vec3::new(4.0, 0.0, 0.0), Vec3::NEG_Z);
        report_player(&mut w, Vec3::new(0.0, 0.0, -4.0));
        let mut events = run(&mut w, 90, &open());
        report_body(&mut w, buddy, Vec3::new(4.0, 0.0, 0.0));
        w.push(Command::Takedown {
            victim: buddy,
            kind: DownKind::Kill,
        })
        .expect("устранение");
        events.extend(run(&mut w, 90, &open()));
        let _ = watcher;
        (
            events,
            serde_json::to_string(&w).expect("сериализация мира"),
        )
    };
    let (a, json_a) = tape();
    let (b, json_b) = tape();
    assert_eq!(a, b);
    assert_eq!(json_a, json_b);
    assert!(
        a.iter()
            .any(|r| matches!(r.event, WorldEvent::AgentDown { .. }))
    );
}

#[test]
fn report_errors_are_explicit() {
    let mut w = world();
    let agent = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
    assert!(matches!(
        w.report_target(
            TargetKey::Player,
            "dragon",
            Vec3::ZERO,
            1.0,
            [("Head", Vec3::Y)]
        ),
        Err(WorldError::UnknownTargetProfile(_))
    ));
    assert_eq!(
        w.report_target(
            TargetKey::Body(AgentIndex::new(3)),
            "body",
            Vec3::ZERO,
            1.0,
            [("Torso", Vec3::Y)]
        ),
        Err(WorldError::UnknownAgent(AgentIndex::new(3)))
    );
    let mut bad = AgentPose {
        pose: Pose {
            position: Vec3::ZERO,
            forward: Vec3::NEG_Z,
        },
        eye: Eye {
            position: Vec3::NAN,
            forward: Vec3::NEG_Z,
        },
        chest: Vec3::Y,
        reached: false,
    };
    assert!(matches!(
        w.report_agent_pose(agent, bad),
        Err(WorldError::NonFinite { .. })
    ));
    bad.eye.position = Vec3::Y;
    assert!(w.report_agent_pose(agent, bad).is_ok());
    assert!(matches!(
        w.push(Command::RaiseAlarm {
            agent,
            intruder_at: Vec3::INFINITY,
        }),
        Err(WorldError::NonFinite { .. })
    ));
}

#[test]
fn downed_agents_body_is_seen_only_after_down_and_player_first() {
    let mut w = world();
    let victim = guard(&mut w, "victim", Vec3::new(0.0, 0.0, -5.0), Vec3::NEG_Z);
    let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
    // Точку тела охранник отдаёт всегда; живой — не тело.
    report_body(&mut w, victim, Vec3::new(0.0, 0.0, -5.0));
    run(&mut w, 60, &open());
    assert_eq!(awareness(&w, watcher), AwarenessState::Unaware);
    assert_eq!(
        NoiseThreat::Major,
        test_support::tuning()
            .noise
            .threat_of(NoiseEvent::BodyFall)
            .expect("класс падения тела")
    );
}

/// Вторая точка обыска агента `content` после громкого шума за спиной (первая — само место шума).
fn second_search_point(content: &str) -> Vec3 {
    let mut w = world();
    let agent = guard(&mut w, content, Vec3::ZERO, Vec3::NEG_Z);
    let noise_at = Vec3::new(0.0, EYE_HEIGHT, 1.5);
    for tick in 0..600 {
        if awareness(&w, agent) == AwarenessState::Searching {
            break;
        }
        if tick % 15 == 0 {
            w.push(Command::EmitNoise {
                event: NoiseEvent::Takedown,
                position: noise_at,
                radius: Some(10.0),
                source: None,
            })
            .expect("шум");
        }
        run(&mut w, 1, &open());
    }
    assert_eq!(
        awareness(&w, agent),
        AwarenessState::Searching,
        "{content}: обыск"
    );
    let first = w.agents().get(agent).expect("агент").command().move_to;
    let center = first.expect("идёт к месту шума");
    // Дошёл до места шума: после паузы — к следующей точке обыска.
    for _ in 0..600 {
        report_pose(
            &mut w,
            agent,
            Vec3::new(center.x, 0.0, center.z),
            Vec3::NEG_Z,
            false,
        );
        run(&mut w, 1, &open());
        if let Some(next) = w.agents().get(agent).expect("агент").command().move_to
            && next != center
        {
            return next;
        }
    }
    panic!("{content}: вторая точка обыска не наступила");
}

/// Случайность мозга — поток агента по `ContentId`: точки обыска повторяемы при том же
/// `ContentId` и зерне забега и разные у разных агентов. Раньше зерном был id экземпляра Godot, и
/// точки от прогона к прогону не повторялись.
#[test]
fn search_points_follow_content_id_stream() {
    let a = second_search_point("sergeant");
    assert_eq!(
        a,
        second_search_point("sergeant"),
        "тот же ContentId — те же точки"
    );
    assert_ne!(
        a,
        second_search_point("watchman"),
        "другой ContentId — другие точки"
    );
}

/// Шум без радиуса или класса в настройках (перечитаны на ходу без проверки) не звучит молча —
/// такт сообщает о нём.
#[test]
fn noise_without_tuning_is_reported() {
    let mut w = world();
    w.push(Command::EmitNoise {
        event: NoiseEvent::Takedown,
        position: Vec3::ZERO,
        radius: None,
        source: None,
    })
    .expect("шум принят по проверенным настройкам");
    let mut broken = test_support::tuning();
    broken.noise.threat.remove("takedown");
    w.retune(Arc::new(broken));
    let report = w.tick(step(), &open());
    assert_eq!(
        report.problems,
        [TickProblem::NoiseWithoutTuning(NoiseEvent::Takedown)]
    );
    assert!(w.drain_events().is_empty(), "шум не прозвучал");
}

/// Снимок HUD: тревога увидевшего игрока — наивысшая, её источник — он; чтение снимка
/// мир не меняет (сохранение до и после одно и то же).
#[test]
fn hud_snapshot_names_alerted_guard_and_changes_nothing() {
    let mut w = world();
    let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
    guard(&mut w, "buddy", Vec3::new(15.0, 0.0, 0.0), Vec3::X);
    assert_eq!(w.hud_snapshot().alert, None, "до восприятия все спокойны");
    report_player(&mut w, Vec3::new(0.0, 0.0, -3.0));
    for _ in 0..240 {
        run(&mut w, 1, &open());
        if awareness(&w, watcher) == AwarenessState::Alerted {
            break;
        }
    }
    let before = serde_json::to_string(&w).expect("мир");
    let alert = w.hud_snapshot().alert.expect("тревога в снимке");
    assert_eq!(alert.agent, watcher);
    assert_eq!(alert.state, AwarenessState::Alerted);
    assert_eq!(
        serde_json::to_string(&w).expect("мир"),
        before,
        "чтение снимка не меняет мир"
    );
}

/// Подозревающий вдали от игрока — ближайший, с расстоянием от цели игрока до его ступней.
#[test]
fn hud_snapshot_measures_nearest_suspect_from_player() {
    let mut w = world();
    let far = guard(&mut w, "far", Vec3::ZERO, Vec3::NEG_Z);
    let feet = Vec3::new(0.0, 0.0, -14.0);
    report_player(&mut w, feet);
    for _ in 0..240 {
        run(&mut w, 1, &open());
        if awareness(&w, far) != AwarenessState::Unaware {
            break;
        }
    }
    assert_eq!(
        awareness(&w, far),
        AwarenessState::Suspicious,
        "вдали — подозрение"
    );
    let suspect = w.hud_snapshot().suspect.expect("подозревающий в снимке");
    assert_eq!(suspect.agent, far);
    assert!(
        (suspect.distance - 14.0).abs() < 1e-4,
        "{}",
        suspect.distance
    );
}

/// Выведенный из строя охранник из снимка выпадает: его тревога — уже не тревога охраны.
#[test]
fn hud_snapshot_drops_downed_guard() {
    let mut w = world();
    let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
    report_player(&mut w, Vec3::new(0.0, 0.0, -3.0));
    for _ in 0..240 {
        run(&mut w, 1, &open());
        if awareness(&w, watcher) == AwarenessState::Alerted {
            break;
        }
    }
    assert_eq!(w.hud_snapshot().alert.map(|a| a.agent), Some(watcher));
    w.push(Command::Incapacitate { agent: watcher })
        .expect("сценарий стенда");
    run(&mut w, 1, &open());
    assert_eq!(w.hud_snapshot().alert, None, "тревоги охраны больше нет");
}

/// Союзник, услышавший крик, ищет, хотя игрока не видел: в снимке он — источник тревоги «поиск».
#[test]
fn hud_snapshot_reports_search_without_sight() {
    let mut w = world();
    let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
    let buddy = guard(&mut w, "buddy", Vec3::new(6.0, 0.0, 0.0), Vec3::X);
    w.push(Command::RaiseAlarm {
        agent: watcher,
        intruder_at: Vec3::new(0.0, 0.0, -5.0),
    })
    .expect("крик стенда");
    run(&mut w, 10, &open());
    assert_eq!(awareness(&w, buddy), AwarenessState::Searching);
    let snapshot = w.hud_snapshot();
    assert_eq!(
        snapshot.alert,
        Some(AlertSource {
            agent: buddy,
            state: AwarenessState::Searching,
        })
    );
    assert_eq!(snapshot.suspect, None, "ищущий — не подозревающий");
}

/// находка тела несёт вид тела — убит или оглушён; каждый охранник находит тело один раз.
#[test]
fn body_found_reports_kind() {
    for kind in [DownKind::Kill, DownKind::KnockOut] {
        let mut w = world();
        let at = Vec3::new(0.0, 0.0, -5.0);
        let victim = guard(&mut w, "victim", at, Vec3::NEG_Z);
        let watcher = guard(&mut w, "watcher", Vec3::ZERO, Vec3::NEG_Z);
        report_body(&mut w, victim, at);
        w.push(Command::Takedown { victim, kind })
            .expect("устранение");
        let found: Vec<_> = run(&mut w, 60, &open())
            .into_iter()
            .filter_map(|r| match r.event {
                WorldEvent::BodyFound { agent, body, kind } => Some((agent, body, kind)),
                _ => None,
            })
            .collect();
        assert_eq!(found, [(watcher, victim, kind)], "{kind:?}");
    }
}

/// у тела три точки — цель без точки из профиля отвергается, а не видна «наполовину» молча.
#[test]
fn target_without_profile_point_is_refused() {
    let mut w = world();
    let victim = guard(&mut w, "victim", Vec3::ZERO, Vec3::NEG_Z);
    assert_eq!(
        w.report_target(
            TargetKey::Body(victim),
            "body",
            Vec3::ZERO,
            1.0,
            [("Torso", Vec3::Y), ("Legs", Vec3::Y)]
        ),
        Err(WorldError::MissingTargetPoint {
            profile: "body".to_owned(),
            point: "Head".to_owned(),
        })
    );
}
