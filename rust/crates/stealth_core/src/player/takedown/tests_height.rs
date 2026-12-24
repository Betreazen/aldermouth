//! Тесты тихого убийства на другой высоте: отказ `HeightGap` и его границы, удержание жертвы
//! при перепаде высоты, окно буфера нажатия в секундах.

use super::tests::{DT, Fixture, attacker, back_turned, ground, guard, single_press, too_far};
use super::*;
use crate::test_support::BoxWorld;
use AwarenessState::*;

/// граница этажа: ровно `attempt_height_delta` — тот же этаж («не больше 2 м»), выше — нет.
/// Рядом по горизонтали такая жертва получает свою причину `HeightGap`.
#[test]
fn attempt_height_includes_its_edge() {
    let t = Fixture::new().tuning;
    let near = t.engage_distance * 0.6;
    let at = |id: i64, drop: f32| guard(id, Vec3::new(0.0, -drop, -near), Vec3::NEG_Z, Unaware);
    assert_eq!(
        single_press(&attacker(), at(1, t.attempt_height_delta)),
        height_gap(1)
    );
    assert_eq!(
        single_press(&attacker(), at(2, t.attempt_height_delta + 0.01)),
        None
    );
}

fn height_gap(victim: i64) -> Option<TakedownRefusal> {
    Some(TakedownRefusal {
        victim,
        reason: TakedownBlock::HeightGap,
    })
}

/// Охранник спиной к игроку в `near` м впереди, ступни на `rise` м выше ступней игрока.
fn raised(id: i64, near: f32, rise: f32) -> Victim {
    guard(id, Vec3::new(0.0, rise, -near), Vec3::NEG_Z, Unaware)
}

/// жертва ближе `engage_distance`, но перепад ступней больше `max_height_delta` и не больше
/// `attempt_height_delta` — своя причина `HeightGap`. Границы: ровно `max_height_delta` — ещё
/// досягаема, чуть больше — `HeightGap`, ровно `attempt_height_delta` — `HeightGap`, выше — уже
/// другой этаж («далеко» у одной проверки, у нажатия — не попытка).
#[test]
fn height_gap_is_its_own_reason_within_its_bounds() {
    let f = Fixture::new();
    let (t, rules, me) = (&f.tuning, f.rules(), attacker());
    let near = t.engage_distance * 0.6;
    let verdict = |rise: f32| check(&ground(), &rules, &me, &raised(1, near, rise)).map(|_| ());
    assert_eq!(
        verdict(t.max_height_delta),
        Ok(()),
        "ровно max_height_delta"
    );
    assert_eq!(
        verdict(t.max_height_delta + 0.01),
        Err(TakedownBlock::HeightGap),
        "чуть больше max_height_delta"
    );
    assert_eq!(
        verdict(t.attempt_height_delta),
        Err(TakedownBlock::HeightGap),
        "ровно attempt_height_delta"
    );
    assert_eq!(
        verdict(t.attempt_height_delta + 0.01),
        Err(TakedownBlock::TooFar),
        "выше attempt_height_delta — другой этаж"
    );
    let gap = (t.max_height_delta + t.attempt_height_delta) * 0.5;
    assert_eq!(single_press(&me, raised(3, near, gap)), height_gap(3));
    assert_eq!(
        single_press(&me, raised(4, near, -gap)),
        height_gap(4),
        "жертва ниже — тоже HeightGap, а не NoRoom: высота проверяется раньше места для позы"
    );
}

/// нарушены оба условия — по горизонтали дальше `engage_distance` и перепад больше
/// `max_height_delta` — причина `TooFar`: сначала расстояние, потом высота.
#[test]
fn too_far_and_height_gap_together_is_too_far() {
    let f = Fixture::new();
    let t = &f.tuning;
    let distance = (t.engage_distance + t.attempt_reach_factor * t.engage_distance) * 0.5;
    let gap = (t.max_height_delta + t.attempt_height_delta) * 0.5;
    assert_eq!(
        single_press(&attacker(), raised(1, distance, gap)),
        too_far(1)
    );
    assert_eq!(
        check(
            &ground(),
            &f.rules(),
            &attacker(),
            &raised(1, distance, gap)
        )
        .map(|_| ()),
        Err(TakedownBlock::TooFar)
    );
}

/// подсказка: намеченная жертва рядом на другой высоте — подсказка «заблокировано» с
/// причиной `HeightGap`; ниже ли она героя, говорит `victim_below` (удар сверху).
#[test]
fn height_gap_victim_is_hinted_with_its_side() {
    let f = Fixture::new();
    let t = &f.tuning;
    let gap = (t.max_height_delta + t.attempt_height_delta) * 0.5;
    let near = t.engage_distance * 0.6;
    let me = attacker();
    for (victim, below) in [(raised(1, near, gap), false), (raised(2, near, -gap), true)] {
        let (_, hint) = select(&ground(), &f.rules(), &me, &[victim]);
        assert_eq!(hint, TakedownHint::Blocked(0, TakedownBlock::HeightGap));
        assert_eq!(victim_below(&me, &victim), below);
    }
}

