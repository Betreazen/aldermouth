//! Испытание в мире: зерно, итог по событиям такта, заморозка после итога,
//! нажатие без жертвы, повтор прогона. Кадр — как в игре: шаг и отчёт тела игрока, такт.

use std::sync::Arc;

use glam::Vec3;

use super::*;
use crate::challenge::{Challenge, ChallengeEnd, ChallengeRules};
use crate::level::{AwarenessLevel, FailWhen, Limits, ScoreFile, ScoreMetric, ScoreTerm};
use crate::mission::{Goal, Mission, ObjectiveDef, ObjectiveStatus};
use crate::noise::NoiseEvent;
use crate::test_support::{self, BoxWorld};

const DT: f64 = 1.0 / 60.0;
const SEED: RunSeed = RunSeed(42);
const TARGET: &str = "patrol";
const OTHER: &str = "post";
const FAR: Vec3 = Vec3::new(30.0, 0.0, 30.0);
const EYE_HEIGHT: f32 = 1.62;
const CHEST_HEIGHT: f32 = 0.9;

fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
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
    // Глаза над полом: иначе луч слуха от шума к уху упирается в пол стенда.
    let eye = crate::vision::Eye {
        position: at + Vec3::Y * EYE_HEIGHT,
        forward: Vec3::NEG_Z,
    };
    let report = AgentPose {
        pose,
        eye,
        chest: at + Vec3::Y * CHEST_HEIGHT,
        reached: false,
    };
    w.report_agent_pose(agent, report).expect("поза агента");
    agent
}

fn world(seed: RunSeed) -> (World, AgentIndex, AgentIndex) {
    let mut w = World::new(Arc::new(test_support::tuning()), seed);
    let target = guard(&mut w, TARGET, Vec3::new(0.0, 0.0, -20.0));
    let other = guard(&mut w, OTHER, Vec3::new(-30.0, 0.0, -20.0));
    w.drain_events();
    (w, target, other)
}

/// Испытание: устранить `TARGET` за `time_s`, при насторожившемся охраннике — провал.
fn challenge(time_s: f64) -> Challenge {
    Challenge {
        id: ContentId::new("trial"),
        mission: Mission {
            id: ContentId::new("trial"),
            objectives: vec![ObjectiveDef {
                id: ContentId::new("kill"),
                required: true,
                requires: Vec::new(),
                goal: Goal::Eliminate {
                    target: ContentId::new(TARGET),
                },
            }],
            triggers: Vec::new(),
        },
        seed: SEED,
        rules: ChallengeRules {
            limits: Limits {
                time_s,
                blinks: Some(0),
                wasted_presses: None,
                takedowns: None,
            },
            fail: vec![FailWhen::Awareness {
                level: AwarenessLevel::Suspicious,
            }],
            score: ScoreFile {
                base: 1000.0,
                terms: vec![ScoreTerm {
                    metric: ScoreMetric::TimeS,
                    k: -10.0,
                }],
            },
        },
    }
}

/// Кадр: игрок стоит в `feet` с намерением `intent`, такт, события такта.
fn frame_with(w: &mut World, feet: Vec3, intent: PlayerIntent) -> Vec<WorldEvent> {
    let space = ground();
    let body = PlayerBody {
        feet,
        velocity: Vec3::ZERO,
        on_floor: true,
        floor_normal: Vec3::Y,
    };
    w.player_step(intent, body, DT, &space).expect("шаг игрока");
    let pose = PlayerPose {
        feet,
        eye: feet + Vec3::Y * 1.65,
        aim: Vec3::NEG_Z,
    };
    w.report_player_pose(pose, DT, &space).expect("отчёт тела");
    w.tick(TickDelta::unscaled(DT).expect("шаг такта"), &space);
    w.drain_events().into_iter().map(|r| r.event).collect()
}

fn frame(w: &mut World) -> Vec<WorldEvent> {
    frame_with(w, FAR, PlayerIntent::default())
}

fn finished(events: &[WorldEvent]) -> Vec<WorldEvent> {
    events
        .iter()
        .filter(|e| matches!(e, WorldEvent::ChallengeFinished { .. }))
        .cloned()
        .collect()
}

fn end(w: &World) -> Option<String> {
    w.challenge()?.end().map(ChallengeEnd::key)
}

