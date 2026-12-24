//! Путь тела при подъёме на край: предмет на пути вверх через кромку не пускает, предмет ниже
//! тела в момент зацепа и предмет над полом сверху, под которым тело встаёт в приседе, — не мешают.

use glam::{Quat, Vec3};

use super::*;
use crate::test_support::{BoxWorld, tuning};

/// Торец уступа — на z = −0,6, герой лицом по −Z.
const FACE_Z: f32 = -0.6;

fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
}

/// Уступ с верхом `top` от торца [`FACE_Z`] вглубь.
fn terrace(top: f32) -> BoxWorld {
    ground().with_box(Vec3::new(-5.0, 0.0, -6.0), Vec3::new(5.0, top, FACE_Z))
}

/// Нарочное забирание из `feet` с глазами стоя.
fn grab(feet: Vec3, t: &GameTuning) -> MantleQuery {
    MantleQuery {
        feet,
        eye: feet + Vec3::Y * t.player.body.stand_eye_height,
        crouched: false,
        facing: Vec3::NEG_Z,
        fall_speed: 0.0,
        carrying_body: false,
        trigger: MantleTrigger::Deliberate,
    }
}

/// Вывеска над плечами героя ниже кромки: с ней подъёма нет — ни зацепа, ни плана; без неё есть.
/// Вывеска — над задней половиной тела, луч от глаз к кромке её не задевает: отказ даёт путь тела, а
/// не взгляд. Стоя у торца и в прыжке, прижавшись к нему.
#[test]
fn rise_blocked_by_object_in_path() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let stand_height = t.player.body.stand_height;
    let cases = [
        // (уступ, ступни, низ и верх вывески, её ближний к торцу край по z)
        ("стоя", 2.0, Vec3::ZERO, (1.85, 1.95), 0.05),
        (
            "в прыжке",
            2.5,
            Vec3::new(0.0, 0.6, -0.18),
            (2.44, 2.49),
            -0.1,
        ),
    ];
    for (name, top, feet, (low, high), near_z) in cases {
        let open = terrace(top);
        let sign = open
            .clone()
            .with_box(Vec3::new(-5.0, low, near_z), Vec3::new(5.0, high, 1.0));
        assert!(feet.y + stand_height < low, "{name}: вывеска над головой");
        assert!(
            sign.body_fits(lift(feet, rules.ledge), rules.body),
            "{name}"
        );

        let query = grab(feet, &t);
        let plan = find_mantle(&open, &rules, &query)
            .unwrap_or_else(|| panic!("{name}: без вывески подъём есть"));
        assert!(
            edge::edge_in_view(&sign, &rules, query.eye, &plan.ledge),
            "{name}: вывеска не заслоняет кромку"
        );
        assert_eq!(
            find_mantle(&sign, &rules, &query),
            None,
            "{name}: сквозь вывеску не поднимаются"
        );
    }
}

