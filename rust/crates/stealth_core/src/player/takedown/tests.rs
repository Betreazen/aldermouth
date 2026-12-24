//! Тесты тихого убийства: выбор жертвы, одна проверка, буфер, грейс, отказы.

use super::*;
use crate::test_support::{BoxWorld, tuning};
use AwarenessState::*;

pub(super) const DT: f32 = 1.0 / 60.0;
const CHEST: Vec3 = Vec3::new(0.0, 0.9, 0.0);

pub(super) struct Fixture {
    pub(super) tuning: TakedownTuning,
    body: BodyShape,
    skin: f32,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let t = tuning();
        Self {
            tuning: t.abilities.takedown.clone(),
            body: BodyShape {
                radius: t.player.body.radius,
                height: t.player.body.stand_height,
            },
            skin: t.abilities.ledge.surface_skin,
        }
    }

    pub(super) fn rules(&self) -> TakedownRules<'_> {
        TakedownRules {
            tuning: &self.tuning,
            body: self.body,
            skin: self.skin,
        }
    }
}

pub(super) fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
}

/// Игрок в начале координат смотрит в −Z.
pub(super) fn attacker() -> Attacker {
    Attacker {
        feet: Vec3::ZERO,
        chest: CHEST,
        look: Vec3::NEG_Z,
        sliding: false,
    }
}

/// Охранник в точке `feet` смотрит в `forward`.
pub(super) fn guard(id: i64, feet: Vec3, forward: Vec3, state: AwarenessState) -> Victim {
    Victim {
        id,
        feet,
        chest: feet + CHEST,
        forward,
        state,
    }
}

/// Охранник впереди на `distance` м спиной к игроку.
pub(super) fn back_turned(id: i64, distance: f32) -> Victim {
    guard(id, Vec3::new(0.0, 0.0, -distance), Vec3::NEG_Z, Unaware)
}

/// Одна проверка: то же правило, что у выбора жертвы, — досягаемость, луч «грудь —
/// грудь», тревога, сектор «со спины» и место для позы; взгляд игрока — на жертву.
#[test]
fn check_is_the_selection_rule() {
    let f = Fixture::new();
    let rules = f.rules();
    let me = attacker();
    let ok = check(&ground(), &rules, &me, &back_turned(1, 2.3)).expect("со спины в досягаемости");
    assert!(
        (flat(ok.pose_feet - Vec3::new(0.0, 0.0, -2.3)).length() - f.tuning.pose_distance).abs()
            < 1e-3
    );
    assert_eq!(
        check(&ground(), &rules, &me, &back_turned(1, 2.5)),
        Err(TakedownBlock::TooFar)
    );
    let facing = guard(1, Vec3::new(0.0, 0.0, -1.2), Vec3::Z, Unaware);
    assert_eq!(
        check(&ground(), &rules, &me, &facing),
        Err(TakedownBlock::NotBehind)
    );
    let alerted = guard(1, Vec3::new(0.0, 0.0, -1.2), Vec3::NEG_Z, Alerted);
    assert_eq!(
        check(&ground(), &rules, &me, &alerted),
        Err(TakedownBlock::VictimAlerted)
    );
    let fence = ground().with_box(Vec3::new(-3.0, 0.0, -1.1), Vec3::new(3.0, 2.0, -1.0));
    assert_eq!(
        check(&fence, &rules, &me, &back_turned(1, 2.0)),
        Err(TakedownBlock::Obstructed),
        "через забор нельзя"
    );
    // Стена сразу за спиной жертвы со стороны игрока не оставляет места для позы.
    let cramped = ground().with_box(Vec3::new(-3.0, 0.0, -1.3), Vec3::new(3.0, 0.2, -0.4));
    assert_eq!(
        check(&cramped, &rules, &me, &back_turned(1, 2.0)),
        Err(TakedownBlock::NoRoom)
    );
    // Взгляд игрока для проверки не важен: она смотрит на жертву.
    let looking_away = Attacker {
        look: Vec3::Z,
        ..attacker()
    };
    assert!(check(&ground(), &rules, &looking_away, &back_turned(1, 2.0)).is_ok());
}

