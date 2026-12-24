//! Состояние испытания на событиях такта: ограничения, условия провала, счёт, один итог.

use glam::Vec3;

use super::state::{PlayerPhase, PlayerSupport};
use super::*;
use crate::awareness::AwarenessState;
use crate::level::{LevelData, ScoreTerm, load_dir};
use crate::test_support;
use crate::world::{
    Actor, AgentIndex, DownCause, DownKind, EventRecord, Tick, WorldError, WorldEvent,
};

const ID: &str = "trial";
const PATROL: &str = "patrol";

fn rules() -> ChallengeRules {
    ChallengeRules {
        limits: Limits {
            time_s: 60.0,
            blinks: None,
            wasted_presses: None,
            takedowns: None,
        },
        fail: Vec::new(),
        score: ScoreFile {
            base: 1000.0,
            terms: vec![
                ScoreTerm {
                    metric: ScoreMetric::TimeS,
                    k: -10.0,
                },
                ScoreTerm {
                    metric: ScoreMetric::WastedPresses,
                    k: -200.0,
                },
            ],
        },
    }
}

fn state(rules: ChallengeRules) -> ChallengeState {
    ChallengeState::new(ContentId::new(ID), rules, 0.0)
}

fn records(events: &[WorldEvent]) -> Vec<EventRecord> {
    events
        .iter()
        .enumerate()
        .map(|(i, e)| EventRecord {
            seq: i as u64,
            tick: Tick(1),
            event: e.clone(),
        })
        .collect()
}

fn blink(outcome: BlinkOutcome) -> WorldEvent {
    WorldEvent::BlinkFinished {
        outcome,
        feet: Vec3::ZERO,
    }
}

fn refused(reason: TakedownBlock) -> WorldEvent {
    WorldEvent::TakedownRefused {
        victim: AgentIndex::new(0),
        reason,
    }
}

fn down(by: Option<Actor>) -> WorldEvent {
    WorldEvent::AgentDown {
        agent: AgentIndex::new(0),
        kind: DownKind::Kill,
        cause: DownCause::Takedown,
        by,
    }
}

/// Шаг провала в момент `now` при охране в состоянии `states` (по порядку агентов).
fn check(
    s: &mut ChallengeState,
    events: &[WorldEvent],
    now: f64,
    states: &[AwarenessState],
) -> Option<WorldEvent> {
    let ids: Vec<ContentId> = (0..states.len())
        .map(|i| ContentId::new(format!("{PATROL}{i}")))
        .collect();
    let awareness: Vec<(&ContentId, AwarenessState)> =
        ids.iter().zip(states.iter().copied()).collect();
    let view = ChallengeView {
        now,
        awareness: &awareness,
        player: None,
    };
    s.check_failure(&records(events), &view)
}

/// Шаг провала с телом игрока: ступни `feet_y`, стоит ли на опоре.
fn check_body(
    s: &mut ChallengeState,
    events: &[WorldEvent],
    now: f64,
    feet_y: f32,
    on_floor: bool,
) -> Option<WorldEvent> {
    let view = ChallengeView {
        now,
        awareness: &[],
        player: Some(PlayerSupport {
            feet_y,
            on_floor,
            phase: PlayerPhase::Ground,
        }),
    };
    s.check_failure(&records(events), &view)
}

fn end_of(event: Option<WorldEvent>) -> Option<(bool, ChallengeEnd, f64, f64)> {
    match event? {
        WorldEvent::ChallengeFinished {
            success,
            end,
            time_s,
            score,
            ..
        } => Some((success, end, time_s, score)),
        _ => None,
    }
}

#[test]
fn quiet_tick_before_time_limit_finishes_nothing() {
    let mut s = state(rules());
    assert_eq!(check(&mut s, &[], 59.9, &[AwarenessState::Unaware]), None);
    assert!(!s.is_finished());
}

#[test]
fn time_limit_fails_when_reached() {
    let mut s = state(rules());
    let (success, end, time_s, score) = end_of(check(&mut s, &[], 60.0, &[])).expect("время вышло");
    assert!(!success);
    assert_eq!(end, ChallengeEnd::TimeUp);
    assert_eq!(time_s, 60.0);
    assert_eq!(score, 0.0, "провал — счёт 0");
}

