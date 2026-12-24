use super::goal::{GOAL_RULES, select_goal};
use super::knowledge::Knowledge;
use super::legacy::LegacyBrain;
use super::*;
use crate::awareness::{AwarenessModel, AwarenessSnapshot, AwarenessState};
use crate::rng::Pcg32;
use crate::test_support::tuning;

const DT: f32 = 0.1;

fn behaviour() -> BehaviourProfile {
    tuning().guards.behaviours["guard"].clone()
}

fn snapshot(state: AwarenessState, focus: Option<Vec3>) -> AwarenessSnapshot {
    AwarenessSnapshot {
        state,
        focus,
        ..AwarenessModel::new().snapshot()
    }
}

fn input(awareness: AwarenessSnapshot, position: Vec3) -> BrainInput {
    BrainInput {
        awareness,
        position,
        reached_target: false,
        dt: DT,
    }
}

fn route() -> Vec<PatrolPoint> {
    vec![
        PatrolPoint {
            position: Vec3::ZERO,
            wait: 0.5,
            facing: None,
        },
        PatrolPoint {
            position: Vec3::new(10.0, 0.0, 0.0),
            wait: 0.5,
            facing: None,
        },
    ]
}

fn view(alert: AwarenessState) -> BrainView {
    BrainView {
        alert,
        focus: Some(Vec3::new(3.0, 0.0, 4.0)),
        focus_is_new: true,
        sees_intruder: true,
        alarm_is_new: false,
    }
}

// --- Знание ---

#[test]
fn knowledge_marks_new_focus_once() {
    let mut k = Knowledge::default();
    let mut s = snapshot(AwarenessState::Suspicious, Some(Vec3::X));
    s.focus_revision = 1;
    assert!(k.observe(&s).focus_is_new);
    assert!(!k.observe(&s).focus_is_new, "тот же фокус — не новый");
    s.focus_revision = 2;
    assert!(k.observe(&s).focus_is_new);
}

#[test]
fn knowledge_marks_new_alarm_once() {
    let mut k = Knowledge::default();
    let mut s = snapshot(AwarenessState::Alerted, Some(Vec3::X));
    assert!(
        !k.observe(&s).alarm_is_new,
        "ревизия 0 — тревоги ещё не было"
    );
    s.alarm_revision = 1;
    let seen = k.observe(&s);
    assert!(seen.alarm_is_new);
    assert_eq!(seen.alert, AwarenessState::Alerted);
    assert_eq!(seen.focus, Some(Vec3::X));
    assert!(!k.observe(&s).alarm_is_new);
}

// --- Выбор цели ---

#[test]
fn alerted_selects_chase() {
    let v = view(AwarenessState::Alerted);
    assert_eq!(
        select_goal(&v),
        Goal::Chase {
            target: v.focus,
            sees: true
        }
    );
}

#[test]
fn searching_selects_search_around_focus() {
    let v = view(AwarenessState::Searching);
    assert_eq!(
        select_goal(&v),
        Goal::Search {
            center: v.focus,
            fresh: true
        }
    );
}

#[test]
fn suspicious_selects_investigate_with_fresh_clue() {
    let v = BrainView {
        focus_is_new: false,
        ..view(AwarenessState::Suspicious)
    };
    assert_eq!(
        select_goal(&v),
        Goal::Investigate(Clue {
            position: v.focus,
            fresh: false
        })
    );
}

#[test]
fn calm_selects_routine() {
    assert_eq!(select_goal(&view(AwarenessState::Unaware)), Goal::Routine);
}

#[test]
fn rules_are_checked_in_order() {
    let kinds: Vec<Option<GuardMode>> = [
        AwarenessState::Alerted,
        AwarenessState::Searching,
        AwarenessState::Suspicious,
    ]
    .iter()
    .zip(GOAL_RULES)
    .map(|(&alert, rule)| rule(&view(alert)).map(|g| g.mode(GuardMode::Patrol)))
    .collect();
    assert_eq!(
        kinds,
        vec![
            Some(GuardMode::Chase),
            Some(GuardMode::Search),
            Some(GuardMode::Investigate)
        ],
        "порядок: погоня, поиск, проверка, затем распорядок"
    );
    let calm = view(AwarenessState::Unaware);
    assert!(GOAL_RULES.iter().all(|rule| rule(&calm).is_none()));
}

// --- Исполнители и переходы ---

#[test]
fn patrols_waits_and_moves_on() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 1);
    let calm = snapshot(AwarenessState::Unaware, None);

    let at_first = brain.think(&b, &input(calm, Vec3::ZERO));
    assert_eq!(at_first.move_target, None, "ждёт в первой точке");
    for _ in 0..5 {
        brain.think(&b, &input(calm, Vec3::ZERO));
    }
    let leaving = brain.think(&b, &input(calm, Vec3::ZERO));
    assert_eq!(leaving.move_target, Some(Vec3::new(10.0, 0.0, 0.0)));
    assert_eq!(leaving.speed, b.patrol_speed);
    assert_eq!(brain.goal(), Goal::Routine);
}