#[test]
fn start_needs_world_seeded_with_challenge_seed() {
    let (mut w, _, _) = world(RunSeed(1));
    assert_eq!(
        w.start_challenge(challenge(60.0)),
        Err(WorldError::ChallengeSeedMismatch {
            challenge: ContentId::new("trial"),
            world: 1,
            expected: 42,
        })
    );
    assert!(w.mission().is_none() && w.challenge().is_none());
    let (mut w, _, _) = world(SEED);
    w.start_challenge(challenge(60.0)).expect("старт");
    assert_eq!(
        w.start_challenge(challenge(60.0)),
        Err(WorldError::MissionAlreadyStarted)
    );
}

#[test]
fn player_takedown_of_target_finishes_with_success_once() {
    let (mut w, target, _) = world(SEED);
    w.start_challenge(challenge(60.0)).expect("старт");
    for _ in 0..30 {
        assert!(finished(&frame(&mut w)).is_empty());
    }
    w.push(Command::Takedown {
        victim: target,
        kind: DownKind::Kill,
    })
    .expect("команда");
    let tick = frame(&mut w);
    let result = finished(&tick);
    assert_eq!(result.len(), 1, "{tick:?}");
    let WorldEvent::ChallengeFinished {
        success,
        time_s,
        score,
        metrics,
        ..
    } = &result[0]
    else {
        unreachable!()
    };
    assert!(*success);
    assert!((time_s - 31.0 * DT).abs() < 1e-9, "{time_s}");
    assert!((score - (1000.0 - 10.0 * 31.0 * DT)).abs() < 1e-9);
    assert_eq!(metrics.takedowns, 1);
    let last = tick.last().expect("события такта");
    assert!(
        matches!(last, WorldEvent::ChallengeFinished { .. }),
        "итог — последнее событие такта: {tick:?}"
    );
    for _ in 0..10 {
        assert!(finished(&frame(&mut w)).is_empty(), "итог — ровно один");
    }
}

#[test]
fn time_up_freezes_mission() {
    let (mut w, target, _) = world(SEED);
    w.start_challenge(challenge(0.5)).expect("старт");
    let mut results = Vec::new();
    for _ in 0..30 {
        results.extend(finished(&frame(&mut w)));
    }
    assert_eq!(results.len(), 1);
    assert_eq!(end(&w).as_deref(), Some("time_up"));
    w.push(Command::Incapacitate { agent: target })
        .expect("команда");
    let tick = frame(&mut w);
    assert!(
        !tick.iter().any(|e| matches!(
            e,
            WorldEvent::ObjectiveChanged { .. } | WorldEvent::MissionCompleted { .. }
        )),
        "после итога цели замерли: {tick:?}"
    );
    let mission = w.mission().expect("миссия");
    assert_eq!(
        mission.status(&ContentId::new("kill")),
        Some(ObjectiveStatus::Active)
    );
    assert!(finished(&tick).is_empty());
}

#[test]
fn failure_beats_completion_in_the_same_tick() {
    let (mut w, target, _) = world(SEED);
    w.start_challenge(challenge(30.0 * DT)).expect("старт");
    for _ in 0..29 {
        frame(&mut w);
    }
    w.push(Command::Incapacitate { agent: target })
        .expect("команда");
    let tick = frame(&mut w);
    assert_eq!(end(&w).as_deref(), Some("time_up"), "{tick:?}");
    assert!(
        !tick
            .iter()
            .any(|e| matches!(e, WorldEvent::MissionCompleted { .. })),
        "миссия в такте провала не шагает"
    );
}

#[test]
fn noise_that_alarms_another_guard_fails_by_awareness() {
    let (mut w, _, _) = world(SEED);
    w.start_challenge(challenge(60.0)).expect("старт");
    w.push(Command::EmitNoise {
        event: NoiseEvent::Landing,
        position: Vec3::new(-30.0, 1.6, -18.5),
        radius: Some(20.0),
        source: None,
    })
    .expect("шум");
    let mut results = Vec::new();
    for _ in 0..10 {
        results.extend(finished(&frame(&mut w)));
    }
    assert_eq!(results.len(), 1);
    let WorldEvent::ChallengeFinished { end, success, .. } = &results[0] else {
        unreachable!()
    };
    assert!(!success);
    assert_eq!(
        end,
        &ChallengeEnd::Awareness {
            agent: ContentId::new(OTHER),
            level: AwarenessLevel::Suspicious,
        }
    );
}

/// нажатие устранения без намеченной жертвы — не попытка: событий нет, счётчик не видит.
#[test]
fn press_without_intended_victim_is_not_a_wasted_press() {
    let (mut w, _, _) = world(SEED);
    w.start_challenge(challenge(60.0)).expect("старт");
    let press = PlayerIntent {
        attack_pressed: true,
        ..PlayerIntent::default()
    };
    for _ in 0..20 {
        let tick = frame_with(&mut w, FAR, press);
        assert!(
            !tick
                .iter()
                .any(|e| matches!(e, WorldEvent::TakedownRefused { .. })),
            "{tick:?}"
        );
    }
    let challenge = w.challenge().expect("испытание");
    assert_eq!(challenge.metrics().wasted_presses, 0);
    assert!(!challenge.is_finished());
}