#[test]
fn time_limit_counts_from_start() {
    let mut s = ChallengeState::new(ContentId::new(ID), rules(), 5.0);
    assert_eq!(check(&mut s, &[], 64.9, &[]), None);
    assert!(end_of(check(&mut s, &[], 65.0, &[])).is_some());
}

#[test]
fn blink_limit_fails_on_one_more_than_allowed() {
    let mut r = rules();
    r.limits.blinks = Some(2);
    let mut s = state(r);
    let two = [blink(BlinkOutcome::Stand), blink(BlinkOutcome::Hang)];
    assert_eq!(check(&mut s, &two, 1.0, &[]), None);
    let (_, end, ..) = end_of(check(&mut s, &[blink(BlinkOutcome::Stand)], 2.0, &[]))
        .expect("третий рывок — провал");
    assert_eq!(
        end,
        ChallengeEnd::Limit {
            metric: LimitMetric::Blinks
        }
    );
    assert_eq!(s.metrics().blinks, 3);
    assert_eq!(
        s.metrics().blink_outcomes,
        BlinkCounts {
            stand: 2,
            hang: 1,
            fall: 0
        }
    );
}

#[test]
fn zero_blinks_forbids_teleport() {
    let mut r = rules();
    r.limits.blinks = Some(0);
    let mut s = state(r);
    let (_, end, ..) =
        end_of(check(&mut s, &[blink(BlinkOutcome::Stand)], 1.0, &[])).expect("рывок запрещён");
    assert_eq!(
        end.key(),
        "forbidden_blink",
        "потолок 0 — запрет, своя причина"
    );
}

#[test]
fn wasted_press_limit_and_reasons() {
    let mut r = rules();
    r.limits.wasted_presses = Some(1);
    let mut s = state(r);
    assert_eq!(
        check(&mut s, &[refused(TakedownBlock::TooFar)], 1.0, &[]),
        None
    );
    let (_, end, time_s, score) = end_of(check(
        &mut s,
        &[refused(TakedownBlock::NotBehind)],
        2.0,
        &[],
    ))
    .expect("второе нажатие впустую — провал");
    assert_eq!(end.key(), "limit_wasted_presses");
    assert_eq!(time_s, 2.0);
    assert_eq!(score, 0.0, "провал — счёт 0, метрики пишутся");
    let by = s.metrics().wasted_by_reason;
    assert_eq!((by.too_far, by.not_behind, by.victim_alerted), (1, 1, 0));
}

#[test]
fn takedown_limit_counts_only_player_takedowns() {
    let mut r = rules();
    r.limits.takedowns = Some(0);
    let mut s = state(r);
    assert_eq!(
        check(&mut s, &[down(None)], 1.0, &[]),
        None,
        "сценарий — не устранение"
    );
    let (_, end, ..) = end_of(check(&mut s, &[down(Some(Actor::Player))], 2.0, &[]))
        .expect("устранение запрещено");
    assert_eq!(end.key(), "forbidden_takedown");
    assert_eq!(s.metrics().takedowns, 1);
}

#[test]
fn suspicious_level_is_reached_by_any_non_calm_state() {
    for state_now in [
        AwarenessState::Suspicious,
        AwarenessState::Searching,
        AwarenessState::Alerted,
    ] {
        let mut r = rules();
        r.fail = vec![FailWhen::Awareness {
            level: AwarenessLevel::Suspicious,
        }];
        let mut s = state(r);
        let (_, end, ..) = end_of(check(
            &mut s,
            &[],
            1.0,
            &[AwarenessState::Unaware, state_now],
        ))
        .expect("охранник насторожился");
        assert_eq!(
            end,
            ChallengeEnd::Awareness {
                agent: ContentId::new(format!("{PATROL}1")),
                level: AwarenessLevel::Suspicious
            }
        );
    }
}

