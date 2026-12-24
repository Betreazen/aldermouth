//! Правило края в мире игрока: отказ подъёма честный — герой продолжает прыжок и не
//! застревает; метка прицела телепорта показывает ровно то, что сделает рывок.
//!
//! Тело двигает упрощённый «движок» из `tests`: пол — плоскость y = 0, коробки тело не сталкивают.

use glam::{Quat, Vec3};

use super::tests::{Body, frame, idle, world};
use super::*;
use crate::locomotion::LocomotionInput;
use crate::test_support::{self, BoxWorld};

/// Глаза над ступнями в упрощённом «движке» (`tests::EYE`).
const EYE: Vec3 = Vec3::new(0.0, 1.65, 0.0);

fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
}

/// Прыжок зажат; `pressed` — нажат на этом кадре.
fn jump_held(pressed: bool) -> PlayerIntent {
    let mut intent = idle();
    intent.locomotion.jump = pressed;
    intent.jump_held = true;
    intent
}

fn mantling(w: &World) -> bool {
    matches!(
        w.player().mode(),
        PlayerMode::Traverse {
            path: TraversePath::Mantle { .. },
            ..
        }
    )
}

/// Прыжок у уступа 2 м с зажатым прыжком. Над кромкой, перед торцом, — балка на пути тела через
/// кромку (участок Г стенда): ни одного кадра подъёма или виса, тело взлетает и возвращается на
/// землю, режим всё время — земля. Без балки тот же прыжок — подъём.
#[test]
fn refused_rise_keeps_the_jump() {
    let open = ground().with_box(Vec3::new(-5.0, 0.0, -6.0), Vec3::new(5.0, 2.0, -0.6));
    let mut w = world();
    let mut body = Body::at(Vec3::ZERO);
    frame(&mut w, &open, &mut body, jump_held(true), Vec3::NEG_Z);
    assert!(mantling(&w), "без балки — подъём");

    // Балка не над телом: упрощённый «движок» тело о предметы не останавливает, а ниже рук за тело
    // отвечает физика (уточнение). Отказ держится на всём прыжке — перенос тела над кромкой
    // задевает балку.
    let beam = open.with_box(Vec3::new(-5.0, 2.4, -0.6), Vec3::new(5.0, 2.6, -0.42));
    let mut w = world();
    let mut body = Body::at(Vec3::ZERO);
    let mut apex = 0.0_f32;
    for i in 0..120 {
        frame(&mut w, &beam, &mut body, jump_held(i == 0), Vec3::NEG_Z);
        assert_eq!(w.player().mode(), &PlayerMode::Ground, "кадр {i}");
        apex = apex.max(body.feet.y);
    }
    assert!(apex > 1.0, "прыжок идёт: вершина {apex}");
    assert!(
        body.feet.y.abs() < 1e-6,
        "тело вернулось на землю: {}",
        body.feet.y
    );
}

/// Прицел от глаз в начале координат выше точки `edge` на `degrees`.
fn aim_above(edge: Vec3, degrees: f32) -> Vec3 {
    let to_edge = (edge - EYE).normalize();
    let right = to_edge.cross(Vec3::Y).normalize();
    Quat::from_axis_angle(right, degrees.to_radians()) * to_edge
}

/// Прицел зажат несколько кадров — на ходу (`walk`: глаза меняются от кадра к кадру) или стоя, —
/// затем отпущен. Метка последнего кадра прицела и прибытие рывка.
fn marker_then_arrival(space: &BoxWorld, aim: Vec3, walk: bool) -> (BlinkPlan, BlinkOutcome, Vec3) {
    let mut w = world();
    let mut body = Body::at(Vec3::ZERO);
    let aiming = PlayerIntent {
        locomotion: LocomotionInput {
            wish_dir: if walk { Vec3::NEG_Z } else { Vec3::ZERO },
            ..idle().locomotion
        },
        moving: walk,
        blink_held: true,
        ..idle()
    };
    let marker = (0..6)
        .map(|_| {
            frame(&mut w, space, &mut body, aiming, aim)
                .report
                .blink_marker
        })
        .last()
        .flatten()
        .expect("метка прицела");
    for _ in 0..90 {
        let f = frame(&mut w, space, &mut body, idle(), aim);
        let finished = f.events.iter().find_map(|r| match r.event {
            WorldEvent::BlinkFinished { outcome, feet } => Some((outcome, feet)),
            _ => None,
        });
        if let Some((outcome, feet)) = finished {
            return (marker, outcome, feet);
        }
    }
    panic!("рывок не кончился");
}