/// Один сценарий с одним зерном — один итог (до последнего бита).
#[test]
fn same_seed_and_input_give_same_result() {
    let run = || {
        let (mut w, target, _) = world(SEED);
        w.start_challenge(challenge(60.0)).expect("старт");
        let mut results = Vec::new();
        for i in 0..90 {
            if i == 70 {
                w.push(Command::Takedown {
                    victim: target,
                    kind: DownKind::Kill,
                })
                .expect("команда");
            }
            results.extend(finished(&frame(&mut w)));
        }
        results
    };
    let first = run();
    assert_eq!(first.len(), 1);
    assert_eq!(first, run());
}

/// Время 30 с при шаге 1/60: сумма шагов в `f64` расходится с 30 на ~1e-12, а итог — ровно в такте
/// 1800, не на такт позже.
#[test]
fn time_limit_ends_on_its_tick_despite_float_sum() {
    let (mut w, _, _) = world(SEED);
    w.start_challenge(challenge(30.0)).expect("старт");
    let mut ticks = 0;
    loop {
        ticks += 1;
        if !finished(&frame(&mut w)).is_empty() {
            break;
        }
        assert!(ticks < 2000, "время не вышло");
    }
    assert_eq!(ticks, 1800);
}

/// Испытание попадает в сохранение мира без правил (они — данные уровня); у обычной
/// миссии поля нет.
#[test]
fn challenge_is_saved_with_world_without_rules() {
    let (mut w, _, _) = world(SEED);
    let plain = serde_json::to_value(&w).expect("мир сериализуется");
    assert!(plain.get("challenge").is_none(), "без испытания поля нет");
    w.start_challenge(challenge(60.0)).expect("старт");
    let saved = serde_json::to_value(&w).expect("мир сериализуется");
    let state = saved.get("challenge").expect("испытание в сохранении");
    assert!(state.get("metrics").is_some() && state.get("started_at").is_some());
    assert!(
        state.get("rules").is_none(),
        "правила — из данных, не из сохранения"
    );
}

/// Провал директора (переходное): команда `EndChallenge` даёт один итог с её причиной и
/// счётом по формуле; повтор в том же такте и команда после итога ничего не делают, счётчики
/// замирают.
#[test]
fn director_end_command_finishes_once_with_its_reason() {
    use crate::challenge::DirectorEnd;
    let (mut w, target, _) = world(SEED);
    w.start_challenge(challenge(60.0)).expect("старт");
    for _ in 0..59 {
        frame(&mut w);
    }
    for reason in [DirectorEnd::FellToDeath, DirectorEnd::Caught] {
        w.push(Command::EndChallenge { reason }).expect("команда");
    }
    let results = finished(&frame(&mut w));
    assert_eq!(results.len(), 1, "{results:?}");
    let WorldEvent::ChallengeFinished {
        success,
        end,
        time_s,
        score,
        ..
    } = &results[0]
    else {
        unreachable!()
    };
    assert!(!success);
    assert_eq!(
        end,
        &ChallengeEnd::Director {
            reason: DirectorEnd::FellToDeath
        },
        "причина — первая команда"
    );
    assert_eq!(end.key(), "fell_to_death");
    assert!(*time_s > 0.0);
    assert_eq!(*score, 0.0, "провал — счёт 0");
    w.push(Command::EndChallenge {
        reason: DirectorEnd::Caught,
    })
    .expect("команда после итога принимается");
    w.push(Command::Takedown {
        victim: target,
        kind: DownKind::Kill,
    })
    .expect("команда");
    for _ in 0..5 {
        assert!(finished(&frame(&mut w)).is_empty(), "итог — один");
    }
    let state = w.challenge().expect("испытание");
    assert_eq!(state.metrics().takedowns, 0, "после итога счётчики замерли");
    assert_eq!(
        state.end().map(ChallengeEnd::key).as_deref(),
        Some("fell_to_death")
    );
}

#[test]
fn director_end_without_challenge_is_refused() {
    let (mut w, _, _) = world(SEED);
    assert_eq!(
        w.push(Command::EndChallenge {
            reason: crate::challenge::DirectorEnd::Caught,
        }),
        Err(WorldError::NoChallenge)
    );
}