#[test]
fn alert_level_needs_alert_threshold() {
    let mut r = rules();
    r.fail = vec![FailWhen::Awareness {
        level: AwarenessLevel::Alert,
    }];
    let mut s = state(r);
    assert_eq!(check(&mut s, &[], 1.0, &[AwarenessState::Suspicious]), None);
    let (_, end, ..) =
        end_of(check(&mut s, &[], 2.0, &[AwarenessState::Searching])).expect("поиск — тревога");
    assert_eq!(end.key(), "awareness_alert");
}

#[test]
fn blink_outcome_fails_on_that_outcome_only() {
    let mut r = rules();
    r.fail = vec![FailWhen::BlinkOutcome {
        outcome: BlinkOutcome::Fall,
    }];
    let mut s = state(r);
    assert_eq!(check(&mut s, &[blink(BlinkOutcome::Hang)], 1.0, &[]), None);
    let (_, end, ..) =
        end_of(check(&mut s, &[blink(BlinkOutcome::Fall)], 2.0, &[])).expect("падение");
    assert_eq!(
        end,
        ChallengeEnd::BlinkOutcome {
            outcome: BlinkOutcome::Fall
        }
    );
}

#[test]
fn first_failure_by_event_order_wins_and_tick_is_still_counted() {
    let mut r = rules();
    r.limits.wasted_presses = Some(0);
    r.fail = vec![
        FailWhen::BlinkOutcome {
            outcome: BlinkOutcome::Fall,
        },
        FailWhen::Awareness {
            level: AwarenessLevel::Suspicious,
        },
    ];
    let mut s = state(r);
    let events = [blink(BlinkOutcome::Fall), refused(TakedownBlock::TooFar)];
    let (_, end, ..) =
        end_of(check(&mut s, &events, 70.0, &[AwarenessState::Alerted])).expect("провал");
    assert_eq!(
        end.key(),
        "blink_fall",
        "события — раньше внимания и времени"
    );
    assert_eq!(s.metrics().wasted_presses, 1, "события такта посчитаны все");
}

#[test]
fn success_score_and_floor_at_zero() {
    let mut s = state(rules());
    let (success, end, time_s, score) = end_of(s.succeed(12.5)).expect("успех");
    assert!(success);
    assert_eq!(end, ChallengeEnd::Completed);
    assert_eq!(time_s, 12.5);
    assert_eq!(score, 875.0);

    let mut r = rules();
    r.score.base = 100.0;
    let mut s = state(r);
    let (.., score) = end_of(s.succeed(30.0)).expect("успех");
    assert_eq!(score, 0.0, "счёт не меньше 0");
}

#[test]
fn score_formula_uses_every_metric() {
    let metrics = ChallengeMetrics {
        blinks: 3,
        blink_outcomes: BlinkCounts {
            stand: 1,
            hang: 1,
            fall: 1,
        },
        wasted_presses: 2,
        wasted_by_reason: RefusalCounts::default(),
        takedowns: 1,
        ..ChallengeMetrics::default()
    };
    let term = |metric, k| ScoreTerm { metric, k };
    let formula = ScoreFile {
        base: 1000.0,
        terms: vec![
            term(ScoreMetric::TimeS, -10.0),
            term(ScoreMetric::Blinks, -100.0),
            term(ScoreMetric::BlinksStand, 1.0),
            term(ScoreMetric::BlinksHang, 2.0),
            term(ScoreMetric::BlinksFall, 4.0),
            term(ScoreMetric::WastedPresses, -200.0),
            term(ScoreMetric::Takedowns, 8.0),
        ],
    };
    assert_eq!(
        score(&formula, &metrics, 10.0),
        1000.0 - 100.0 - 300.0 + 1.0 + 2.0 + 4.0 - 400.0 + 8.0
    );
}