/// Предусловие «закрытой кромки»: предмет в `shaded` заслоняет от глаз кромку `edge` (в `open` её
/// видно), но не перехватывает ни луч прицела `aim`, ни нижний луч магнита — их попадания те же, что
/// в `open`. Без этого случай выродился бы в прицел в предмет.
fn assert_shades_only_the_edge(open: &BoxWorld, shaded: &BoxWorld, edge: Vec3, aim: Vec3) {
    let t = test_support::tuning();
    let blink = &t.abilities.blink;
    let skin = t.abilities.ledge.surface_skin;
    let above = edge + Vec3::new(0.0, skin, skin);
    assert!(open.cast_ray(EYE, above).is_none(), "кромку видно");
    assert!(shaded.cast_ray(EYE, above).is_some(), "кромка закрыта");
    let lowest_deg = blink
        .ledge_magnet_angles_deg
        .iter()
        .copied()
        .fold(0.0, f32::max);
    let right = aim.cross(Vec3::Y).normalize();
    let lowest = Quat::from_axis_angle(right, -lowest_deg.to_radians()) * aim;
    for (ray, dir) in [("прицел", aim), ("нижний луч магнита", lowest)] {
        let end = EYE + dir * blink.max_range;
        let hit = |w: &BoxWorld| w.cast_ray(EYE, end).map(|h| h.point);
        assert_eq!(hit(shaded), hit(open), "{ray} не задевает предмет");
    }
}

/// Метка = применение: на прицелах в пол, в стену (вис), над кромкой стены (магнит), над
/// тонкой плитой, над тонкой плитой с закрытой от глаз кромкой и в обрыв исход и место метки — те,
/// что сделал рывок.
///
/// Закрытая кромка: предмет над улицей лежит между лучом прицела и нижним лучом магнита и заслоняет
/// от глаз только кромку. Магнит сверху её находит, но не берёт: ни метки зацепа, ни виса —
/// рывок идёт к прицелу. Здесь герой целится стоя: лучи проходят у предмета с запасом в
/// сантиметры.
#[test]
fn blink_marker_matches_magnet() {
    let wall = ground().with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0));
    let slab = ground().with_box(Vec3::new(-5.0, 2.8, -12.0), Vec3::new(5.0, 3.0, -6.0));
    let shaded = slab
        .clone()
        .with_box(Vec3::new(-5.0, 2.2, -3.05), Vec3::new(5.0, 2.42, -2.95));
    let cliff = BoxWorld::default()
        .with_box(Vec3::new(-50.0, -1.0, -1.0), Vec3::new(50.0, 0.0, 50.0))
        .with_box(Vec3::new(-50.0, -11.0, -50.0), Vec3::new(50.0, -10.0, -1.0));
    let slab_edge = Vec3::new(0.0, 3.0, -6.0);
    assert_shades_only_the_edge(&slab, &shaded, slab_edge, aim_above(slab_edge, 3.0));
    let cases = [
        (
            "пол",
            &ground(),
            (Vec3::new(0.0, 0.0, -6.0) - EYE).normalize(),
            true,
        ),
        (
            "вис",
            &wall,
            (Vec3::new(0.0, 3.6, -11.0) - EYE).normalize(),
            true,
        ),
        (
            "магнит",
            &wall,
            aim_above(Vec3::new(0.0, 4.0, -11.0), 2.0),
            true,
        ),
        ("тонкая плита", &slab, aim_above(slab_edge, 3.0), false),
        ("закрытая кромка", &shaded, aim_above(slab_edge, 3.0), false),
        ("обрыв", &cliff, Vec3::NEG_Z, true),
    ];
    for (name, space, aim, walk) in cases {
        let (marker, outcome, feet) = marker_then_arrival(space, aim, walk);
        assert_eq!(marker.outcome, outcome, "{name}: {marker:?}");
        assert!(
            marker.feet.distance(feet) < 1e-4,
            "{name}: метка {} ≠ прибытие {feet}",
            marker.feet
        );
        match name {
            "тонкая плита" => {
                assert!((marker.feet.y - 3.0).abs() < 1e-3, "{name}: {marker:?}")
            }
            "закрытая кромка" => {
                assert_ne!(marker.outcome, BlinkOutcome::Hang, "{name}: {marker:?}");
                assert!(
                    marker.ledge.is_none() && marker.feet.y < 2.0,
                    "{name}: {marker:?}"
                );
            }
            _ => {}
        }
    }
}