/// Подоконник под героем в прыжке (тело над ним, по горизонтали — над его выносом), прыжок вплотную
/// к стене под вывеской и вис над вывеской: подъём и вис проходят. Ниже рук за тело отвечает физика
/// прыжка, столб подъёма начинается от рук (уточнение).
#[test]
fn object_below_hands_does_not_block_rise() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let top = 2.5;
    let sill = terrace(top).with_box(Vec3::new(-5.0, 0.9, FACE_Z), Vec3::new(5.0, 1.0, -0.45));
    let feet = Vec3::new(0.0, 1.05, -0.18);
    assert!(sill.body_fits(lift(feet, rules.ledge), rules.body));
    // Столб от земли под теми же ступнями задел бы подоконник: он под телом по горизонтали.
    let from_ground = Vec3::new(feet.x, 0.0, feet.z);
    assert!(!sill.body_fits(lift(from_ground, rules.ledge), rules.body));
    let plan = find_mantle(&sill, &rules, &grab(feet, &t)).expect("подоконник под ступнями");
    assert!((plan.ledge.top_feet.y - top).abs() < 1e-3, "{plan:?}");

    // Прыжок вплотную: центр капсулы в 0,5 м от фасада, кромка 3,8 на пределе подъёма (ступни 1,8),
    // вывеска с выносом 0,2 на 0,25 и 0,2 м ниже кромки (участки Б и В стенда). Капсула туда
    // долетает: её скруглённый верх над краем выноса (0,3 м от оси) — на ступни + 1,665 м, ниже низа
    // вывески. Тело в `BoxWorld` — коробка, поэтому место тела здесь не проверяется.
    let edge = 3.8;
    let close = Vec3::new(0.0, edge - t.abilities.mantle.max_height, FACE_Z + 0.5);
    for sign_top in [edge - 0.25, edge - 0.2] {
        let signed = terrace(edge).with_box(
            Vec3::new(-5.0, sign_top - 0.08, FACE_Z),
            Vec3::new(5.0, sign_top, FACE_Z + 0.2),
        );
        let plan = find_mantle(&signed, &rules, &grab(close, &t))
            .unwrap_or_else(|| panic!("вывеска верхом на {sign_top}: подъём вплотную"));
        assert!((plan.ledge.top_feet.y - edge).abs() < 1e-3, "{plan:?}");
    }

    // Стена 4 м, вис на 2,1; вывеска 1,7–2,0 с выносом 0,5 м — под ступнями висящего героя.
    let eye = Vec3::Y * t.player.body.stand_eye_height;
    let wall = ground().with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0));
    let low_sign = wall
        .clone()
        .with_box(Vec3::new(-5.0, 1.7, -11.0), Vec3::new(5.0, 2.0, -10.5));
    let aim = (Vec3::new(0.0, 3.6, -11.0) - eye).normalize();
    let plan = plan_blink(&low_sign, &rules, Vec3::ZERO, eye, aim).expect("рывок к стене");
    assert_eq!(plan.outcome, BlinkOutcome::Hang, "{plan:?}");
    let ledge = plan.ledge.expect("уступ виса");
    assert!(
        (plan.feet.y - (ledge.edge.y - t.abilities.ledge.hang_drop)).abs() < 1e-3,
        "вис над вывеской: {plan:?}"
    );
    assert!(plan.feet.y > 2.0, "вывеска ниже ступней: {plan:?}");

    // Вывеска 0,08 м с выносом 0,2 на 0,25 м ниже кромки — у тела висящего героя: тело отодвигается
    // от стены на вынос, руки достают кромку (`mantle.forward_reach`).
    let sign_top = 4.0 - 0.25;
    let high_sign = wall.with_box(
        Vec3::new(-5.0, sign_top - 0.08, -11.0),
        Vec3::new(5.0, sign_top, -10.8),
    );
    let plan = plan_blink(&high_sign, &rules, Vec3::ZERO, eye, aim).expect("рывок к стене");
    assert_eq!(
        plan.outcome,
        BlinkOutcome::Hang,
        "вис над выступом: {plan:?}"
    );
    let ledge = plan.ledge.expect("уступ виса");
    assert!(high_sign.body_fits(plan.feet, rules.body), "{plan:?}");
    let off_wall = plan.feet.z - ledge.edge.z;
    assert!(
        off_wall >= rules.body.radius + 0.2
            && off_wall <= rules.body.radius + t.abilities.mantle.forward_reach,
        "тело за выносом, руки на кромке: {off_wall}"
    );
    assert!(
        (plan.feet.y - (ledge.edge.y - t.abilities.ledge.hang_drop)).abs() < 1e-3,
        "{plan:?}"
    );
}

/// Стол на полу сверху — столешница над кромкой с выносом над героем, под ней место только для
/// приседа: подъём проходит в присед, стоя и в прыжке. Путь вверх кончается у кромки.
#[test]
fn object_on_upper_floor_leaves_crouch_rise() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let top = 1.6;
    let table = terrace(top).with_box(
        Vec3::new(-5.0, top + 1.3, -3.0),
        Vec3::new(5.0, top + 1.4, -0.3),
    );
    for feet in [Vec3::ZERO, Vec3::new(0.0, 0.5, -0.18)] {
        let plan = find_mantle(&table, &rules, &grab(feet, &t))
            .unwrap_or_else(|| panic!("{feet}: под столом есть место для приседа"));
        assert!(plan.ledge.crouch_only, "{feet}: в приседе: {plan:?}");
        assert!(
            (plan.ledge.top_feet.y - top).abs() < 1e-3,
            "{feet}: {plan:?}"
        );
    }
}