#[test]
fn result_is_given_exactly_once_and_then_frozen() {
    let mut r = rules();
    r.limits.blinks = Some(0);
    let mut s = state(r);
    assert!(end_of(check(&mut s, &[blink(BlinkOutcome::Stand)], 1.0, &[])).is_some());
    assert_eq!(check(&mut s, &[blink(BlinkOutcome::Stand)], 2.0, &[]), None);
    assert_eq!(check(&mut s, &[], 100.0, &[AwarenessState::Alerted]), None);
    assert_eq!(s.succeed(3.0), None);
    assert_eq!(s.metrics().blinks, 1, "после итога счётчики замерли");
    assert_eq!(
        s.end().map(ChallengeEnd::key).as_deref(),
        Some("forbidden_blink")
    );

    let mut s = state(rules());
    assert!(s.succeed(1.0).is_some());
    assert_eq!(s.succeed(2.0), None);
    assert_eq!(check(&mut s, &[], 100.0, &[]), None);
}

#[test]
fn challenge_is_built_from_fixture_with_its_area_and_seed() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/levels/minimal");
    let raw = load_dir(&dir).unwrap_or_else(|e| panic!("фикстура: {e}"));
    let level = LevelData::from_raw(raw, &test_support::tuning()).unwrap_or_else(|e| panic!("{e}"));
    let c = Challenge::from_level(&level, ID).expect("испытание");
    assert_eq!(c.id, ContentId::new(ID));
    assert_eq!(c.mission.id, ContentId::new(ID));
    assert_eq!(c.seed, RunSeed(7));
    assert_eq!(c.rules.limits.blinks, Some(0));
    assert_eq!(c.mission.objectives.len(), 2);
    match &c.mission.objectives[1].goal {
        crate::mission::Goal::Reach { area } => {
            assert_eq!(area.id, ContentId::new("dock"));
            assert_eq!(area.min, Vec3::new(10.0, 0.0, 10.0));
        }
        other => panic!("ожидалась цель reach, а пришло {other:?}"),
    }
    assert_eq!(
        Challenge::from_level(&level, "nope"),
        Err(WorldError::UnknownChallenge("nope".into()))
    );
}

#[test]
fn awareness_reason_is_the_highest_level_reached() {
    let mut r = rules();
    r.fail = vec![
        FailWhen::Awareness {
            level: AwarenessLevel::Suspicious,
        },
        FailWhen::Awareness {
            level: AwarenessLevel::Alert,
        },
    ];
    let mut s = state(r);
    let (_, end, ..) =
        end_of(check(&mut s, &[], 1.0, &[AwarenessState::Alerted])).expect("тревога");
    assert_eq!(end.key(), "awareness_alert", "порядок файла не важен");
}

/// потолок 0 — запрет, провал на первом нарушении с причиной `forbidden_<действие>`;
/// потолок больше 0 — прежняя `limit_<счётчик>` на N + 1.
#[test]
fn zero_ceiling_is_a_ban_with_its_own_reason() {
    let cases = [
        (
            LimitMetric::Takedowns,
            down(Some(Actor::Player)),
            "forbidden_takedown",
        ),
        (
            LimitMetric::WastedPresses,
            refused(TakedownBlock::TooFar),
            "forbidden_wasted_press",
        ),
    ];
    for (metric, event, key) in cases {
        let mut r = rules();
        match metric {
            LimitMetric::Takedowns => r.limits.takedowns = Some(0),
            LimitMetric::WastedPresses => r.limits.wasted_presses = Some(0),
            LimitMetric::Blinks => r.limits.blinks = Some(0),
        }
        let mut s = state(r);
        let (_, end, ..) = end_of(check(&mut s, &[event], 1.0, &[])).expect("запрет");
        assert_eq!(end.key(), key);
    }
    let mut r = rules();
    r.limits.blinks = Some(1);
    let mut s = state(r);
    let two = [blink(BlinkOutcome::Stand), blink(BlinkOutcome::Stand)];
    let (_, end, ..) = end_of(check(&mut s, &two, 1.0, &[])).expect("превышение");
    assert_eq!(
        end.key(),
        "limit_blinks",
        "потолок 1 — превышение, не запрет"
    );
}

fn landed_low_rules() -> ChallengeRules {
    let mut r = rules();
    r.fail = vec![FailWhen::LandedLow { above_start: 0.5 }];
    r
}

