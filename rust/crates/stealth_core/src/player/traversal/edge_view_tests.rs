//! «Хватаемся только за кромку, которую видно» и поиск торца сверху на краевых случаях:
//! карниз над головой, взгляд вниз, вывеска под кромкой, плита чуть глубже `inset`, балкон над
//! балконом, предмет ближе плиты, скат крыши и лестница под магнитом.

use glam::{Quat, Vec3};

use super::*;
use crate::rng::Pcg32;
use crate::test_support::{BoxWorld, tuning};

/// Глаза стоя над ступнями (`player.body.stand_eye_height` округлённо — для геометрии тестов).
const EYE: Vec3 = Vec3::new(0.0, 1.65, 0.0);

fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
}

/// Нарочное забирание лицом по −Z из `feet` с глазами `eye`.
fn grab(feet: Vec3, eye: Vec3) -> MantleQuery {
    MantleQuery {
        feet,
        eye,
        crouched: false,
        facing: Vec3::NEG_Z,
        fall_speed: 0.0,
        carrying_body: false,
        trigger: MantleTrigger::Deliberate,
    }
}

/// Прицел от `eye` выше кромки `edge` на `degrees`.
fn aim_above(eye: Vec3, edge: Vec3, degrees: f32) -> Vec3 {
    let to_edge = (edge - eye).normalize();
    let right = to_edge.cross(Vec3::Y).normalize();
    Quat::from_axis_angle(right, degrees.to_radians()) * to_edge
}

/// Прицелы над кромкой в пределах магнита: 0,5…6,5° через 0,5°.
fn magnet_offsets() -> impl Iterator<Item = f32> {
    (1..=13).map(|i| i as f32 * 0.5)
}

// ---: регрессии, зацеп должен проходить -----------------------------------------------------

/// Карниз над головой, выше кромки, не мешает ни забиранию, ни вису телепорта.
#[test]
fn cornice_above_head_does_not_block_the_grab() {
    let t = tuning();
    let rules = player_rules(&t, false);
    // Терраса 1,6 (торец z = −0,6), над ней и над героем — карниз 3,6–3,8 с выносом на 1 м.
    let terrace = ground()
        .with_box(Vec3::new(-5.0, 0.0, -6.0), Vec3::new(5.0, 1.6, -0.6))
        .with_box(Vec3::new(-5.0, 3.6, -6.0), Vec3::new(5.0, 3.8, 0.4));
    let plan =
        find_mantle(&terrace, &rules, &grab(Vec3::ZERO, EYE)).expect("забирание под карнизом");
    assert!((plan.ledge.top_feet.y - 1.6).abs() < 1e-3, "{plan:?}");

    // Стена 6,5 (встать — выше `max_rise`, вис), карниз 8,5–8,7 с выносом на 1 м над висом.
    let wall = ground()
        .with_box(Vec3::new(-5.0, 0.0, -12.0), Vec3::new(5.0, 6.5, -6.0))
        .with_box(Vec3::new(-5.0, 8.5, -12.0), Vec3::new(5.0, 8.7, -5.0));
    let aim = (Vec3::new(0.0, 6.0, -6.0) - EYE).normalize();
    let plan = plan_blink(&wall, &rules, Vec3::ZERO, EYE, aim).expect("рывок к стене");
    assert_eq!(plan.outcome, BlinkOutcome::Hang, "{plan:?}");
    assert!((plan.ledge.expect("уступ").edge.y - 6.5).abs() < 1e-3);
}

/// Прыжок к стене, взгляд под ноги: направление камеры не важно, важен луч от глаз до кромки.
#[test]
fn grab_while_looking_down() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let crate_world = ground().with_box(Vec3::new(-1.0, 0.0, -3.0), Vec3::new(1.0, 2.2, -0.6));
    let feet = Vec3::new(0.0, 0.5, -0.18); // в прыжке у грани
    let query = MantleQuery {
        facing: Vec3::new(0.0, -0.8, -0.6).normalize(),
        ..grab(feet, feet + EYE)
    };
    let plan = find_mantle(&crate_world, &rules, &query).expect("зацеп, глядя вниз");
    assert!((plan.ledge.top_feet.y - 2.2).abs() < 1e-3, "{plan:?}");
}

