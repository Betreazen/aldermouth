//! Край тонкой плиты: балкон, карниз, мостки и навес — такой же край, как у стены до
//! земли. Снизу не цепляемся, узкая балка без места для тела — не край.

use glam::{Quat, Vec3};

use super::*;
use crate::rng::Pcg32;
use crate::test_support::{BoxWorld, tuning};

/// Толщина плиты балкона, м.
const SLAB: f32 = 0.2;
/// Глаза героя над ступнями в начале координат.
const EYE: Vec3 = Vec3::new(0.0, 1.65, 0.0);

fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
}

/// Плита толщиной [`SLAB`] с верхом `top`, торец на z = `face` (смотрит на героя, +Z), вглубь до `back`.
fn slab(world: BoxWorld, top: f32, face: f32, back: f32) -> BoxWorld {
    world.with_box(Vec3::new(-5.0, top - SLAB, back), Vec3::new(5.0, top, face))
}

fn press(feet: Vec3) -> MantleQuery {
    MantleQuery {
        feet,
        eye: feet + EYE,
        crouched: false,
        facing: Vec3::NEG_Z,
        fall_speed: 0.0,
        carrying_body: false,
        trigger: MantleTrigger::Deliberate,
    }
}

/// Прицел от [`EYE`] выше кромки `edge` на `degrees`.
fn aim_above(edge: Vec3, degrees: f32) -> Vec3 {
    let to_edge = (edge - EYE).normalize();
    let right = to_edge.cross(Vec3::Y).normalize();
    Quat::from_axis_angle(right, degrees.to_radians()) * to_edge
}

/// Прицелы над кромкой в пределах магнита: 0,5…6,5° через 0,5°.
fn magnet_offsets() -> impl Iterator<Item = f32> {
    (1..=13).map(|i| i as f32 * 0.5)
}

#[test]
fn mantles_onto_thin_balcony_slab() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let top = 1.6;
    let free = slab(ground(), top, -0.6, -3.0);
    // Балкон на стене дома: под плитой воздух до самой стены.
    let on_house = slab(ground(), top, -0.6, -3.0)
        .with_box(Vec3::new(-5.0, 0.0, -6.0), Vec3::new(5.0, 8.0, -3.0));
    for (name, world) in [("отдельная плита", &free), ("балкон у дома", &on_house)]
    {
        for feet in [Vec3::ZERO, Vec3::new(0.0, 0.0, -0.6 + 0.42)] {
            let plan = find_mantle(world, &rules, &press(feet))
                .unwrap_or_else(|| panic!("{name}, ступни {feet}: забирания нет"));
            assert_eq!(plan.kind, MantleKind::Mid, "{name}");
            assert!(
                (plan.ledge.top_feet.y - top).abs() < 1e-3,
                "{name}: {plan:?}"
            );
            assert!(plan.ledge.top_feet.z < -0.6, "{name}: встаёт на плиту");
            assert!(
                (plan.ledge.edge.z + 0.6).abs() < 1e-3,
                "{name}: кромка — торец"
            );
            assert!(!plan.ledge.crouch_only);
        }
    }
}

#[test]
fn hangs_from_thin_slab_edge() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let top = 6.5; // встать — выше `max_rise` (5,0), повиснуть — в пределах
    let bridge = slab(ground(), top, -6.0, -12.0);
    let edge = Vec3::new(0.0, top, -6.0);
    let at_face = (Vec3::new(0.0, top - SLAB * 0.5, -6.0) - EYE).normalize();
    let aims = std::iter::once((0.0, at_face))
        .chain(magnet_offsets().map(|deg| (deg, aim_above(edge, deg))));
    for (deg, aim) in aims {
        let plan = plan_blink(&bridge, &rules, Vec3::ZERO, EYE, aim)
            .unwrap_or_else(|| panic!("{deg}° над кромкой: рывка нет"));
        assert_eq!(plan.outcome, BlinkOutcome::Hang, "{deg}°: {plan:?}");
        let ledge = plan.ledge.expect("уступ виса");
        assert!((ledge.edge.y - top).abs() < 1e-3, "{deg}°: {ledge:?}");
        assert!(plan.feet.z > -6.0, "{deg}°: висит снаружи торца");
        assert!(
            bridge.body_fits(plan.feet, rules.body),
            "{deg}°: тело в висе помещается"
        );
        let climb = hang_mantle_plan(&t.abilities.mantle, ledge);
        assert!((climb.ledge.top_feet.y - top).abs() < 1e-3);
        assert!(
            climb.ledge.top_feet.z < -6.0,
            "{deg}°: подъём из виса — на мостки"
        );
    }
}

#[test]
fn lowers_to_hang_from_thin_slab() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let top = 4.0;
    // Балкон на стене дома (стена на z ≤ −3), навес 0,3 м над пустотой.
    let balcony = slab(ground(), top, 0.0, -3.0)
        .with_box(Vec3::new(-5.0, 0.0, -6.0), Vec3::new(5.0, 8.0, -3.0));
    let awning = ground().with_box(Vec3::new(-5.0, top - 0.3, -3.0), Vec3::new(5.0, top, 0.0));
    // Ступни на плите в 0,3 м от кромки, спиной к улице (+Z).
    let feet = Vec3::new(0.0, top, -0.3);
    for (name, world) in [("балкон", &balcony), ("навес", &awning)] {
        let plan = plan_lower_to_hang(world, &rules, feet, Vec3::Z)
            .unwrap_or_else(|| panic!("{name}: спуска в вис нет"));
        assert!(
            (plan.ledge.edge - Vec3::new(0.0, top, 0.0)).length() < 1e-3,
            "{name}: {plan:?}"
        );
        assert!((plan.ledge.wall_normal - Vec3::Z).length() < 1e-3);
        assert_eq!(
            plan.feet,
            hang_position(&rules, &plan.ledge),
            "{name}: вис — как у зацепа"
        );
        let climb = hang_mantle_plan(&t.abilities.mantle, plan.ledge);
        assert!(
            (climb.ledge.top_feet.y - top).abs() < 1e-3 && climb.ledge.top_feet.z < 0.0,
            "{name}: подъём из виса — обратно на плиту"
        );
    }
}