#[test]
fn suspicious_guard_freezes_then_investigates() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 1);
    let noise = Vec3::new(0.0, 0.0, 8.0);
    let mut s = snapshot(AwarenessState::Suspicious, Some(noise));
    s.focus_revision = 1;

    let first = brain.think(&b, &input(s, Vec3::ZERO));
    assert_eq!(first.mode, GuardMode::Investigate);
    assert_eq!(first.move_target, None, "сначала замирает");
    assert_eq!(first.look_at, None, "и не поворачивается сразу");
    assert_eq!(first.turn_speed, b.alert_turn_speed_deg);

    let frozen_steps = (b.hear_turn_delay / DT).ceil() as usize;
    let mut last = first;
    for _ in 0..frozen_steps {
        last = brain.think(&b, &input(s, Vec3::ZERO));
    }
    assert_eq!(last.move_target, None);
    assert_eq!(
        last.look_at,
        Some(noise),
        "после паузы медленно поворачивается"
    );
    assert!(
        last.turn_speed < b.turn_speed_deg,
        "на звук медленнее, чем в погоне"
    );

    let steps = (b.reaction_delay / DT).ceil() as usize + 1;
    for _ in 0..steps {
        last = brain.think(&b, &input(s, Vec3::ZERO));
    }
    assert_eq!(last.move_target, Some(noise));
    assert_eq!(last.speed, b.investigate_speed);
}

#[test]
fn alerted_guard_chases_shouts_once_and_catches() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 1);
    let intruder = Vec3::new(0.0, 0.0, 6.0);
    let mut s = snapshot(AwarenessState::Alerted, Some(intruder));
    s.sees_intruder = true;
    s.alarm_revision = 1;

    let first = brain.think(&b, &input(s, Vec3::ZERO));
    assert_eq!(first.mode, GuardMode::Chase);
    assert_eq!(
        first.turn_speed, b.turn_speed_deg,
        "в погоне — полная скорость поворота"
    );
    assert!(first.shout);
    assert!(!first.catch_intruder);
    assert!(
        !brain.think(&b, &input(s, Vec3::ZERO)).shout,
        "кричит один раз"
    );

    let close = brain.think(&b, &input(s, intruder - Vec3::Z * (b.catch_distance * 0.5)));
    assert!(close.catch_intruder);
}

#[test]
fn repeated_alarm_within_cooldown_is_silent() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 1);
    let mut s = snapshot(AwarenessState::Searching, Some(Vec3::X));
    s.alarm_revision = 1;
    assert!(brain.think(&b, &input(s, Vec3::ZERO)).shout);
    s.alarm_revision = 2;
    assert!(!brain.think(&b, &input(s, Vec3::ZERO)).shout);
}

#[test]
fn search_starts_at_focus_and_stays_in_radius() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 7);
    let center = Vec3::new(20.0, 0.0, 20.0);
    let mut s = snapshot(AwarenessState::Searching, Some(center));
    s.focus_revision = 1;
    let first = brain.think(&b, &input(s, Vec3::ZERO));
    assert_eq!(first.move_target, Some(center));
    assert_eq!(first.speed, b.search_speed);
    let points = brain.search_points();
    for p in points {
        assert!(p.distance(center) <= b.search_radius + 1e-4);
    }
    assert_eq!(points.len(), b.search_point_count as usize + 1);
}

#[test]
fn calms_down_and_returns_to_nearest_route_point() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 1);
    let mut s = snapshot(AwarenessState::Suspicious, Some(Vec3::new(9.0, 0.0, 3.0)));
    s.focus_revision = 1;
    brain.think(&b, &input(s, Vec3::new(9.0, 0.0, 2.0)));
    let back = brain.think(
        &b,
        &input(
            snapshot(AwarenessState::Unaware, None),
            Vec3::new(9.0, 0.0, 2.0),
        ),
    );
    assert_eq!(back.mode, GuardMode::Return);
    assert_eq!(brain.mode(), GuardMode::Return);
    assert_eq!(back.move_target, Some(Vec3::new(10.0, 0.0, 0.0)));
}

#[test]
fn investigate_reentry_reacts_again() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 1);
    let noise = Vec3::new(0.0, 0.0, 8.0);
    let mut s = snapshot(AwarenessState::Suspicious, Some(noise));
    s.focus_revision = 1;
    let steps = (b.reaction_delay / DT).ceil() as usize + 1;
    for _ in 0..steps {
        brain.think(&b, &input(s, Vec3::ZERO));
    }
    assert_eq!(
        brain.think(&b, &input(s, Vec3::ZERO)).move_target,
        Some(noise)
    );

    brain.think(
        &b,
        &input(snapshot(AwarenessState::Unaware, None), Vec3::ZERO),
    );
    let again = brain.think(&b, &input(s, Vec3::ZERO));
    assert_eq!(
        again.move_target, None,
        "новая проверка снова начинается с замирания"
    );
}