/// Нажатие, буфер которого истёк, — отказ с причиной текущей подсказки и жертвой.
fn lapsed_refusals(world: &BoxWorld, victims: &[Victim]) -> Vec<TakedownRefusal> {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let frames = (f.tuning.input_buffer_time / DT).ceil() as usize + 2;
    let mut refusals = Vec::new();
    for frame in 0..frames {
        let (_, plan) = assist.step(world, &f.rules(), &attacker(), victims, frame == 0, DT);
        assert!(plan.is_none(), "устранения быть не должно");
        refusals.extend(assist.take_refusal());
    }
    refusals
}

/// Нажатие через забор — «перекрыто» с жертвой, а не «далеко» без жертвы (метрики).
#[test]
fn press_through_fence_is_refused_as_obstructed() {
    let fence = ground().with_box(Vec3::new(-3.0, 0.0, -1.1), Vec3::new(3.0, 2.0, -1.0));
    assert_eq!(
        lapsed_refusals(&fence, &[back_turned(4, 2.0)]),
        [TakedownRefusal {
            victim: 4,
            reason: TakedownBlock::Obstructed,
        }]
    );
}

/// Нажатие, когда для позы нет места, — «тесно» с жертвой.
#[test]
fn press_without_room_for_pose_is_refused_as_no_room() {
    let cramped = ground().with_box(Vec3::new(-3.0, 0.0, -1.3), Vec3::new(3.0, 0.2, -0.4));
    assert_eq!(
        lapsed_refusals(&cramped, &[back_turned(5, 2.0)]),
        [TakedownRefusal {
            victim: 5,
            reason: TakedownBlock::NoRoom,
        }]
    );
}

/// Нажатие, которое за время буфера так и не стало устранением, — отказ с причиной один раз.
#[test]
fn lapsed_press_reports_refusal_once() {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let facing = [guard(7, Vec3::new(0.0, 0.0, -2.0), Vec3::Z, Unaware)];
    let frames = (f.tuning.input_buffer_time / DT).ceil() as usize + 2;
    let mut refusals = Vec::new();
    for frame in 0..frames {
        let (hint, plan) = assist.step(&ground(), &f.rules(), &attacker(), &facing, frame == 0, DT);
        assert_eq!(hint, TakedownHint::Blocked(0, TakedownBlock::NotBehind));
        assert!(plan.is_none());
        refusals.extend(assist.take_refusal());
    }
    assert_eq!(
        refusals,
        [TakedownRefusal {
            victim: 7,
            reason: TakedownBlock::NotBehind,
        }]
    );
}

/// Отказы за `frames` кадров при нажатиях на кадрах `presses`.
fn refusals_for(victims: &[Victim], presses: &[usize], frames: usize) -> Vec<TakedownRefusal> {
    refusals_by(&attacker(), victims, presses, frames)
}

/// Отказы нажатий игрока `me` за `frames` кадров при нажатиях на кадрах `presses`.
fn refusals_by(
    me: &Attacker,
    victims: &[Victim],
    presses: &[usize],
    frames: usize,
) -> Vec<TakedownRefusal> {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let mut refusals = Vec::new();
    for frame in 0..frames {
        let pressed = presses.contains(&frame);
        let (_, plan) = assist.step(&ground(), &f.rules(), me, victims, pressed, DT);
        assert!(plan.is_none(), "устранения быть не должно");
        refusals.extend(assist.take_refusal());
    }
    refusals
}

fn buffer_frames() -> usize {
    (Fixture::new().tuning.input_buffer_time / DT).ceil() as usize
}