/// Стенд края — коробки `edge_stand_*` из `game/data/levels/test_polygon/outdoor.toml`: фасад
/// x = −37, кромка 3,8, герой лицом к фасаду. Прыжок с земли: ступни 1,8 (кромка на пределе подъёма)
/// … 2,0 (вершина). А, Б, В и Д — подъём с любого расстояния, в том числе вплотную (центр капсулы в
/// 0,5 м от фасада); Г — ни с какого. Рывок в стену ниже кромки — вис на всех участках, и на Г (
/// балка над кромкой висящее тело не задевает); подняться из виса на Г нельзя.
///
/// Вплотную ступни 1,9 и 2,0 под вывесками Б и В капсула не достигает (её задерживает вывеска), но
/// правило подъёма там тоже пускает: столб от рук выше вывески.
#[test]
fn edge_stand_sections() {
    const FACADE_X: f32 = -37.0;
    let t = tuning();
    let rules = player_rules(&t, false);
    let section = |(z0, z1): (f32, f32), item: Option<(Vec3, Vec3)>| {
        let wall = ground().with_box(Vec3::new(-40.0, 0.0, z0), Vec3::new(FACADE_X, 3.8, z1));
        let world = match item {
            Some((min, max)) => wall.with_box(min, max),
            None => wall,
        };
        (world, 0.5 * (z0 + z1))
    };
    let sections = [
        ("А", section((-56.0, -54.0), None), true),
        (
            "Б",
            section(
                (-53.0, -51.0),
                Some((Vec3::new(-37.0, 3.47, -53.0), Vec3::new(-36.8, 3.55, -51.0))),
            ),
            true,
        ),
        (
            "В",
            section(
                (-50.0, -48.0),
                Some((Vec3::new(-37.0, 3.52, -50.0), Vec3::new(-36.8, 3.6, -48.0))),
            ),
            true,
        ),
        (
            "Г",
            section(
                (-47.0, -45.0),
                Some((Vec3::new(-36.7, 4.2, -47.0), Vec3::new(-36.5, 4.4, -45.0))),
            ),
            false,
        ),
        (
            "Д",
            section(
                (-44.0, -42.0),
                Some((Vec3::new(-36.7, 5.1, -44.0), Vec3::new(-36.5, 5.3, -42.0))),
            ),
            true,
        ),
    ];
    let eye = t.player.body.stand_eye_height;
    let query = |feet: Vec3| MantleQuery {
        eye: feet + Vec3::Y * eye,
        facing: Vec3::NEG_X,
        ..grab(feet, &t)
    };
    for (name, (world, z), climbs) in &sections {
        for d in [0.5, 0.65, 0.8, 1.0] {
            for feet_y in [1.8, 1.9, 2.0] {
                let feet = Vec3::new(FACADE_X + d, feet_y, *z);
                let plan = find_mantle(world, &rules, &query(feet));
                if !climbs {
                    assert_eq!(plan, None, "{name}, {d} м, ступни {feet_y}: подъёма нет");
                } else {
                    let plan =
                        plan.unwrap_or_else(|| panic!("{name}, {d} м: подъём со ступней {feet_y}"));
                    assert!(
                        (plan.ledge.top_feet.y - 3.8).abs() < 1e-3,
                        "{name}: {plan:?}"
                    );
                }
            }
        }

        let from = Vec3::new(FACADE_X + 6.0, 0.0, *z);
        let aim = (Vec3::new(FACADE_X, 2.5, *z) - (from + Vec3::Y * eye)).normalize();
        let plan = plan_blink(world, &rules, from, from + Vec3::Y * eye, aim)
            .filter(|p| p.outcome == BlinkOutcome::Hang)
            .unwrap_or_else(|| panic!("{name}: рывок под кромку — вис"));
        let ledge = plan.ledge.expect("уступ виса");
        assert_eq!(
            hang_climb_is_clear(world, &rules, plan.feet, &ledge),
            *climbs,
            "{name}: подъём из виса: {plan:?}"
        );
    }
}

/// Прыжок в приседе (ступни на нецелой высоте 3,7; стойка — явным полем запроса): руки над макушкой
/// присевшего тела, и вывеска между макушкой приседа и макушкой стоя не пускает. Стоя та же вывеска
/// ниже рук.
#[test]
fn crouched_jump_rise_starts_at_crouched_head() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let body = &t.player.body;
    let feet = Vec3::new(0.0, 3.7, -0.18);
    let sign = terrace(feet.y + 1.6).with_box(
        Vec3::new(-5.0, feet.y + 1.3, -0.1),
        Vec3::new(5.0, feet.y + 1.4, 1.0),
    );
    let crouched = MantleQuery {
        eye: feet + Vec3::Y * body.crouch_eye_height,
        crouched: true,
        ..grab(feet, &t)
    };
    assert_eq!(find_mantle(&sign, &rules, &crouched), None, "в приседе");
    assert!(
        find_mantle(&sign, &rules, &grab(feet, &t)).is_some(),
        "стоя"
    );
}

