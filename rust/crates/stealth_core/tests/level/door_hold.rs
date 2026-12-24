//! Удержание двери на настоящих высотах этажей поставляемых уровней: герой на соседнем
//! этаже прямо над дверью или под ней её не держит, герой на этаже двери рядом с ней — держит.
//!
//! Исходные числа: пол двери — `[[doors]] base` y, полы соседних этажей — `floor_y` комнат того же
//! здания (включая антресоли). Ближайший соседний пол сейчас — 2,5 м (антресоль `test_house`, над
//! `test_house.d1`), а `world.toml [doors] hold_radius` — 4 м по 3D: одним радиусом герой прямо над
//! дверью её держал бы (тест падал на +2,50 м). Поэтому держат только в полосе этажа
//! `hold_height` (1,5 м); тест проверяет, что полоса уже ближайшего соседнего пола.

use std::sync::Arc;

use stealth_core::glam::Vec3;
use stealth_core::level::LevelData;
use stealth_core::traversal::{BodyShape, LineChannel, RayHit, SpatialQuery};
use stealth_core::vision::Eye;
use stealth_core::world::{
    AgentPose, ArchetypeId, Command, ContentId, DoorZone, Pose, RunSeed, TargetKey, TickDelta,
    World, WorldEvent,
};

use crate::support::{game_data_dir, tuning};

const DT: f64 = 1.0 / 60.0;
/// Совпадение высот пола, м: комната на этаже двери.
const SAME_FLOOR: f32 = 0.05;
/// Открывающий охранник — далеко от двери.
const FAR: Vec3 = Vec3::new(500.0, 0.0, 500.0);
/// Герой на этаже двери — на таком расстоянии по горизонтали, м.
const BESIDE: f32 = 1.0;

/// Пустой мир: лучи и тела не нужны.
struct Open;

impl SpatialQuery for Open {
    fn cast_ray(&self, _from: Vec3, _to: Vec3) -> Option<RayHit> {
        None
    }

    fn body_fits(&self, _feet: Vec3, _body: BodyShape) -> bool {
        true
    }

    fn line_blocked(&self, _from: Vec3, _to: Vec3, _channel: LineChannel) -> bool {
        false
    }
}

/// Дверь и высоты соседних полов (над и под ней), по всем поставляемым уровням.
fn doors_and_floor_gaps() -> Vec<(String, Vec3, Vec<f32>)> {
    let tuning = tuning();
    let mut out = Vec::new();
    for level in ["test_polygon", "harbor"] {
        let dir = game_data_dir().join("levels").join(level);
        let data = LevelData::load(&dir, &tuning).unwrap_or_else(|e| panic!("{level}: {e}"));
        for building in &data.raw().buildings {
            for door in &building.doors {
                let base = Vec3::from_array(door.base);
                let mut gaps: Vec<f32> = building
                    .rooms
                    .iter()
                    .map(|r| r.floor_y - base.y)
                    .filter(|dy| dy.abs() > SAME_FLOOR)
                    .collect();
                let above = gaps.iter().copied().filter(|d| *d > 0.0).reduce(f32::min);
                let below = gaps.iter().copied().filter(|d| *d < 0.0).reduce(f32::max);
                gaps = above.into_iter().chain(below).collect();
                out.push((door.id.clone(), base, gaps));
            }
        }
    }
    out
}

/// Открывает дверь далёким охранником и держит героя в `player` всё время автозакрытия;
/// `true` — дверь закрылась.
fn closes_with_player_at(door: &str, at: Vec3, player: Vec3) -> bool {
    let mut w = World::new(Arc::new(tuning()), RunSeed(1));
    w.add_door(ContentId::new(door), DoorZone::point(at), None)
        .expect("дверь");
    let pose = Pose {
        position: FAR,
        forward: Vec3::NEG_Z,
    };
    let agent = w
        .spawn_agent(
            ContentId::new("opener"),
            ArchetypeId::new("guard"),
            pose,
            Vec::new(),
        )
        .expect("охранник");
    let eye = Eye {
        position: FAR + Vec3::Y,
        forward: Vec3::NEG_Z,
    };
    let agent_pose = AgentPose {
        pose,
        eye,
        chest: FAR + Vec3::Y,
        reached: false,
    };
    w.push(Command::OpenDoor {
        agent,
        door: ContentId::new(door),
    })
    .expect("открыть");
    let ticks = (w.tuning().world.doors.auto_close_after / DT).ceil() as usize + 2;
    let mut closed = false;
    for _ in 0..ticks {
        w.report_agent_pose(agent, agent_pose).expect("поза");
        w.report_target(
            TargetKey::Player,
            "player",
            player,
            1.0,
            [("Chest", player)],
        )
        .expect("герой");
        w.tick(TickDelta::unscaled(DT).expect("шаг"), &Open);
        closed |= w
            .drain_events()
            .iter()
            .any(|r| matches!(&r.event, WorldEvent::DoorStateChanged { open: false, .. }));
    }
    closed
}

#[test]
fn player_on_neighbouring_floor_does_not_hold_door() {
    let doors = doors_and_floor_gaps();
    assert!(
        doors.iter().any(|(_, _, gaps)| !gaps.is_empty()),
        "есть двери с соседними этажами"
    );
    let nearest = doors
        .iter()
        .flat_map(|(_, _, gaps)| gaps.iter().map(|g| g.abs()))
        .fold(f32::INFINITY, f32::min);
    let band = tuning().world.doors.hold_height;
    assert!(
        band < nearest,
        "полоса этажа {band} м не уже соседнего пола {nearest} м"
    );
    for (id, base, gaps) in &doors {
        for dy in gaps {
            let above = *base + Vec3::Y * *dy;
            assert!(
                closes_with_player_at(id, *base, above),
                "{id}: герой на полу в {dy:+.2} м прямо над или под дверью держит её"
            );
        }
    }
}

#[test]
fn player_on_door_floor_beside_it_holds_door() {
    for (id, base, _) in doors_and_floor_gaps() {
        let beside = base + Vec3::X * BESIDE;
        assert!(
            !closes_with_player_at(&id, base, beside),
            "{id}: герой рядом, дверь закрылась"
        );
    }
}
