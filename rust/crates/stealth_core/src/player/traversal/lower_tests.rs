//! Спуск с края в вис: край за спиной, торец под кромкой, место для тела в висе.

use glam::Vec3;

use super::*;
use crate::test_support::{BoxWorld, tuning};

/// Крыша высотой `ROOF` м: дом от края x = 0 вглубь (+X), вокруг — земля.
const ROOF: f32 = 8.0;

fn house() -> BoxWorld {
    BoxWorld::default()
        .with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
        .with_box(Vec3::new(0.0, 0.0, -10.0), Vec3::new(20.0, ROOF, 10.0))
}

/// Ступни на крыше в `gap` м от края; спиной к краю — взгляд по +X, «назад» — −X.
fn on_roof(gap: f32) -> Vec3 {
    Vec3::new(gap, ROOF, 0.0)
}

#[test]
fn lowers_into_the_same_hang_as_a_grab() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let plan = plan_lower_to_hang(&house(), &rules, on_roof(0.3), Vec3::NEG_X).expect("спуск");
    assert!(
        (plan.ledge.edge - Vec3::new(0.0, ROOF, 0.0)).length() < 1e-3,
        "{plan:?}"
    );
    assert!((plan.ledge.wall_normal - Vec3::NEG_X).length() < 1e-3);
    assert!(!plan.ledge.crouch_only);
    assert_eq!(
        plan.feet,
        hang_position(&rules, &plan.ledge),
        "ступни — как в висе зацепа"
    );
    assert!((plan.feet.y - (ROOF - t.abilities.ledge.hang_drop)).abs() < 1e-3);
    let climb = hang_mantle_plan(&t.abilities.mantle, plan.ledge);
    assert!(
        (climb.ledge.top_feet.y - ROOF).abs() < 1e-3,
        "подъём из виса — обратно на крышу"
    );
}

#[test]
fn no_lower_when_the_edge_is_out_of_reach() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let near = t.abilities.ledge.lower_max_edge_distance - 0.05;
    let far = t.abilities.ledge.lower_max_edge_distance + 0.05;
    assert!(plan_lower_to_hang(&house(), &rules, on_roof(near), Vec3::NEG_X).is_some());
    assert_eq!(
        plan_lower_to_hang(&house(), &rules, on_roof(far), Vec3::NEG_X),
        None
    );
}

#[test]
fn no_lower_when_the_edge_is_ahead() {
    let t = tuning();
    let rules = player_rules(&t, false);
    assert_eq!(
        plan_lower_to_hang(&house(), &rules, on_roof(0.3), Vec3::X),
        None,
        "край впереди, а за спиной — крыша"
    );
}

/// Ящик ниже роста виса: ступни в висе ушли бы в землю — это шаг вниз, а не вис.
#[test]
fn no_lower_without_room_to_hang() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let crate_top = t.abilities.ledge.hang_drop - 0.4;
    let low = BoxWorld::default()
        .with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
        .with_box(Vec3::new(0.0, 0.0, -2.0), Vec3::new(3.0, crate_top, 2.0));
    let feet = Vec3::new(0.3, crate_top, 0.0);
    assert_eq!(plan_lower_to_hang(&low, &rules, feet, Vec3::NEG_X), None);
}

/// Надпись обучения: край для спуска рядом — за спиной или впереди (герою остаётся развернуться).
#[test]
fn lower_edge_is_found_behind_or_ahead() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let world = house();
    assert!(lower_edge_near(&world, &rules, on_roof(0.3), Vec3::X));
    assert!(lower_edge_near(&world, &rules, on_roof(0.3), Vec3::NEG_X));
    assert!(!lower_edge_near(&world, &rules, on_roof(3.0), Vec3::X));
}

#[test]
fn lower_path_starts_at_feet_and_ends_in_hang() {
    let t = tuning();
    let mantle = &t.abilities.mantle;
    let start = on_roof(0.3);
    let hang = Vec3::new(-0.42, ROOF - 1.9, 0.0);
    assert!(lower_point(start, hang, mantle, 0.0).distance(start) < 1e-4);
    assert!(lower_point(start, hang, mantle, 1.0).distance(hang) < 1e-4);
    let mid = lower_point(start, hang, mantle, 0.5);
    assert!(
        mid.y <= start.y + mantle.clearance + 1e-4,
        "над краем не выше запаса"
    );
}

/// Перила у самого края: через них за край не перешагнуть — спуска нет.
#[test]
fn no_lower_through_a_railing() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let gap = t.abilities.ledge.lower_max_edge_distance - 0.05;
    let railing = house().with_box(
        Vec3::new(0.0, ROOF, -10.0),
        Vec3::new(0.03, ROOF + 1.0, 10.0),
    );
    assert!(plan_lower_to_hang(&house(), &rules, on_roof(gap), Vec3::NEG_X).is_some());
    assert_eq!(
        plan_lower_to_hang(&railing, &rules, on_roof(gap), Vec3::NEG_X),
        None
    );
}