/// нажатие без намеченной жертвы — не попытка: отказа нет.
#[test]
fn press_without_intended_victim_is_not_an_attempt() {
    let frames = buffer_frames() + 4;
    assert!(refusals_for(&[], &[0], frames).is_empty(), "никого нет");
    let t = Fixture::new().tuning;
    let beyond = t.attempt_reach_factor * t.engage_distance + 0.3;
    assert!(
        refusals_for(&[back_turned(1, beyond)], &[0], frames).is_empty(),
        "дальше двух дальностей выбора — не намечена"
    );
    let aside = guard(2, Vec3::new(2.0, 0.0, 0.0), Vec3::NEG_Z, Unaware);
    assert!(
        refusals_for(&[aside], &[0], frames).is_empty(),
        "вне конуса прицела — не намечена"
    );
    let below = guard(
        3,
        Vec3::new(0.0, -t.attempt_height_delta - 0.5, -3.0),
        Vec3::NEG_Z,
        Unaware,
    );
    assert!(
        refusals_for(&[below], &[0], frames).is_empty(),
        "другой этаж — не намечена"
    );
}

/// намеченная жертва дальше дальности выбора, но ближе двух — «далеко» с жертвой.
#[test]
fn intended_victim_beyond_reach_is_too_far() {
    let t = Fixture::new().tuning;
    let distance = (t.engage_distance + t.attempt_reach_factor * t.engage_distance) * 0.5;
    assert_eq!(
        refusals_for(&[back_turned(6, distance)], &[0], buffer_frames() + 4),
        [TakedownRefusal {
            victim: 6,
            reason: TakedownBlock::TooFar,
        }]
    );
}

/// одна попытка на окно буфера — повторные нажатия внутри буфера отказа не множат, отказ
/// один, когда буфер истёк, с причиной на этот момент.
#[test]
fn repeated_presses_within_buffer_are_one_attempt() {
    let buffer = buffer_frames();
    let facing = [guard(8, Vec3::new(0.0, 0.0, -2.0), Vec3::Z, Unaware)];
    let presses = [0, buffer / 3, 2 * buffer / 3];
    assert_eq!(
        refusals_for(&facing, &presses, 3 * buffer),
        [TakedownRefusal {
            victim: 8,
            reason: TakedownBlock::NotBehind,
        }]
    );
}

/// причина — на момент истечения буфера, а не первого кадра нажатия.
#[test]
fn refusal_reason_is_taken_when_buffer_lapses() {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let facing = [guard(9, Vec3::new(0.0, 0.0, -2.0), Vec3::Z, Unaware)];
    let alerted = [guard(9, Vec3::new(0.0, 0.0, -2.0), Vec3::Z, Alerted)];
    let buffer = buffer_frames();
    let mut refusals = Vec::new();
    for frame in 0..buffer + 3 {
        let victims = if frame < buffer / 2 {
            &facing
        } else {
            &alerted
        };
        assist.step(&ground(), &f.rules(), &attacker(), victims, frame == 0, DT);
        refusals.extend(assist.take_refusal());
    }
    assert_eq!(
        refusals,
        [TakedownRefusal {
            victim: 9,
            reason: TakedownBlock::VictimAlerted,
        }]
    );
}

#[test]
fn press_that_becomes_plan_reports_no_refusal() {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let far = [back_turned(1, 2.6)];
    let near = [back_turned(1, 2.3)];
    assist.step(&ground(), &f.rules(), &attacker(), &far, true, DT);
    assert_eq!(assist.take_refusal(), None);
    let (_, plan) = assist.step(&ground(), &f.rules(), &attacker(), &near, false, DT);
    assert!(plan.is_some());
    for _ in 0..30 {
        assist.step(&ground(), &f.rules(), &attacker(), &near, false, DT);
        assert_eq!(assist.take_refusal(), None);
    }
}

#[test]
fn ready_within_engage_distance_only() {
    let f = Fixture::new();
    let (best, hint) = select(&ground(), &f.rules(), &attacker(), &[back_turned(1, 2.3)]);
    assert_eq!(hint, TakedownHint::Ready(0));
    assert!(best.is_some());
    let (_, hint) = select(&ground(), &f.rules(), &attacker(), &[back_turned(1, 2.5)]);
    assert_eq!(hint, TakedownHint::None);
}

#[test]
fn prefers_guard_in_view_over_nearest() {
    let f = Fixture::new();
    let near_aside = guard(1, Vec3::new(1.5, 0.0, 0.0), Vec3::X, Unaware);
    let far_ahead = back_turned(2, 2.2);
    let (_, hint) = select(&ground(), &f.rules(), &attacker(), &[near_aside, far_ahead]);
    assert_eq!(hint, TakedownHint::Ready(1));
}