/// И3: после первого рывка ступни на опоре не выше старта + 0,5 м — провал `landed_low`.
/// До первого рывка земля старта — не провал; в воздухе и выше порога — тоже.
#[test]
fn landing_low_after_first_blink_fails() {
    let mut s = state(landed_low_rules());
    assert_eq!(
        check_body(&mut s, &[], 0.1, 2.0, true),
        None,
        "старт на 2 м, рывков нет"
    );
    assert_eq!(
        check_body(&mut s, &[], 0.2, 2.0, true),
        None,
        "до первого рывка — не провал"
    );
    assert_eq!(
        check_body(&mut s, &[blink(BlinkOutcome::Hang)], 0.3, 4.0, false),
        None,
        "вис — не опора"
    );
    assert_eq!(
        check_body(&mut s, &[], 0.4, 2.3, false),
        None,
        "в воздухе — не опора"
    );
    assert_eq!(
        check_body(&mut s, &[], 0.5, 2.6, true),
        None,
        "выше старта на 0,6 — не провал"
    );
    let (success, end, ..) =
        end_of(check_body(&mut s, &[], 0.6, 2.5, true)).expect("на опоре у земли — провал");
    assert!(!success);
    assert_eq!(end.key(), "landed_low");
}

/// Высота старта — ступни первого кадра испытания; кадры без тела её не задают.
#[test]
fn start_height_is_feet_of_first_seen_body() {
    let mut s = state(landed_low_rules());
    assert_eq!(check(&mut s, &[blink(BlinkOutcome::Stand)], 0.1, &[]), None);
    assert_eq!(
        check_body(&mut s, &[], 0.2, 6.0, true),
        None,
        "первое тело: старт 6 м"
    );
    let (.., time_s, _) =
        end_of(check_body(&mut s, &[], 0.3, 6.4, true)).expect("ниже старта + 0,5");
    assert_eq!(time_s, 0.3);
}

/// Шаг с телом игрока в режиме `phase` (на опоре — только в режиме «земля»).
fn step_phase(
    s: &mut ChallengeState,
    events: &[WorldEvent],
    now: f64,
    feet_y: f32,
    phase: PlayerPhase,
) {
    let view = ChallengeView {
        now,
        awareness: &[],
        player: Some(PlayerSupport {
            feet_y,
            on_floor: phase == PlayerPhase::Ground,
            phase,
        }),
    };
    assert_eq!(s.check_failure(&records(events), &view), None, "итога нет");
}

/// И3: подъём на уступ без рывка — `mantles`, набор высоты ступней между кадрами на земле —
/// `climb_height_m`; спуск набор не уменьшает.
#[test]
fn mantle_and_climb_without_blink_are_counted() {
    let mut s = state(rules());
    step_phase(&mut s, &[], 0.1, 0.0, PlayerPhase::Ground);
    step_phase(&mut s, &[], 0.2, 0.5, PlayerPhase::Mantle);
    step_phase(&mut s, &[], 0.3, 1.2, PlayerPhase::Mantle);
    step_phase(&mut s, &[], 0.4, 1.6, PlayerPhase::Ground);
    assert_eq!(s.metrics().mantles, 1, "один подъём, а не кадр подъёма");
    step_phase(&mut s, &[], 0.5, 0.0, PlayerPhase::Ground);
    step_phase(&mut s, &[], 0.6, 0.3, PlayerPhase::Ground);
    // Прыжок на ящик: в воздухе — не опора, высота считается между кадрами на земле.
    step_phase(&mut s, &[], 0.7, 1.4, PlayerPhase::Other);
    step_phase(&mut s, &[], 0.8, 1.3, PlayerPhase::Ground);
    let m = s.metrics();
    assert_eq!(m.mantles, 1, "прыжок — не подъём на уступ");
    assert!(
        (m.climb_height_m - 2.9).abs() < 1e-6,
        "1,6 + 0,3 + 1,0: {}",
        m.climb_height_m
    );
}