/// Ступенька — не край: пол за кромкой ниже на 0,3–1,5 м, ступни в висе ушли бы в пол (вис —
/// только если под кромкой свободно больше `hang_drop`).
#[test]
fn step_down_is_not_a_hang_edge() {
    let t = tuning();
    let rules = player_rules(&t, false);
    for drop in [0.3, 0.5, 1.0, 1.5] {
        let step = BoxWorld::default()
            .with_box(Vec3::new(-50.0, -10.0, -50.0), Vec3::new(0.0, -drop, 50.0))
            .with_box(Vec3::new(0.0, -10.0, -50.0), Vec3::new(50.0, 0.0, 50.0));
        assert_eq!(
            plan_lower_to_hang(&step, &rules, Vec3::new(0.3, 0.0, 0.0), Vec3::NEG_X),
            None,
            "пол ниже на {drop} м"
        );
    }
}

/// Тонкая плита над пустотой — край: высота торца не важна, под кромкой свободно.
#[test]
fn thin_slab_over_void_is_a_hang_edge() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let slab =
        BoxWorld::default().with_box(Vec3::new(0.0, -0.3, -50.0), Vec3::new(50.0, 0.0, 50.0));
    let plan = plan_lower_to_hang(&slab, &rules, Vec3::new(0.3, 0.0, 0.0), Vec3::NEG_X)
        .expect("тонкая плита над пустотой — край");
    assert!(plan.ledge.edge.length() < 1e-3, "{plan:?}");
    assert_eq!(plan.feet, hang_position(&rules, &plan.ledge));
}

/// Спуск в вис по уточнению: выступ под кромкой у тела и выступ у рук (между макушкой висящего
/// героя и кромкой) — вис дальше от стены на вынос, руки на кромке.
#[test]
fn lower_hang_steps_off_a_ledge_below_the_edge() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let reach = t.abilities.mantle.forward_reach;
    for (name, (low, high)) in [
        ("у тела", (ROOF - 0.33, ROOF - 0.25)),
        ("у рук", (ROOF - 0.09, ROOF - 0.05)),
    ] {
        let sign = house().with_box(Vec3::new(-0.2, low, -10.0), Vec3::new(0.0, high, 10.0));
        let plan = plan_lower_to_hang(&sign, &rules, on_roof(0.3), Vec3::NEG_X)
            .unwrap_or_else(|| panic!("{name}: спуск в вис"));
        let off_wall = -plan.feet.x;
        assert!(
            off_wall >= rules.body.radius - t.abilities.ledge.surface_skin + 0.2
                && off_wall <= rules.body.radius + reach,
            "{name}: тело за выносом, руки на кромке: {plan:?}"
        );
        assert!(sign.body_fits(plan.feet, rules.body), "{name}: {plan:?}");
        assert!((plan.feet.y - (ROOF - t.abilities.ledge.hang_drop)).abs() < 1e-3);
    }
}

/// Спуск сверху над закрытым подъёмом: балка над кромкой снаружи, в 0,7–0,9 м от стены, —
/// вис под ней есть, а подняться обратно нельзя. Спуска нет, подсказки спуска тоже.
#[test]
fn lower_to_hang_refused_when_rise_blocked() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let beam = house().with_box(
        Vec3::new(-0.9, ROOF + 0.4, -10.0),
        Vec3::new(-0.7, ROOF + 0.6, 10.0),
    );
    assert!(plan_lower_to_hang(&house(), &rules, on_roof(0.3), Vec3::NEG_X).is_some());
    assert_eq!(
        plan_lower_to_hang(&beam, &rules, on_roof(0.3), Vec3::NEG_X),
        None,
        "балка над кромкой на пути подъёма"
    );
    assert!(
        !lower_edge_near(&beam, &rules, on_roof(0.3), Vec3::X),
        "нет подсказки"
    );
}

/// Спуск у края карты: за кромкой — граница уровня (невидимая стена в 0,8 м от фасада, от земли
/// выше крыши). Висящему телу места нет ни у стены, ни с отступом: спуска нет, подсказки нет,
/// поиск отступа не падает. Без направления «назад» спуска тоже нет.
#[test]
fn lower_at_map_edge_is_refused() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let bounded = house().with_box(
        Vec3::new(-0.9, -1.0, -10.0),
        Vec3::new(-0.8, ROOF + 5.0, 10.0),
    );
    assert_eq!(
        plan_lower_to_hang(&bounded, &rules, on_roof(0.3), Vec3::NEG_X),
        None
    );
    assert!(!lower_edge_near(&bounded, &rules, on_roof(0.3), Vec3::X));
    assert_eq!(
        plan_lower_to_hang(&house(), &rules, on_roof(0.3), Vec3::ZERO),
        None
    );
}