/// Жертва в 2 м прямо перед игроком; игрок в `angle_deg` от направления «прямо за спиной».
fn behind_at(angle_deg: f32) -> Victim {
    let a = angle_deg.to_radians();
    let behind = Vec3::new(a.sin(), 0.0, a.cos());
    guard(1, Vec3::new(0.0, 0.0, -2.0), -behind, Unaware)
}

#[test]
fn behind_sector_is_generous_but_bounded() {
    let f = Fixture::new();
    let edge = f.tuning.behind_half_angle_deg;
    let (_, inside) = select(&ground(), &f.rules(), &attacker(), &[behind_at(edge - 5.0)]);
    assert_eq!(inside, TakedownHint::Ready(0));
    let (_, outside) = select(&ground(), &f.rules(), &attacker(), &[behind_at(edge + 5.0)]);
    assert_eq!(outside, TakedownHint::Blocked(0, TakedownBlock::NotBehind));
}

#[test]
fn alerted_victim_shows_reason() {
    let f = Fixture::new();
    let alerted = guard(1, Vec3::new(0.0, 0.0, -2.0), Vec3::NEG_Z, Alerted);
    let (_, hint) = select(&ground(), &f.rules(), &attacker(), &[alerted]);
    assert_eq!(hint, TakedownHint::Blocked(0, TakedownBlock::VictimAlerted));
}

#[test]
fn wall_between_blocks_selection() {
    let f = Fixture::new();
    let fence = ground().with_box(Vec3::new(-3.0, 0.0, -1.1), Vec3::new(3.0, 2.0, -1.0));
    let (best, hint) = select(&fence, &f.rules(), &attacker(), &[back_turned(1, 2.0)]);
    assert_eq!(best, None);
    assert_eq!(
        hint,
        TakedownHint::Blocked(0, TakedownBlock::Obstructed),
        "забор — причина, а не «никого»"
    );
}

#[test]
fn pose_is_on_approach_line_and_fits() {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let victim = guard(1, Vec3::new(1.0, 0.0, -2.0), Vec3::NEG_Z, Unaware);
    let (_, plan) = assist.step(&ground(), &f.rules(), &attacker(), &[victim], true, DT);
    let plan = plan.expect("план по нажатию");
    let offset = flat(plan.pose_feet - victim.feet).length();
    assert!((offset - f.tuning.pose_distance).abs() < 1e-3);
    assert!(ground().body_fits(plan.pose_feet + Vec3::Y * f.skin, f.body));
    assert!(
        plan.face
            .dot(flat(victim.feet - plan.pose_feet).normalize())
            > 0.999
    );
}

#[test]
fn no_plan_when_pose_does_not_fit() {
    let f = Fixture::new();
    // Низкий ящик на линии подхода: обзору не мешает, но встать в позу нельзя.
    let crate_world = ground().with_box(Vec3::new(-1.0, 0.0, -1.3), Vec3::new(1.0, 0.6, -0.95));
    let mut assist = TakedownAssist::new();
    let (hint, plan) = assist.step(
        &crate_world,
        &f.rules(),
        &attacker(),
        &[back_turned(1, 2.0)],
        true,
        DT,
    );
    assert_eq!(
        (hint, plan),
        (TakedownHint::Blocked(0, TakedownBlock::NoRoom), None),
        "плана нет, подсказка называет причину"
    );
}

/// Охранник подходит на расстояние 2,3 м через `lead` секунд после нажатия.
fn buffered_press(lead: f32) -> Option<TakedownPlan> {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let far = [back_turned(1, 2.6)];
    let frames = (lead / DT).round() as usize;
    assist.step(&ground(), &f.rules(), &attacker(), &far, true, DT);
    for _ in 1..frames {
        assist.step(&ground(), &f.rules(), &attacker(), &far, false, DT);
    }
    let near = [back_turned(1, 2.3)];
    assist
        .step(&ground(), &f.rules(), &attacker(), &near, false, DT)
        .1
}

