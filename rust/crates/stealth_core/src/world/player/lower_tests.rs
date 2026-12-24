//! Спуск с края в вис в мире игрока: присед + назад спиной к краю — вис за
//! `lower_to_hang_time`; зажатый при спуске присед вис не отпускает, отпускает новое нажатие.
//!
//! Крыша — на высоте 0 (пол упрощённого «движка» из `tests`), улица — на 8 м ниже, край — x = 0;
//! герой стоит на крыше лицом по +X, «назад» — к краю.

use glam::Vec3;

use super::tests::{Body, DT, Frame, frame, idle, world};
use super::*;
use crate::test_support::{self, BoxWorld};
use crate::world::WorldEvent;

fn roof() -> BoxWorld {
    BoxWorld::default()
        .with_box(Vec3::new(-50.0, -9.0, -50.0), Vec3::new(50.0, -8.0, 50.0))
        .with_box(Vec3::new(0.0, -8.0, -10.0), Vec3::new(20.0, 0.0, 10.0))
}

/// Взгляд — от края, по +X.
fn facing_in(mut intent: PlayerIntent) -> PlayerIntent {
    intent.locomotion.facing = Vec3::X;
    intent
}

fn crouch() -> PlayerIntent {
    let mut intent = facing_in(idle());
    intent.locomotion.crouch = true;
    intent
}

fn back(crouching: bool) -> PlayerIntent {
    let mut intent = facing_in(idle());
    intent.locomotion.crouch = crouching;
    intent.locomotion.wish_dir = Vec3::NEG_X;
    intent.moving = true;
    intent
}

fn forward_press() -> PlayerIntent {
    PlayerIntent {
        forward_pressed: true,
        ..facing_in(idle())
    }
}

fn lowering(w: &World) -> bool {
    matches!(
        w.player().mode(),
        PlayerMode::Traverse {
            path: TraversePath::Lower { .. },
            ..
        }
    )
}

fn hanging(w: &World) -> bool {
    matches!(w.player().mode(), PlayerMode::Hang { .. })
}

/// Спуск с края в `gap` м: первый кадр — присед и назад, дальше присед зажат. Кадры до виса и
/// все кадры спуска.
fn lower_from(space: &BoxWorld, gap: f32) -> (World, Body, Option<usize>, Vec<Frame>) {
    let mut w = world();
    let mut body = Body::at(Vec3::new(gap, 0.0, 0.0));
    let mut frames = vec![frame(&mut w, space, &mut body, back(true), Vec3::X)];
    let mut until_hang = None;
    for i in 1..=120 {
        if hanging(&w) {
            until_hang = Some(i);
            break;
        }
        frames.push(frame(&mut w, space, &mut body, crouch(), Vec3::X));
    }
    (w, body, until_hang, frames)
}

#[test]
fn lower_to_hang_needs_crouch_and_back() {
    let space = roof();
    let t = test_support::tuning();
    let (w, body, until_hang, frames) = lower_from(&space, 0.3);
    assert!(
        matches!(frames[0].step.motion, PlayerMotion::Still),
        "кадр входа: тело стоит"
    );
    // Кадр входа путь не двигает; часы пути — как у подъёма: плюс кадр на округление (М2).
    let ticks = until_hang.expect("вис") - 1;
    let expected = f64::from(t.abilities.ledge.lower_to_hang_time) / DT;
    assert!(
        (ticks as f64 - expected).abs() <= 1.0,
        "спуск {ticks} кадров, ждали ≈ {expected}"
    );
    assert!(hanging(&w));
    let hang = Vec3::new(
        -(t.player.body.radius + t.abilities.ledge.surface_skin),
        -t.abilities.ledge.hang_drop,
        0.0,
    );
    assert!(
        body.feet.distance(hang) < 1e-3,
        "ступни в висе: {}",
        body.feet
    );
    assert!(
        !w.player().crouching(),
        "в висе тело вытянуто, не в приседе"
    );
    let noisy = frames
        .iter()
        .flat_map(|f| &f.events)
        .any(|r| matches!(r.event, WorldEvent::Noise { .. }));
    assert!(!noisy, "спуск бесшумен");
}

#[test]
fn back_without_crouch_walks_as_before() {
    let space = roof();
    let mut w = world();
    let mut body = Body::at(Vec3::new(0.3, 0.0, 0.0));
    let f = frame(&mut w, &space, &mut body, back(false), Vec3::X);
    assert_eq!(w.player().mode(), &PlayerMode::Ground);
    assert!(matches!(f.step.motion, PlayerMotion::Walk { .. }));
}

#[test]
fn crouch_without_back_stays_on_the_roof() {
    let space = roof();
    let mut w = world();
    let mut body = Body::at(Vec3::new(0.3, 0.0, 0.0));
    for _ in 0..10 {
        frame(&mut w, &space, &mut body, crouch(), Vec3::X);
    }
    assert_eq!(w.player().mode(), &PlayerMode::Ground);
    assert!(w.player().crouching());
}