/// Вывеска на 0,2–0,3 м ниже кромки заслоняет её от глаз в прыжке (в приседе — глаза ниже), но не с
/// вершины подъёма: зацеп проходит, ложного отказа нет.
#[test]
fn sign_just_below_the_edge_does_not_refuse_grab_at_jump_apex() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let edge_y = 2.3;
    let wall = ground()
        .with_box(Vec3::new(-5.0, 0.0, -5.0), Vec3::new(5.0, edge_y, -0.6))
        .with_box(
            Vec3::new(-5.0, edge_y - 0.3, -0.6),
            Vec3::new(5.0, edge_y - 0.2, -0.3),
        );
    // Вплотную к вывеске, на вершине прыжка.
    let feet = Vec3::new(
        0.0,
        0.6,
        -0.3 + rules.body.radius + rules.ledge.surface_skin,
    );
    for (stance, eye_height) in [
        ("стоя", t.player.body.stand_eye_height),
        ("в приседе", t.player.body.crouch_eye_height),
    ] {
        let eye = feet + Vec3::Y * eye_height;
        let plan = find_mantle(&wall, &rules, &grab(feet, eye))
            .unwrap_or_else(|| panic!("{stance}: ложный отказ у видимой кромки"));
        assert!(
            (plan.ledge.top_feet.y - edge_y).abs() < 1e-3,
            "{stance}: {plan:?}"
        );
    }
    // Глаза в приседе вывеска действительно заслоняет: без точки на вершине подъёма был бы отказ.
    let low_eye = feet + Vec3::Y * t.player.body.crouch_eye_height;
    let ledge = find_mantle(&wall, &rules, &grab(feet, low_eye))
        .expect("зацеп")
        .ledge;
    assert!(!edge::edge_in_view(&wall, &rules, low_eye, &ledge));
}

// --- Поиск торца сверху: краевые случаи --------------------------------------------------------

/// Плита чуть глубже `inset` между колонками: шаг колонок не больше `inset`, плиту не пропускают.
#[test]
fn slab_just_deeper_than_inset_is_found() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let depth = t.abilities.ledge.inset + 0.05;
    // Забирание: доска с верхом 1,6, торец в 0,5 м от ступней.
    let plank = ground().with_box(
        Vec3::new(-5.0, 1.4, -0.5 - depth),
        Vec3::new(5.0, 1.6, -0.5),
    );
    let plan = find_mantle(&plank, &rules, &grab(Vec3::ZERO, EYE)).expect("забирание на доску");
    assert!((plan.ledge.top_feet.y - 1.6).abs() < 1e-3, "{plan:?}");
    // Магнит: мостки той же глубины с верхом 3,0, торец в 6 м.
    let bridge = ground().with_box(
        Vec3::new(-5.0, 2.8, -6.0 - depth),
        Vec3::new(5.0, 3.0, -6.0),
    );
    let edge = Vec3::new(0.0, 3.0, -6.0);
    for deg in magnet_offsets() {
        let plan = plan_blink(&bridge, &rules, Vec3::ZERO, EYE, aim_above(EYE, edge, deg))
            .unwrap_or_else(|| panic!("{deg}°: рывка нет"));
        assert_eq!(plan.outcome, BlinkOutcome::Stand, "{deg}°: {plan:?}");
        assert!(
            (plan.feet.y - 3.0).abs() < 1e-3,
            "{deg}°: на мостках: {plan:?}"
        );
    }
}

/// Балкон над балконом (плиты 0,15 м, верх 2,0 и 4,0, торцы на z = −0,6, у стены дома): нижний берётся с
/// улицы, верхний не берётся ни с нижнего из-под плиты, ни с улицы из-под нижнего; с верхнего не попасть
/// на нижний сквозь плиту.
#[test]
fn balcony_over_balcony() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let world = ground()
        .with_box(Vec3::new(-5.0, 1.85, -4.0), Vec3::new(5.0, 2.0, -0.6))
        .with_box(Vec3::new(-5.0, 3.85, -4.0), Vec3::new(5.0, 4.0, -0.6))
        .with_box(Vec3::new(-5.0, 0.0, -8.0), Vec3::new(5.0, 10.0, -4.0));
    let plan = find_mantle(&world, &rules, &grab(Vec3::ZERO, EYE)).expect("нижний с улицы");
    assert!((plan.ledge.top_feet.y - 2.0).abs() < 1e-3, "{plan:?}");

    let between = Vec3::new(0.0, 2.0, -2.0);
    let under_lower = Vec3::new(0.0, 0.0, -2.0);
    for feet in [between, under_lower] {
        for facing in [Vec3::Z, Vec3::NEG_Z] {
            let query = MantleQuery {
                facing,
                ..grab(feet, feet + EYE)
            };
            assert_eq!(
                find_mantle(&world, &rules, &query),
                None,
                "{feet} → {facing}"
            );
        }
    }

    let mut rng = Pcg32::new(41, 122);
    let on_upper = Vec3::new(0.0, 4.0, -1.5);
    for (feet, ceiling) in [
        (between, 3.5),
        (under_lower, 1.5),
        (on_upper, f32::INFINITY),
    ] {
        for _ in 0..2000 {
            let aim = Vec3::new(
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
            );
            let Some(plan) = plan_blink(&world, &rules, feet, feet + EYE, aim) else {
                continue;
            };
            // Из-под плиты — не выше неё; с верхнего — не в щель под ним и не на кромку нижнего.
            assert!(plan.feet.y < ceiling, "{feet}: {aim:?} → {plan:?}");
            if feet == on_upper {
                let in_gap = plan.feet.x.abs() < 5.0
                    && plan.feet.z < -0.6
                    && plan.feet.y > 1.9
                    && plan.feet.y < 3.5;
                assert!(!in_gap, "с верхнего в щель: {aim:?} → {plan:?}");
                let lower_edge = plan.ledge.is_some_and(|l| (l.edge.y - 2.0).abs() < 0.1);
                assert!(
                    !lower_edge,
                    "с верхнего на кромку нижнего: {aim:?} → {plan:?}"
                );
            }
        }
    }
}