#[test]
fn input_buffer_remembers_early_press() {
    assert!(buffered_press(0.15).is_some(), "нажатие за 0,15 с");
    assert!(buffered_press(0.25).is_none(), "нажатие за 0,25 с");
}

#[test]
fn grace_keeps_candidate_briefly_while_victim_turns() {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let world = ground();
    let behind = [back_turned(1, 2.0)];
    let facing = [guard(1, Vec3::new(0.0, 0.0, -2.0), Vec3::Z, Unaware)];
    assist.step(&world, &f.rules(), &attacker(), &behind, false, DT);
    let mut held = 0;
    while assist
        .step(&world, &f.rules(), &attacker(), &facing, false, DT)
        .0
        == TakedownHint::Ready(0)
    {
        held += 1;
        assert!(held < 60, "кандидат держится слишком долго");
    }
    let held_time = held as f32 * DT;
    assert!(
        (held_time - f.tuning.grace_time).abs() <= DT + 1e-4,
        "грейс {held_time} с"
    );
}

/// Готовый кандидат, а в следующем кадре — `world` и `victim` с нажатием: подсказка и план кадра.
fn press_after_ready(world: &BoxWorld, victim: Victim) -> (TakedownHint, Option<TakedownPlan>) {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let (ready, _) = assist.step(
        &ground(),
        &f.rules(),
        &attacker(),
        &[back_turned(1, 2.0)],
        false,
        DT,
    );
    assert_eq!(ready, TakedownHint::Ready(0), "кандидат готов до разрыва");
    assist.step(world, &f.rules(), &attacker(), &[victim], true, DT)
}

/// удержание прощает только взаимное положение. Тревога, стена и нехватка места для позы
/// гасят «можно» в тот же кадр, и нажатие в этот кадр не даёт устранения.
#[test]
fn grace_does_not_forgive_alert_wall_or_room() {
    // Стекло между позой и жертвой: луч «грудь — грудь» перекрыт, а место для позы есть.
    let pane = ground().with_box(Vec3::new(-3.0, 0.5, -1.75), Vec3::new(3.0, 2.5, -1.7));
    let crate_world = ground().with_box(Vec3::new(-1.0, 0.0, -1.3), Vec3::new(1.0, 0.6, -0.95));
    let alerted = guard(1, Vec3::new(0.0, 0.0, -2.0), Vec3::NEG_Z, Alerted);
    let cases = [
        (ground(), alerted, TakedownBlock::VictimAlerted),
        (pane, back_turned(1, 2.0), TakedownBlock::Obstructed),
        (crate_world, back_turned(1, 2.0), TakedownBlock::NoRoom),
    ];
    for (world, victim, reason) in cases {
        assert_eq!(
            press_after_ready(&world, victim),
            (TakedownHint::Blocked(0, reason), None),
            "{reason:?}: удержание не прощает"
        );
    }
}

/// Первый кандидат на 1,5 м; затем появляется второй, чья оценка лучше на `advantage`.
fn switches_for(advantage: f32) -> bool {
    let f = Fixture::new();
    let t = &f.tuning;
    let world = ground();
    let mut assist = TakedownAssist::new();
    let first = back_turned(1, 2.0);
    assist.step(&world, &f.rules(), &attacker(), &[first], false, DT);
    // Оценка по дистанции: distance_score_weight · d / engage_distance.
    let closer = 2.0 - advantage * t.engage_distance / t.distance_score_weight;
    let second = guard(2, Vec3::new(0.0, 0.0, -closer), Vec3::NEG_Z, Unaware);
    let (hint, _) = assist.step(&world, &f.rules(), &attacker(), &[first, second], false, DT);
    hint == TakedownHint::Ready(1)
}

#[test]
fn hysteresis_needs_a_clear_advantage() {
    assert!(!switches_for(0.1), "разница 0,1 — без переключения");
    assert!(switches_for(0.3), "разница 0,3 — переключение");
}

