//! Запросы `room_at`, `surface_at`, `zone_at` по минимальной фикстуре: зал с галереей (два
//! `floor_y` на одном этаже), проём тали (пустота), навес над дверью, ящик и вода на улице.

use stealth_core::glam::Vec3;
use stealth_core::level::{LevelData, RoomRef, Surface};

use crate::support::{fixture_dir, tuning};

fn level() -> LevelData {
    LevelData::load(&fixture_dir("minimal"), &tuning())
        .unwrap_or_else(|e| panic!("уровень не загрузился: {e}"))
}

fn room(p: [f32; 3]) -> Option<String> {
    let data = level();
    data.room_at(Vec3::from_array(p)).map(|r| r.room.to_owned())
}

#[test]
fn room_at_gives_building_storey_and_room() {
    let data = level();
    assert_eq!(
        data.room_at(Vec3::new(5.0, 1.0, 4.0)),
        Some(RoomRef {
            building: "warehouse",
            level: 1,
            room: "warehouse.hall",
        })
    );
    assert_eq!(room([5.0, 5.0, 4.0]).as_deref(), Some("warehouse.loft"));
}

#[test]
fn gallery_above_the_hall_is_told_apart_by_floor_height() {
    assert_eq!(room([1.0, 3.0, 4.0]).as_deref(), Some("warehouse.gallery"));
    assert_eq!(room([1.0, 1.0, 4.0]).as_deref(), Some("warehouse.hall"));
}

#[test]
fn point_in_a_void_is_not_in_the_room_above() {
    assert_eq!(
        room([7.0, 5.0, 3.0]).as_deref(),
        Some("warehouse.hall"),
        "в проёме тали пола чердака нет"
    );
    assert_eq!(
        room([5.0, 5.0, 3.0]).as_deref(),
        Some("warehouse.loft"),
        "рядом с проёмом — чердак"
    );
}

#[test]
fn feet_slightly_below_the_floor_still_count() {
    assert_eq!(room([5.0, 3.99, 4.0]).as_deref(), Some("warehouse.loft"));
    assert_eq!(room([5.0, -0.01, 4.0]).as_deref(), Some("warehouse.hall"));
}

#[test]
fn outside_buildings_and_above_the_roof_there_is_no_room() {
    assert_eq!(room([15.0, 0.0, 15.0]).as_deref(), None);
    assert_eq!(room([5.0, 7.6, 4.0]).as_deref(), None);
}

#[test]
fn surface_comes_from_room_then_water_then_block_or_zone() {
    let data = level();
    let at = |p: [f32; 3]| data.surface_at(Vec3::from_array(p));
    assert_eq!(at([5.0, 0.0, 4.0]), Some(Surface::Stone), "зал");
    assert_eq!(at([1.0, 2.5, 4.0]), Some(Surface::Wood), "галерея");
    assert_eq!(
        at([5.0, 3.2, 9.0]),
        Some(Surface::Wood),
        "навес над дверью на улице"
    );
    assert_eq!(
        at([5.0, 0.0, 9.0]),
        Some(Surface::Stone),
        "под навесом — мостовая"
    );
    assert_eq!(at([12.5, 1.0, 12.5]), Some(Surface::Wood), "на ящике");
    assert_eq!(at([15.0, 0.0, 15.0]), Some(Surface::Stone), "улица");
    assert_eq!(at([-15.0, -2.0, 25.0]), Some(Surface::Water), "в канале");
    assert_eq!(at([100.0, 0.0, 100.0]), None, "за пределами всех зон");
}

#[test]
fn zone_at_picks_the_highest_zone_not_above_the_point() {
    let data = level();
    let zone = |p: [f32; 3]| data.zone_at(Vec3::from_array(p)).map(|z| z.id.as_str());
    assert_eq!(zone([20.5, 4.0, 5.0]), Some("wall_top"));
    assert_eq!(zone([20.5, 0.0, 5.0]), Some("street"));
    assert_eq!(zone([100.0, 0.0, 100.0]), None);
}

/// Будка на крыше (частичный этаж 3) поднимает верх здания до 10 м, но над крышей вне будки
/// комнаты нет: у каждой комнаты свой потолок — верх её этажа.
#[test]
fn above_a_lower_roof_next_to_a_partial_storey_there_is_no_room() {
    let mut raw = crate::support::minimal();
    crate::geometry::with_roof_booth(&mut raw);
    let data = LevelData::from_raw(raw, &tuning()).unwrap_or_else(|e| panic!("{e}"));
    let room = |p: [f32; 3]| data.room_at(Vec3::from_array(p)).map(|r| r.room);
    assert_eq!(room([5.0, 7.6, 4.0]), None, "на крыше чердака");
    assert_eq!(room([8.5, 8.0, 1.5]), Some("warehouse.booth"));
}

#[test]
fn void_air_belongs_to_the_room_below_up_to_the_void_top() {
    let data = level();
    let room = |p: [f32; 3]| data.room_at(Vec3::from_array(p)).map(|r| r.room);
    assert_eq!(
        room([7.0, 7.0, 3.0]),
        Some("warehouse.hall"),
        "в проёме тали до верха этажа 2"
    );
}