/// окно буфера нажатия задано в секундах. Самая поздняя готовность жертвы после нажатия,
/// которая ещё даёт устранение, — не раньше `input_buffer_time` и не дальше одного такта сверх
/// него, при любом шаге физики.
#[test]
fn input_buffer_window_is_in_seconds_at_any_step() {
    let window = Fixture::new().tuning.input_buffer_time;
    for dt in [1.0_f32 / 60.0, 1.0 / 120.0, 1.0 / 30.0] {
        let latest = latest_ready_after_press(dt);
        assert!(
            latest >= window - 1e-4 && latest <= window + dt + 1e-4,
            "шаг {dt}: окно {latest} с, а должно быть от {window} до {} с",
            window + dt
        );
    }
}

/// Самая поздняя задержка (с) от нажатия до готовности жертвы, при которой ещё есть устранение.
fn latest_ready_after_press(dt: f32) -> f32 {
    let f = Fixture::new();
    let facing = [guard(10, Vec3::new(0.0, 0.0, -2.0), Vec3::Z, Unaware)];
    let ready = [back_turned(10, 2.0)];
    let limit = (1.0 / dt).ceil() as usize;
    let latest = (0..limit)
        .filter(|&ready_from| {
            let mut assist = TakedownAssist::new();
            (0..limit).any(|frame| {
                let victims = if frame < ready_from { &facing } else { &ready };
                let (_, plan) =
                    assist.step(&ground(), &f.rules(), &attacker(), victims, frame == 0, dt);
                plan.is_some()
            })
        })
        .max()
        .expect("готовая сразу жертва устраняется");
    latest as f32 * dt
}

/// Сколько кадров удержание держит готовую жертву после того, как она стала `moved`, и подсказка
/// после удержания. Нажатие — в последний кадр удержания, если `press_last`.
fn hold_after(
    world: &BoxWorld,
    moved: Victim,
    press_last: bool,
) -> (usize, TakedownHint, Option<TakedownPlan>) {
    let f = Fixture::new();
    let mut assist = TakedownAssist::new();
    let (hint, _) = assist.step(
        world,
        &f.rules(),
        &attacker(),
        &[back_turned(1, 2.0)],
        false,
        DT,
    );
    assert_eq!(hint, TakedownHint::Ready(0), "сначала жертва готова");
    let mut held = 0;
    loop {
        let (hint, plan) = assist.step(world, &f.rules(), &attacker(), &[moved], false, DT);
        if hint != TakedownHint::Ready(0) {
            return (held, hint, None);
        }
        held += 1;
        assert!(held < 60, "удержание кончается");
        let next_expires = (held + 1) as f32 * DT >= f.tuning.grace_time - 1e-4;
        if press_last && next_expires {
            let (hint, plan) = assist.step(world, &f.rules(), &attacker(), &[moved], true, DT);
            return (held, hint, plan);
        }
        let _ = plan;
    }
}

/// Пол под жертвой на её высоте: выше героя — общий пол (жертва над ним в воздухе, позе хватает
/// места), ниже — площадка героя обрывается в 0,2 м перед ним, внизу пол жертвы.
fn ledge_world(rise: f32) -> BoxWorld {
    if rise >= 0.0 {
        return ground();
    }
    BoxWorld::default()
        .with_box(Vec3::new(-50.0, -1.0, -0.2), Vec3::new(50.0, 0.0, 50.0))
        .with_box(
            Vec3::new(-50.0, rise - 1.0, -50.0),
            Vec3::new(50.0, rise, -0.2),
        )
}

/// удержание (`grace_time`) прощает и перепад высоты — пока горит «можно», нажатие удаётся,
/// хотя жертва уже на 0,7–2 м выше или ниже.
#[test]
fn grace_forgives_height_gap() {
    let t = Fixture::new().tuning;
    let gap = (t.max_height_delta + t.attempt_height_delta) * 0.5;
    for rise in [gap, -gap] {
        let moved = guard(1, Vec3::new(0.0, rise, -2.0), Vec3::NEG_Z, Unaware);
        let (held, _, plan) = hold_after(&ledge_world(rise), moved, true);
        assert!(held > 0, "перепад {rise}: удержание держит жертву");
        assert!(
            plan.is_some(),
            "перепад {rise}: нажатие в удержании — устранение"
        );
    }
}

/// `HeightGap` наступает только после того, как удержание истекло; удержание — `grace_time`.
#[test]
fn height_gap_comes_after_grace_expires() {
    let t = Fixture::new().tuning;
    let gap = (t.max_height_delta + t.attempt_height_delta) * 0.5;
    let moved = guard(1, Vec3::new(0.0, gap, -2.0), Vec3::NEG_Z, Unaware);
    let (held, hint, _) = hold_after(&ground(), moved, false);
    assert!(
        (held as f32 * DT - t.grace_time).abs() <= DT + 1e-4,
        "удержание {held} кадров"
    );
    assert_eq!(hint, TakedownHint::Blocked(0, TakedownBlock::HeightGap));
}

/// `TooFar` — тоже только после удержания; потом жертва вне досягаемости, подсказки нет, а
/// нажатие при намеченной жертве — отказ `TooFar`.
#[test]
fn too_far_comes_after_grace_expires() {
    let t = Fixture::new().tuning;
    let far = (t.engage_distance + t.attempt_reach_factor * t.engage_distance) * 0.5;
    let (held, hint, _) = hold_after(&ground(), back_turned(1, far), false);
    assert!(
        (held as f32 * DT - t.grace_time).abs() <= DT + 1e-4,
        "удержание {held} кадров"
    );
    assert_eq!(hint, TakedownHint::None, "дальних подсказка не называет");
    assert_eq!(single_press(&attacker(), back_turned(1, far)), too_far(1));
}