#[test]
fn approach_eases_into_the_pose() {
    let f = Fixture::new();
    let (from, pose) = (Vec3::ZERO, Vec3::new(0.0, 0.0, -1.5));
    assert_eq!(approach_point(from, pose, &f.tuning, 0.0), from);
    assert!(approach_point(from, pose, &f.tuning, 1.0).distance(pose) < 1e-5);
    let half = approach_point(from, pose, &f.tuning, 0.5).distance(from);
    assert!(
        half > 0.75,
        "к середине времени пройдено больше половины пути"
    );
}

#[test]
fn slide_extends_engage_distance() {
    let f = Fixture::new();
    let t = &f.tuning;
    let distance = (t.engage_distance + t.slide_engage_distance) * 0.5;
    let victims = [back_turned(1, distance)];
    let (_, standing) = select(&ground(), &f.rules(), &attacker(), &victims);
    assert_eq!(
        standing,
        TakedownHint::None,
        "шагом на {distance} м — далеко"
    );
    let sliding = Attacker {
        sliding: true,
        ..attacker()
    };
    let (_, hint) = select(&ground(), &f.rules(), &sliding, &victims);
    assert_eq!(
        hint,
        TakedownHint::Ready(0),
        "в подкате на {distance} м — можно"
    );
    let too_far = [back_turned(1, t.slide_engage_distance + 0.1)];
    let (_, hint) = select(&ground(), &f.rules(), &sliding, &too_far);
    assert_eq!(hint, TakedownHint::None);
    // Подкат не отменяет правило «со спины»: лицом к лицу убийства нет.
    let facing = [guard(1, Vec3::new(0.0, 0.0, -distance), Vec3::Z, Unaware)];
    let (_, hint) = select(&ground(), &f.rules(), &sliding, &facing);
    assert_eq!(hint, TakedownHint::Blocked(0, TakedownBlock::NotBehind));
}

/// Кадр, в котором истекает буфер одного нажатия на кадре 0: при неготовой жертве в нём приходит
/// отказ.
fn lapse_frame(f: &Fixture, victims: &[Victim]) -> usize {
    let mut probe = TakedownAssist::new();
    (0..120)
        .find(|&frame| {
            probe.step(&ground(), &f.rules(), &attacker(), victims, frame == 0, DT);
            probe.take_refusal().is_some()
        })
        .expect("буфер нажатия истекает")
}

/// Инвариант: нажатие с намеченной жертвой даёт либо устранение, либо ровно один отказ —
/// когда бы за время буфера (и сразу после) жертва ни стала готовой. В том числе ровно в кадр
/// истечения буфера: тогда план считается так же, как в последний кадр буфера.
#[test]
fn press_with_intended_victim_gives_takedown_or_one_refusal() {
    let f = Fixture::new();
    let facing = [guard(10, Vec3::new(0.0, 0.0, -2.0), Vec3::Z, Unaware)];
    let ready = [back_turned(10, 2.0)];
    let lapse = lapse_frame(&f, &facing);
    for ready_from in 0..lapse + 3 {
        let mut assist = TakedownAssist::new();
        let (mut plans, mut refusals) = (0, 0);
        for frame in 0..lapse + 4 {
            let victims = if frame < ready_from { &facing } else { &ready };
            let (_, plan) =
                assist.step(&ground(), &f.rules(), &attacker(), victims, frame == 0, DT);
            plans += usize::from(plan.is_some());
            refusals += usize::from(assist.take_refusal().is_some());
            if plans > 0 {
                break;
            }
        }
        assert_eq!(
            plans + refusals,
            1,
            "жертва готова с кадра {ready_from} (буфер истекает на {lapse}): {plans} устранений, \
             {refusals} отказов"
        );
        if ready_from <= lapse {
            assert_eq!(
                plans, 1,
                "готова в окне буфера (кадр {ready_from}) — устранение"
            );
        }
    }
}

/// Одно нажатие на кадре 0 против одной жертвы: отказ или ничего.
pub(super) fn single_press(me: &Attacker, victim: Victim) -> Option<TakedownRefusal> {
    let refusals = refusals_by(me, &[victim], &[0], buffer_frames() + 4);
    assert!(
        refusals.len() <= 1,
        "одна попытка — не больше одного отказа"
    );
    refusals.first().copied()
}