/// Фонарь над улицей ближе мостков, на высоте торца, но под лучом от глаз к кромке: луч торца идёт от
/// предыдущей колонки, фонарь его не перехватывает.
#[test]
fn nearer_object_at_face_height_does_not_steal_the_magnet() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let bridge = ground()
        .with_box(Vec3::new(-5.0, 2.8, -12.0), Vec3::new(5.0, 3.0, -6.0))
        .with_box(Vec3::new(-0.1, 2.9, -3.1), Vec3::new(0.1, 3.1, -2.9));
    let edge = Vec3::new(0.0, 3.0, -6.0);
    for deg in magnet_offsets() {
        let plan = plan_blink(&bridge, &rules, Vec3::ZERO, EYE, aim_above(EYE, edge, deg))
            .unwrap_or_else(|| panic!("{deg}°: рывка нет"));
        assert_eq!(plan.outcome, BlinkOutcome::Stand, "{deg}°: {plan:?}");
        assert!(
            (plan.feet.y - 3.0).abs() < 1e-3,
            "{deg}°: на мостках: {plan:?}"
        );
    }
}

// --- Скат крыши и лестница под магнитом ---------------------------------------------------------

/// Мир из выпуклых тел (полупространства `n·p ≤ d`) — для ската, которого нет в [`BoxWorld`].
#[derive(Default)]
struct Solids(Vec<Vec<(Vec3, f32)>>);

impl Solids {
    fn with_box(mut self, min: Vec3, max: Vec3) -> Self {
        self.0.push(vec![
            (Vec3::X, max.x),
            (Vec3::NEG_X, -min.x),
            (Vec3::Y, max.y),
            (Vec3::NEG_Y, -min.y),
            (Vec3::Z, max.z),
            (Vec3::NEG_Z, -min.z),
        ]);
        self
    }

    /// Скат крыши над карнизом на z = `eave_z`, высота карниза `eave_y`, подъём к −Z под углом `deg`.
    fn with_roof(mut self, eave_z: f32, eave_y: f32, deg: f32, back_z: f32) -> Self {
        let k = deg.to_radians().tan();
        let n = Vec3::new(0.0, 1.0, k);
        let len = n.length();
        self.0.push(vec![
            (Vec3::X, 5.0),
            (Vec3::NEG_X, 5.0),
            (Vec3::NEG_Y, 0.0),
            (Vec3::Z, eave_z),
            (Vec3::NEG_Z, -back_z),
            (n / len, (eave_y + k * eave_z) / len),
        ]);
        self
    }

    fn inside(solid: &[(Vec3, f32)], p: Vec3) -> bool {
        solid.iter().all(|(n, d)| n.dot(p) < *d)
    }
}