/// Стена 4 м (торец на z = −11, рывок из начала координат) с балкой над кромкой снаружи в 0,3–0,5 м
/// от стены, на 0,4 м выше кромки: подъём через неё закрыт, висящее тело она не задевает.
fn wall_under_beam() -> BoxWorld {
    ground()
        .with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0))
        .with_box(Vec3::new(-5.0, 4.4, -10.7), Vec3::new(5.0, 4.6, -10.5))
}

/// Магнит под закрытой кромкой: прицел над кромкой, кромку видно (луч под балкой), до верха
/// не дотянуться — вис, и метка показывает вис. Подъём из этого виса закрыт.
#[test]
fn blink_magnet_hangs_under_blocked_edge() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let world = wall_under_beam();
    let eye = Vec3::Y * t.player.body.stand_eye_height;
    let edge = Vec3::new(0.0, 4.0, -11.0);
    let to_edge = (edge - eye).normalize();
    let right = to_edge.cross(Vec3::Y).normalize();
    let aim = Quat::from_axis_angle(right, 2.0_f32.to_radians()) * to_edge;
    assert_eq!(
        world.cast_ray(eye, eye + aim * t.abilities.blink.max_range),
        None,
        "прицел в воздух над кромкой"
    );
    let plan = plan_blink(&world, &rules, Vec3::ZERO, eye, aim).expect("рывок");
    assert_eq!(plan.outcome, BlinkOutcome::Hang, "{plan:?}");
    let ledge = plan.ledge.expect("уступ виса");
    assert!((ledge.edge.y - 4.0).abs() < 1e-3, "{plan:?}");
    assert!(world.body_fits(plan.feet, rules.body), "{plan:?}");
    assert!(!hang_climb_is_clear(&world, &rules, plan.feet, &ledge));
}

/// Отступ виса не монотонен: у стены тело задевает вывеску (0,25–0,33 м ниже кромки, вынос 0,2), у
/// дальней границы (`forward_reach`) — перила в 1,2–1,3 м от стены на высоте тела; годен вис между
/// ними. Его и находит поиск отступа.
#[test]
fn hang_offset_between_sign_and_far_rail() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let world = ground()
        .with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0))
        .with_box(Vec3::new(-5.0, 3.67, -11.0), Vec3::new(5.0, 3.75, -10.8))
        .with_box(Vec3::new(-5.0, 2.5, -9.8), Vec3::new(5.0, 3.0, -9.7));
    let eye = Vec3::Y * t.player.body.stand_eye_height;
    let aim = (Vec3::new(0.0, 3.6, -11.0) - eye).normalize();
    let plan = plan_blink(&world, &rules, Vec3::ZERO, eye, aim).expect("рывок");
    assert_eq!(plan.outcome, BlinkOutcome::Hang, "{plan:?}");
    let off_wall = plan.feet.z + 11.0;
    assert!(
        (rules.body.radius + 0.2..rules.body.radius + 0.4).contains(&off_wall),
        "между вывеской и перилами: {off_wall}"
    );
    assert!(world.body_fits(plan.feet, rules.body), "{plan:?}");
}

/// Выступ у рук (0,05–0,09 м ниже кромки, вынос 0,2): у стены висящее тело он не задевает, но закрывает
/// подъём. Рывок берёт вис дальше от стены, из которого подняться можно, а не вис у стены без подъёма.
#[test]
fn hang_prefers_offset_with_rise() {
    let t = tuning();
    let rules = player_rules(&t, false);
    let world = ground()
        .with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0))
        .with_box(Vec3::new(-5.0, 3.91, -11.0), Vec3::new(5.0, 3.95, -10.8));
    let eye = Vec3::Y * t.player.body.stand_eye_height;
    let aim = (Vec3::new(0.0, 3.6, -11.0) - eye).normalize();
    let plan = plan_blink(&world, &rules, Vec3::ZERO, eye, aim).expect("рывок");
    assert_eq!(plan.outcome, BlinkOutcome::Hang, "{plan:?}");
    let ledge = plan.ledge.expect("уступ виса");
    let at_wall = hang_position(&rules, &ledge);
    assert!(world.body_fits(at_wall, rules.body), "у стены вис есть");
    assert!(
        !hang_climb_is_clear(&world, &rules, at_wall, &ledge),
        "но без подъёма"
    );
    assert!(
        hang_climb_is_clear(&world, &rules, plan.feet, &ledge),
        "взят вис с подъёмом: {plan:?}"
    );
}