#[test]
fn fresh_clue_during_investigate_skips_reaction() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 1);
    let mut s = snapshot(AwarenessState::Suspicious, Some(Vec3::new(0.0, 0.0, 8.0)));
    s.focus_revision = 1;
    let first = brain.think(&b, &input(s, Vec3::ZERO));
    assert_eq!(first.move_target, None, "замер");

    let second_noise = Vec3::new(5.0, 0.0, 0.0);
    s.focus = Some(second_noise);
    s.focus_revision = 2;
    let next = brain.think(&b, &input(s, Vec3::ZERO));
    assert_eq!(
        next.move_target,
        Some(second_noise),
        "на новый звук — сразу"
    );
}

#[test]
fn search_replans_on_fresh_focus() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 3);
    let mut s = snapshot(AwarenessState::Searching, Some(Vec3::new(20.0, 0.0, 0.0)));
    s.focus_revision = 1;
    brain.think(&b, &input(s, Vec3::ZERO));
    let first_plan = brain.search_points().to_vec();
    brain.think(&b, &input(s, Vec3::ZERO));
    assert_eq!(
        brain.search_points(),
        first_plan,
        "без нового фокуса план тот же"
    );

    s.focus = Some(Vec3::new(-20.0, 0.0, 0.0));
    s.focus_revision = 2;
    let moved = brain.think(&b, &input(s, Vec3::ZERO));
    assert_eq!(moved.move_target, Some(Vec3::new(-20.0, 0.0, 0.0)));
    assert_ne!(brain.search_points(), first_plan);
}

#[test]
fn chase_then_search_plans_from_last_focus() {
    let b = behaviour();
    let mut brain = GuardBrain::new(route(), Vec3::ZERO, 5);
    let last_seen = Vec3::new(6.0, 0.0, 6.0);
    let s = snapshot(AwarenessState::Alerted, Some(last_seen));
    assert_eq!(
        brain.think(&b, &input(s, Vec3::ZERO)).mode,
        GuardMode::Chase
    );

    let lost = snapshot(AwarenessState::Searching, Some(last_seen));
    let first = brain.think(&b, &input(lost, Vec3::ZERO));
    assert_eq!(first.mode, GuardMode::Search);
    assert_eq!(
        first.move_target,
        Some(last_seen),
        "поиск начинается с места потери"
    );
}

// --- Равносильность прежнему автомату ---

/// Случайный, но связный поток входов: состояние держится по несколько тактов, ревизии растут,
/// позиция иногда прыгает в цель прошлого намерения (дошёл), иногда — в сторону. `fixed_dt` —
/// один шаг на всю ленту, как физика игры; иначе шаг случайный.
struct Tape {
    rng: Pcg32,
    awareness: AwarenessSnapshot,
    position: Vec3,
    fixed_dt: Option<f32>,
}

impl Tape {
    fn new(seed: u64, fixed_dt: Option<f32>) -> Self {
        Self {
            rng: Pcg32::new(seed, 0xB2A1),
            awareness: snapshot(AwarenessState::Unaware, None),
            position: Vec3::ZERO,
            fixed_dt,
        }
    }

    fn chance(&mut self, p: f32) -> bool {
        self.rng.next_f32() < p
    }

    fn point(&mut self) -> Vec3 {
        Vec3::new(
            self.rng.range(-15.0, 15.0),
            0.0,
            self.rng.range(-15.0, 15.0),
        )
    }

    fn dt(&mut self) -> f32 {
        if let Some(dt) = self.fixed_dt {
            return dt;
        }
        match self.rng.next_u32() % 5 {
            0 => 1.0 / 60.0,
            1 => 1.0 / 30.0,
            2 => self.rng.range(0.0, 0.25),
            // Шаг длиннее целой фазы: фаза должна кончиться за один такт так же, как раньше.
            3 if self.chance(0.1) => self.rng.range(0.25, 3.0),
            _ => 0.1,
        }
    }