impl SpatialQuery for Solids {
    fn cast_ray(&self, from: Vec3, to: Vec3) -> Option<RayHit> {
        let dir = to - from;
        self.0
            .iter()
            .filter(|s| !Self::inside(s, from))
            .filter_map(|s| {
                let (mut enter, mut exit, mut normal) =
                    (f32::NEG_INFINITY, f32::INFINITY, Vec3::ZERO);
                for (n, d) in s {
                    let (num, den) = (d - n.dot(from), n.dot(dir));
                    if den.abs() < 1e-9 {
                        if num < 0.0 {
                            return None;
                        }
                    } else if den < 0.0 {
                        if num / den > enter {
                            (enter, normal) = (num / den, *n);
                        }
                    } else {
                        exit = exit.min(num / den);
                    }
                }
                (enter <= exit && (0.0..=1.0).contains(&enter)).then_some((enter, normal))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(t, normal)| RayHit {
                point: from + dir * t,
                normal,
            })
    }

    /// Капсула — по сетке точек её коробки (для тестов достаточно).
    fn body_fits(&self, feet: Vec3, body: BodyShape) -> bool {
        let r = body.radius * 0.99;
        let points =
            (0..=4).flat_map(|i| (0..=8).flat_map(move |j| (0..=4).map(move |k| (i, j, k))));
        !points.into_iter().any(|(i, j, k)| {
            let p = feet
                + Vec3::new(
                    -r + 2.0 * r * i as f32 / 4.0,
                    body.height * (0.01 + 0.98 * j as f32 / 8.0),
                    -r + 2.0 * r * k as f32 / 4.0,
                );
            self.0.iter().any(|s| Self::inside(s, p))
        })
    }

    fn line_blocked(&self, from: Vec3, to: Vec3, _channel: LineChannel) -> bool {
        self.cast_ray(from, to).is_some()
    }
}

fn solid_ground() -> Solids {
    Solids::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
}

/// Скат круче `floor_min_normal_y` — не пол, его карниз не край: магнит не даёт ни виса, ни стойки на
/// скате. Пологий скат — пол: если магнит берёт край, то карниз, и стоят на скате.
#[test]
fn magnet_over_roof_slope_finds_no_false_edge() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let eave = Vec3::new(0.0, 3.0, -6.0);
    let steep = solid_ground().with_roof(eave.z, eave.y, 50.0, -12.0);
    assert!(50.0_f32.to_radians().cos() < t.abilities.ledge.floor_min_normal_y);
    for deg in magnet_offsets() {
        if let Some(plan) = plan_blink(&steep, &rules, Vec3::ZERO, EYE, aim_above(EYE, eave, deg)) {
            assert_ne!(
                plan.outcome,
                BlinkOutcome::Hang,
                "крутой скат, {deg}°: {plan:?}"
            );
            assert!(
                plan.feet.y < 1.0,
                "на крутом скате не стоят, {deg}°: {plan:?}"
            );
        }
    }
    let gentle = solid_ground().with_roof(eave.z, eave.y, 20.0, -12.0);
    for deg in magnet_offsets() {
        let Some(plan) = plan_blink(&gentle, &rules, Vec3::ZERO, EYE, aim_above(EYE, eave, deg))
        else {
            continue;
        };
        if let Some(ledge) = plan.ledge {
            assert!(
                ledge.edge.distance(eave) < 0.1,
                "край — карниз, {deg}°: {plan:?}"
            );
        }
        if plan.outcome == BlinkOutcome::Stand && plan.feet.y > 1.0 {
            assert!(plan.feet.z < eave.z, "стоят на скате, {deg}°: {plan:?}");
            assert!(gentle.body_fits(lift(plan.feet, rules.ledge), rules.body));
        }
    }
}

/// Лестница (проступь 0,3 м — мельче `inset`, подъём 0,18) под магнитом: виса на кромке ступени нет,
/// стоят — на проступи.
#[test]
fn magnet_over_stairs_gives_no_hang_on_a_step() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let (tread, riser) = (0.3, 0.18);
    let stairs = (0..12).fold(ground(), |w, i| {
        let near = -3.0 - tread * i as f32;
        w.with_box(
            Vec3::new(-1.0, 0.0, near - tread),
            Vec3::new(1.0, riser * (i + 1) as f32, near),
        )
    });
    let mut rng = Pcg32::new(12, 18);
    for step in 0..12 {
        let edge = Vec3::new(0.0, riser * (step + 1) as f32, -3.0 - tread * step as f32);
        for deg in magnet_offsets() {
            let jitter = rng.range(-0.2, 0.2);
            let Some(plan) = plan_blink(
                &stairs,
                &rules,
                Vec3::ZERO,
                EYE,
                aim_above(EYE, edge, deg + jitter),
            ) else {
                continue;
            };
            assert_ne!(
                plan.outcome,
                BlinkOutcome::Hang,
                "ступень {step}, {deg}°: {plan:?}"
            );
            if plan.outcome == BlinkOutcome::Stand && plan.feet.y > 1e-3 {
                let level = plan.feet.y / riser;
                assert!(
                    (level - level.round()).abs() < 1e-2,
                    "на проступи: {plan:?}"
                );
            }
        }
    }
}