/// Рывок до следующего кадра на земле: ни высота, ни подъём из виса после него не считаются.
#[test]
fn climb_after_blink_is_not_counted() {
    let mut s = state(rules());
    step_phase(&mut s, &[], 0.1, 0.0, PlayerPhase::Ground);
    step_phase(&mut s, &[], 0.2, 2.0, PlayerPhase::Other);
    step_phase(
        &mut s,
        &[blink(BlinkOutcome::Hang)],
        0.3,
        4.0,
        PlayerPhase::Other,
    );
    step_phase(&mut s, &[], 0.4, 4.5, PlayerPhase::Mantle);
    step_phase(&mut s, &[], 0.5, 5.0, PlayerPhase::Ground);
    assert_eq!(s.metrics().mantles, 0, "подъём из виса после рывка");
    assert_eq!(s.metrics().climb_height_m, 0.0, "высота рывка");
    step_phase(&mut s, &[], 0.6, 5.5, PlayerPhase::Mantle);
    step_phase(&mut s, &[], 0.7, 6.2, PlayerPhase::Ground);
    assert_eq!(s.metrics().mantles, 1, "после земли — снова пешком");
    assert!((s.metrics().climb_height_m - 1.2).abs() < 1e-6);
}

/// Дрожание опоры на ровном месте (доли миллиметра за кадр) в набор высоты не копится; лестница и
/// склон — считаются.
#[test]
fn ground_jitter_is_not_climb() {
    let mut s = state(rules());
    for i in 0..600 {
        let jitter = if i % 2 == 0 { 0.0 } else { 0.001 };
        step_phase(
            &mut s,
            &[],
            f64::from(i) * 0.01,
            jitter,
            PlayerPhase::Ground,
        );
    }
    assert_eq!(s.metrics().climb_height_m, 0.0, "дрожание — не подъём");
    for i in 0..10 {
        let y = 0.03 * (i + 1) as f32;
        step_phase(
            &mut s,
            &[],
            7.0 + f64::from(i) * 0.01,
            y,
            PlayerPhase::Ground,
        );
    }
    assert!(
        (s.metrics().climb_height_m - 0.3).abs() < 1e-5,
        "склон: {}",
        s.metrics().climb_height_m
    );
}

/// Автоподъём тела на ступень (`plan_step_up`): ступни на земле за один кадр выше — набор высоты,
/// подъёма на уступ нет.
#[test]
fn step_up_counts_as_climb() {
    let mut s = state(rules());
    step_phase(&mut s, &[], 0.1, 0.0, PlayerPhase::Ground);
    step_phase(&mut s, &[], 0.2, 0.3, PlayerPhase::Ground);
    step_phase(&mut s, &[], 0.3, 0.6, PlayerPhase::Ground);
    assert!(
        (s.metrics().climb_height_m - 0.6).abs() < 1e-6,
        "{}",
        s.metrics().climb_height_m
    );
    assert_eq!(s.metrics().mantles, 0);
}

/// Падение с уступа набор не вычитает; повторный подъём с земли после падения считается снова.
#[test]
fn fall_does_not_subtract_and_climb_again_counts() {
    let mut s = state(rules());
    step_phase(&mut s, &[], 0.1, 0.0, PlayerPhase::Ground);
    step_phase(&mut s, &[], 0.2, 0.8, PlayerPhase::Mantle);
    step_phase(&mut s, &[], 0.3, 1.6, PlayerPhase::Ground);
    step_phase(&mut s, &[], 0.4, 1.0, PlayerPhase::Other);
    step_phase(&mut s, &[], 0.5, 0.0, PlayerPhase::Ground);
    assert!(
        (s.metrics().climb_height_m - 1.6).abs() < 1e-6,
        "падение не вычитает"
    );
    step_phase(&mut s, &[], 0.6, 0.8, PlayerPhase::Mantle);
    step_phase(&mut s, &[], 0.7, 1.6, PlayerPhase::Ground);
    let m = s.metrics();
    assert_eq!(m.mantles, 2, "оба подъёма");
    assert!(
        (m.climb_height_m - 3.2).abs() < 1e-6,
        "повторный подъём считается: {}",
        m.climb_height_m
    );
}