#[test]
fn blink_magnet_catches_thin_slab_edge() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let top = 3.0;
    let bridge = slab(ground(), top, -6.0, -12.0);
    let edge = Vec3::new(0.0, top, -6.0);
    for deg in magnet_offsets() {
        let plan = plan_blink(&bridge, &rules, Vec3::ZERO, EYE, aim_above(edge, deg))
            .unwrap_or_else(|| panic!("{deg}° над кромкой: рывка нет"));
        assert_eq!(plan.outcome, BlinkOutcome::Stand, "{deg}°: {plan:?}");
        assert!(
            (plan.feet.y - top).abs() < 1e-3,
            "{deg}°: на мостках: {plan:?}"
        );
        assert!(plan.feet.z < -6.0, "{deg}°: {plan:?}");
    }
}

/// Балкон 0,15 м с верхом 2,0 над улицей (плита z ∈ [−5; −2,5]); за ним тонкая стенка 4 см
/// (z ∈ [−5,04; −5]) и пол дома на той же высоте. Под плитой герой помещается стоя.
fn balcony_with_backboard() -> BoxWorld {
    ground()
        .with_box(Vec3::new(-5.0, 1.85, -5.0), Vec3::new(5.0, 2.0, -2.5))
        .with_box(Vec3::new(-5.0, 0.0, -5.04), Vec3::new(5.0, 6.0, -5.0))
        .with_box(Vec3::new(-5.0, 1.85, -12.0), Vec3::new(5.0, 2.0, -5.04))
}

#[test]
fn no_ledge_from_under_slab() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let world = balcony_with_backboard();
    // Под плитой у стенки, у торца изнутри и телом наполовину под плитой.
    for z in [-4.6, -3.5, -2.6, -2.45] {
        let feet = Vec3::new(0.0, 0.0, z);
        assert!(
            world.body_fits(lift(feet, rules.ledge), rules.body),
            "под плитой стоят"
        );
        for facing in [Vec3::NEG_Z, Vec3::Z] {
            for fall_speed in [0.0, 3.0] {
                let query = MantleQuery {
                    feet,
                    eye: feet + EYE,
                    crouched: false,
                    facing,
                    fall_speed,
                    carrying_body: false,
                    trigger: MantleTrigger::Deliberate,
                };
                assert_eq!(
                    find_mantle(&world, &rules, &query),
                    None,
                    "ступни z = {z}, взгляд {facing}, падение {fall_speed}"
                );
            }
        }
    }
}

#[test]
fn blink_under_slab_does_not_pull_through() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let world = balcony_with_backboard();
    let mut rng = Pcg32::new(40, 121);
    for z in [-4.6, -3.5, -2.8] {
        let feet = Vec3::new(0.0, 0.0, z);
        let eye = feet + EYE;
        for _ in 0..2000 {
            let aim = Vec3::new(
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
            );
            let Some(plan) = plan_blink(&world, &rules, feet, eye, aim) else {
                continue;
            };
            assert!(
                plan.feet.y < 1.8,
                "из-под плиты (z = {z}) не попасть ни на неё, ни за стенку: {aim:?} → {plan:?}"
            );
            if let Some(ledge) = plan.ledge {
                assert!(
                    ledge.edge.y < 1.8,
                    "вис на кромке над головой: {aim:?} → {plan:?}"
                );
            }
        }
    }
}

#[test]
fn narrow_beam_without_room_is_not_a_ledge() {
    let t = tuning();
    let rules = player_rules(&t, false);
    // Балка 0,15 × 0,15 м: на неё не встать (уже `inset`).
    let beam = ground().with_box(Vec3::new(-5.0, 1.3, -0.9), Vec3::new(5.0, 1.45, -0.75));
    // Плита 1,6 под потолком: над ней 0,8 м — меньше приседа.
    let low_room = slab(ground(), 1.6, -0.6, -3.0)
        .with_box(Vec3::new(-5.0, 2.4, -3.0), Vec3::new(5.0, 2.6, -0.6));
    for (name, world) in [("балка", &beam), ("плита под потолком", &low_room)]
    {
        assert_eq!(
            find_mantle(world, &rules, &press(Vec3::ZERO)),
            None,
            "{name}"
        );
    }
    // Магнит: балка на высоте рывка, прицел над ней.
    let high_beam = ground().with_box(Vec3::new(-5.0, 2.85, -6.15), Vec3::new(5.0, 3.0, -6.0));
    let edge = Vec3::new(0.0, 3.0, -6.0);
    for deg in magnet_offsets() {
        if let Some(plan) = plan_blink(&high_beam, &rules, Vec3::ZERO, EYE, aim_above(edge, deg)) {
            assert_ne!(plan.outcome, BlinkOutcome::Hang, "{deg}°: {plan:?}");
            assert!(plan.feet.y < 2.0, "{deg}°: на балке не стоят: {plan:?}");
        }
    }
}