    fn next(&mut self, last: Option<&GuardIntent>) -> BrainInput {
        const STATES: [AwarenessState; 4] = [
            AwarenessState::Unaware,
            AwarenessState::Suspicious,
            AwarenessState::Alerted,
            AwarenessState::Searching,
        ];
        if self.chance(0.08) {
            self.awareness.state = STATES[(self.rng.next_u32() % 4) as usize];
        }
        if self.chance(0.06) {
            self.awareness.focus = if self.chance(0.15) {
                None
            } else {
                Some(self.point())
            };
            self.awareness.focus_revision += 1;
        }
        if self.chance(0.03) {
            self.awareness.alarm_revision += 1;
        }
        self.awareness.sees_intruder = self.chance(0.5);
        let target = last.and_then(|i| i.move_target);
        if let Some(t) = target.filter(|_| self.chance(0.1)) {
            self.position = t;
        } else if self.chance(0.05) {
            self.position = self.point();
        }
        BrainInput {
            awareness: self.awareness,
            position: self.position,
            reached_target: self.chance(0.07),
            dt: self.dt(),
        }
    }
}

fn routes() -> [Vec<PatrolPoint>; 3] {
    let three = vec![
        PatrolPoint {
            position: Vec3::new(-5.0, 0.0, 0.0),
            wait: 0.375,
            facing: None,
        },
        PatrolPoint {
            position: Vec3::new(5.0, 0.0, 2.0),
            wait: 0.0,
            facing: None,
        },
        PatrolPoint {
            position: Vec3::new(0.0, 0.0, 9.0),
            wait: 30.0,
            facing: None,
        },
    ];
    [Vec::new(), three[..1].to_vec(), three]
}

/// Поставляемый профиль и два граничных: без пауз, задержек и точек поиска; и с поворотом
/// позже конца реакции, нулевой дистанцией прибытия и без задержки крика.
fn profiles() -> [BehaviourProfile; 3] {
    let shipped = behaviour();
    let instant = BehaviourProfile {
        reaction_delay: 0.0,
        hear_turn_delay: 0.0,
        investigate_look_time: 0.0,
        search_point_count: 0,
        search_point_wait: 0.0,
        ..shipped.clone()
    };
    let odd = BehaviourProfile {
        hear_turn_delay: shipped.reaction_delay + 1.0,
        arrive_distance: 0.0,
        shout_cooldown: 0.0,
        search_point_count: 1,
        ..shipped.clone()
    };
    [shipped, instant, odd]
}

/// Прогон одной ленты на обоих мозгах. Возвращает режимы, которые встретились (биты по коду).
fn compare_on_tape(b: &BehaviourProfile, seed: u64, r: usize, fixed_dt: Option<f32>) -> u8 {
    let home = Vec3::new(1.0, 0.0, -1.0);
    let route = routes()[r].clone();
    let mut new = GuardBrain::new(route.clone(), home, seed);
    let mut old = LegacyBrain::new(route, home, seed);
    let mut tape = Tape::new(seed * 3 + r as u64, fixed_dt);
    let mut last = None;
    let mut seen = 0_u8;
    for step in 0..1500 {
        let inp = tape.next(last.as_ref());
        let got = new.think(b, &inp);
        let want = old.think(b, &inp);
        let at = format!("зерно {seed}, маршрут {r}, шаг {fixed_dt:?}, такт {step}");
        assert_eq!(got, want, "{at}");
        assert_eq!(new.mode(), old.mode(), "{at}");
        seen |= 1 << got.mode.code();
        last = Some(got);
    }
    seen
}

#[test]
fn goal_brain_matches_legacy_automaton() {
    for (p, b) in profiles().iter().enumerate() {
        let mut seen = 0_u8;
        for seed in 0..32_u64 {
            for r in 0..routes().len() {
                for fixed_dt in [None, Some(1.0 / 60.0)] {
                    seen |= compare_on_tape(b, seed, r, fixed_dt);
                }
            }
        }
        assert_eq!(seen, 0b1_1111, "профиль {p}: ленты прошли все пять режимов");
    }
}

/// Профиль, где все длительности кратны шагу [`EXACT_DT`]: в `f32` таймеры фаз приходят ровно
/// к границе (`left == dt`, `wait == search_point_wait`, `left == 0`), и сдвиг сравнения
/// (`>` на `>=`) меняет кадр перехода.
fn exact_profile() -> BehaviourProfile {
    BehaviourProfile {
        reaction_delay: 0.5,
        hear_turn_delay: 0.25,
        investigate_look_time: 0.75,
        search_point_wait: 0.5,
        shout_cooldown: 1.0,
        ..behaviour()
    }
}

/// Шаг, точный в двоичной записи. Ожидания маршрутов в [`routes`] ему кратны.
const EXACT_DT: f32 = 0.125;

#[test]
fn goal_brain_matches_legacy_on_exact_boundaries() {
    let b = exact_profile();
    let mut seen = 0_u8;
    for seed in 0..64_u64 {
        for r in 0..routes().len() {
            seen |= compare_on_tape(&b, seed, r, Some(EXACT_DT));
        }
    }
    assert_eq!(seen, 0b1_1111, "ленты прошли все пять режимов");
}