#[test]
fn no_lower_without_edge_in_reach() {
    let space = roof();
    let t = test_support::tuning();
    let gap = t.abilities.ledge.lower_max_edge_distance + 1.0;
    let mut w = world();
    let mut body = Body::at(Vec3::new(gap, 0.0, 0.0));
    let f = frame(&mut w, &space, &mut body, back(true), Vec3::X);
    assert_eq!(w.player().mode(), &PlayerMode::Ground);
    assert!(matches!(f.step.motion, PlayerMotion::Walk { .. }));
}

/// Ящик ниже роста виса: ступни в висе ушли бы в землю — спуска нет.
#[test]
fn no_lower_without_room_to_hang() {
    let t = test_support::tuning();
    let low = t.abilities.ledge.hang_drop - 0.4;
    let space = BoxWorld::default()
        .with_box(
            Vec3::new(-50.0, -low - 1.0, -50.0),
            Vec3::new(50.0, -low, 50.0),
        )
        .with_box(Vec3::new(0.0, -low, -2.0), Vec3::new(3.0, 0.0, 2.0));
    let mut w = world();
    let mut body = Body::at(Vec3::new(0.3, 0.0, 0.0));
    frame(&mut w, &space, &mut body, back(true), Vec3::X);
    assert_eq!(w.player().mode(), &PlayerMode::Ground);
}

#[test]
fn held_crouch_does_not_release_hang() {
    let space = roof();
    let (mut w, mut body, until_hang, _) = lower_from(&space, 0.3);
    assert!(until_hang.is_some(), "вис");
    for _ in 0..60 {
        frame(&mut w, &space, &mut body, crouch(), Vec3::X);
    }
    assert!(hanging(&w), "присед зажат с самого спуска — вис держится");
    frame(&mut w, &space, &mut body, facing_in(idle()), Vec3::X);
    assert!(hanging(&w), "присед отпущен — вис держится");
    frame(&mut w, &space, &mut body, crouch(), Vec3::X);
    assert_eq!(
        w.player().mode(),
        &PlayerMode::Ground,
        "новое нажатие приседа — отпустил"
    );
}

/// Подъём после спуска — как из обычного виса; присед зажат всё время, и защёлка отпускания не
/// переживает вис (следующий вис, например после рывка, отпускается приседом как прежде).
#[test]
fn climbs_back_after_lowering() {
    let space = roof();
    let (mut w, mut body, until_hang, _) = lower_from(&space, 0.3);
    assert!(until_hang.is_some(), "вис");
    let mut climb = forward_press();
    climb.locomotion.crouch = true;
    frame(&mut w, &space, &mut body, climb, Vec3::X);
    assert!(matches!(
        w.player().mode(),
        PlayerMode::Traverse {
            path: TraversePath::Mantle { .. },
            ..
        }
    ));
    for _ in 0..120 {
        if w.player().mode() == &PlayerMode::Ground {
            break;
        }
        frame(&mut w, &space, &mut body, crouch(), Vec3::X);
    }
    assert_eq!(w.player().mode(), &PlayerMode::Ground, "подтянулся");
    assert!(
        !w.player().hang_release_latched,
        "защёлка — только у виса после спуска"
    );
    assert!(
        body.feet.y.abs() < 1e-3 && body.feet.x > 0.0,
        "снова на крыше: {}",
        body.feet
    );
}

/// Спуск — только с пола: в воздухе над краем не начинается.
#[test]
fn no_lower_in_the_air() {
    let space = roof();
    let mut w = world();
    let mut body = Body::at(Vec3::new(0.3, 0.5, 0.0));
    frame(&mut w, &space, &mut body, back(true), Vec3::X);
    assert!(!lowering(&w));
}

/// Ввод «назад» с составляющей `along` вдоль взгляда (отрицательная — назад), остальное — вбок.
fn back_along(along: f32) -> PlayerIntent {
    let mut intent = back(true);
    intent.locomotion.wish_dir = Vec3::new(along, 0.0, (1.0 - along * along).sqrt());
    intent
}

/// Порог «назад» (`ledge.lower_back_threshold`): S+A спускает, лёгкий дрейф стика назад и чистый
/// шаг вбок у края — нет.
#[test]
fn lowering_needs_a_clear_back_input() {
    let space = roof();
    let starts = |along: f32| {
        let mut w = world();
        let mut body = Body::at(Vec3::new(0.3, 0.0, 0.0));
        frame(&mut w, &space, &mut body, back_along(along), Vec3::X);
        lowering(&w)
    };
    assert!(starts(-std::f32::consts::FRAC_1_SQRT_2), "S+A — спуск");
    assert!(!starts(-0.2), "лёгкое «назад» — нет");
    assert!(!starts(0.0), "шаг вбок — нет");
}

/// Снимок мира без спуска не меняется: защёлка в JSON только когда взведена.
#[test]
fn idle_latch_is_not_serialized() {
    let w = world();
    let json = serde_json::to_string(&w).expect("сериализация мира");
    assert!(!json.contains("hang_release_latched"), "{json}");
}