pub(super) fn too_far(victim: i64) -> Option<TakedownRefusal> {
    Some(TakedownRefusal {
        victim,
        reason: TakedownBlock::TooFar,
    })
}

/// Жертва спиной к игроку в `distance` м под углом `angle_deg` от его взгляда (−Z).
fn back_turned_at(id: i64, distance: f32, angle_deg: f32) -> Victim {
    let a = angle_deg.to_radians();
    let feet = Vec3::new(a.sin(), 0.0, -a.cos()) * distance;
    guard(id, feet, Vec3::new(a.sin(), 0.0, -a.cos()), Unaware)
}

/// граница конуса: ровно `aim_half_angle_deg` — в конусе («±40°»), чуть больше — нет.
#[test]
fn attempt_cone_includes_its_edge() {
    let t = Fixture::new().tuning;
    let distance = t.engage_distance * 1.5;
    assert_eq!(
        single_press(
            &attacker(),
            back_turned_at(1, distance, t.aim_half_angle_deg)
        ),
        too_far(1)
    );
    assert_eq!(
        single_press(
            &attacker(),
            back_turned_at(2, distance, t.aim_half_angle_deg + 0.5)
        ),
        None
    );
}

/// граница дальности: «ближе двух дальностей» — строго; ровно две — уже не намечена.
#[test]
fn attempt_range_is_strictly_below_its_limit() {
    let t = Fixture::new().tuning;
    let limit = t.attempt_reach_factor * t.engage_distance;
    assert_eq!(
        single_press(&attacker(), back_turned(1, limit - 0.01)),
        too_far(1)
    );
    assert_eq!(single_press(&attacker(), back_turned(2, limit)), None);
}

/// подкат: две дальности считаются от дальности выбора в подкате.
#[test]
fn attempt_range_follows_slide_engage_distance() {
    let t = Fixture::new().tuning;
    let distance = t.attempt_reach_factor * (t.engage_distance + t.slide_engage_distance) * 0.5;
    let sliding = Attacker {
        sliding: true,
        ..attacker()
    };
    assert_eq!(single_press(&sliding, back_turned(1, distance)), too_far(1));
    assert_eq!(single_press(&attacker(), back_turned(1, distance)), None);
}

/// из нескольких намеченных отказ называет ту же жертву, что подсказка правила выбора.
#[test]
fn refusal_names_the_victim_the_selection_rule_hints() {
    let f = Fixture::new();
    let victims = [
        guard(1, Vec3::new(1.2, 0.0, -2.0), Vec3::Z, Unaware),
        guard(3, Vec3::new(-0.8, 0.0, -2.2), Vec3::Z, Unaware),
        // Прямо по взгляду, но дальше досягаемости: по оценке лучше, а правило выбора его не видит.
        back_turned(4, 3.0),
    ];
    let (_, hint) = select(&ground(), &f.rules(), &attacker(), &victims);
    let TakedownHint::Blocked(i, reason) = hint else {
        panic!("подсказка «заблокировано»: {hint:?}");
    };
    assert_eq!(
        refusals_for(&victims, &[0], buffer_frames() + 4),
        [TakedownRefusal {
            victim: victims[i].id,
            reason,
        }]
    );
}

/// намеченная, но не готовая жертва даёт отказ со своей причиной: тревога, препятствие.
#[test]
fn intended_but_not_ready_victim_is_refused_with_its_reason() {
    let alerted = guard(1, Vec3::new(0.0, 0.0, -2.0), Vec3::NEG_Z, Alerted);
    assert_eq!(
        single_press(&attacker(), alerted),
        Some(TakedownRefusal {
            victim: 1,
            reason: TakedownBlock::VictimAlerted,
        })
    );
    let fence = ground().with_box(Vec3::new(-3.0, 0.0, -1.1), Vec3::new(3.0, 2.0, -1.0));
    assert_eq!(
        lapsed_refusals(&fence, &[back_turned(2, 2.0)]),
        [TakedownRefusal {
            victim: 2,
            reason: TakedownBlock::Obstructed,
        }]
    );
}
