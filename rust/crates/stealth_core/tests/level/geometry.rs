//! Геометрия: прямоугольники, этажи, входы на гранях, комнаты внутри пятна, точки в границах.

use stealth_core::level::{
    Entrance, EntranceKind, OnAlarm, Rect, RoofCap, RoofCapKind, Room, Side, Storey, Surface,
};

use crate::support::{assert_problem, assert_valid, building, minimal};

#[test]
fn rect_and_box_min_is_below_max() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").footprint.min[0] = 12.0;
    assert_problem(&raw, &["buildings/warehouse.toml", "footprint", "min"]);
    let mut raw = minimal();
    raw.outdoor.blocks[0].max[1] = 0.0;
    assert_problem(&raw, &["outdoor.toml: blocks[0]", "max"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").rooms[0].rect.max[1] = -1.0;
    assert_problem(&raw, &["rooms[0]", "rect"]);
}

#[test]
fn storeys_go_up_without_overlap() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").levels[1].elevation = 3.0;
    assert_problem(&raw, &["levels[1]", "elevation"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").levels[1].index = 1;
    assert_problem(&raw, &["levels[1]", "index"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").levels[0].height = 0.0;
    assert_problem(&raw, &["levels[0]", "height"]);
}

#[test]
fn room_floor_is_within_its_storey() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").rooms[1].floor_y = 4.5;
    assert_problem(&raw, &["rooms[1]", "warehouse.gallery", "floor_y"]);
}

#[test]
fn rooms_and_voids_lie_inside_the_footprint() {
    let mut raw = minimal();
    let b = building(&mut raw, "warehouse");
    b.rooms[0].rect.max[0] = 11.0;
    b.voids[0].rect.min[1] = -1.0;
    assert_problem(&raw, &["rooms[0]", "rect", "пятн"]);
    assert_problem(&raw, &["voids[0]", "rect", "пятн"]);
}

#[test]
fn entrance_lies_on_its_face_of_the_footprint() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[0].base[2] = 7.0;
    assert_problem(&raw, &["entrances[0]", "warehouse.v1", "base", "south"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[0].base[0] = 9.5;
    assert_problem(&raw, &["entrances[0]", "base", "south"]);
}

#[test]
fn entrance_within_surface_skin_of_its_face_passes() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[0].base[2] = 8.01;
    assert_valid(&raw);
}

#[test]
fn opening_along_the_whole_side_passes() {
    let mut raw = minimal();
    let e = &mut building(&mut raw, "warehouse").entrances[0];
    e.kind = EntranceKind::Opening;
    e.door = None;
    e.base = [5.0, 0.0, 8.0];
    e.size = [10.0, 3.0];
    building(&mut raw, "warehouse").doors.clear();
    raw.placement.keys[0].opens.clear();
    assert_valid(&raw);
}

#[test]
fn entrance_fits_its_storey_height() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[1].base[1] = 7.0;
    assert_problem(&raw, &["entrances[1]", "warehouse.v2", "этаж"]);
}

/// Кровельная будка: этаж 3 только над северо-восточным углом склада.
pub fn with_roof_booth(raw: &mut stealth_core::level::RawLevel) {
    let b = building(raw, "warehouse");
    b.roof.height = 10.0;
    b.levels.push(Storey {
        index: 3,
        elevation: 7.5,
        height: 2.5,
        footprint: Some(Rect {
            min: [7.0, 0.0],
            max: [10.0, 3.0],
        }),
    });
    b.rooms.push(Room {
        id: "warehouse.booth".into(),
        level: 3,
        floor_y: 7.5,
        rect: Rect {
            min: [7.0, 0.0],
            max: [10.0, 3.0],
        },
        surface: Surface::Wood,
    });
    b.entrances.push(Entrance {
        id: "warehouse.v3".into(),
        kind: EntranceKind::Opening,
        level: 3,
        side: Side::South,
        base: [8.5, 7.5, 3.0],
        size: [1.0, 2.0],
        leads_to: "warehouse.booth".into(),
        door: None,
        depth: None,
    });
}

#[test]
fn partial_storey_is_checked_against_its_own_footprint() {
    let mut raw = minimal();
    with_roof_booth(&mut raw);
    assert_valid(&raw);

    let mut raw = minimal();
    with_roof_booth(&mut raw);
    let b = building(&mut raw, "warehouse");
    b.entrances[2].base = [8.5, 7.5, 8.0];
    assert_problem(&raw, &["entrances[2]", "warehouse.v3", "base", "south"]);

    let mut raw = minimal();
    with_roof_booth(&mut raw);
    building(&mut raw, "warehouse").rooms[3].rect.min = [0.0, 0.0];
    assert_problem(&raw, &["rooms[3]", "rect", "пятн"]);

    let mut raw = minimal();
    with_roof_booth(&mut raw);
    if let Some(fp) = &mut building(&mut raw, "warehouse").levels[2].footprint {
        fp.max[0] = 12.0;
    }
    assert_problem(&raw, &["levels[2]", "footprint", "пятн"]);
}

#[test]
fn balcony_has_depth_and_only_balcony_has_it() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[0].kind = EntranceKind::Balcony;
    assert_problem(&raw, &["entrances[0]", "depth"]);
    building(&mut raw, "warehouse").entrances[0].depth = Some(2.0);
    assert_valid(&raw);
    building(&mut raw, "warehouse").entrances[0].kind = EntranceKind::Door;
    assert_problem(&raw, &["entrances[0]", "depth"]);
}

#[test]
fn interior_is_present_exactly_for_enterable_buildings() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").interior = None;
    assert_problem(&raw, &["buildings/warehouse.toml", "interior"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").enterable = false;
    assert_problem(&raw, &["buildings/warehouse.toml", "interior"]);
}

#[test]
fn void_reaching_the_roof_needs_a_roof_cap_and_only_it() {
    let cap = RoofCap {
        kind: RoofCapKind::Skylight,
        curb_height: 0.3,
    };
    let mut raw = minimal();
    building(&mut raw, "warehouse").voids[0].to_level = 3;
    assert_problem(&raw, &["voids[0]", "roof_cap"]);
    building(&mut raw, "warehouse").voids[0].roof_cap = Some(cap.clone());
    assert_valid(&raw);
    let mut raw = minimal();
    building(&mut raw, "warehouse").voids[0].roof_cap = Some(cap);
    assert_problem(&raw, &["voids[0]", "roof_cap"]);
}

#[test]
fn points_lie_inside_level_bounds() {
    let mut raw = minimal();
    raw.placement.guards[0].points[0].position = [100.0, 0.0, 4.0];
    assert_problem(&raw, &["guards[0]", "points[0].position", "границ"]);
    let mut raw = minimal();
    raw.placement.guards[0].on_alarm = Some(OnAlarm {
        goto: [5.0, 0.0, -40.0],
        face: [0.0, 1.0],
    });
    assert_problem(&raw, &["guards[0]", "on_alarm.goto", "границ"]);
    let mut raw = minimal();
    raw.lights.lights[0].position = [-30.0, 3.0, 0.0];
    assert_problem(&raw, &["lights[0]", "position", "границ"]);
    let mut raw = minimal();
    raw.level.start.position = [0.0, 0.0, 31.0];
    assert_problem(&raw, &["level.toml", "start.position", "границ"]);
    let mut raw = minimal();
    raw.routes.routes[0].steps[1].to = [0.0, 0.0, 40.0];
    assert_problem(&raw, &["routes[0]", "steps[1].to", "границ"]);
}

#[test]
fn heading_is_not_zero() {
    let mut raw = minimal();
    raw.level.start.facing = [0.0, 0.0];
    assert_problem(&raw, &["level.toml", "start.facing"]);
}

#[test]
fn voids_and_stairs_go_upward() {
    let mut raw = minimal();
    let b = building(&mut raw, "warehouse");
    b.voids[0].from_level = 2;
    b.voids[0].to_level = 1;
    b.stairs[0].from_level = 2;
    b.stairs[0].to_level = 2;
    assert_problem(&raw, &["voids[0]", "to_level", "выше"]);
    assert_problem(&raw, &["stairs[0]", "to_level", "выше"]);
}

#[test]
fn zones_blocks_water_exits_stairs_and_entrances_lie_inside_bounds() {
    let mut raw = minimal();
    raw.outdoor.zones[1].rect.max[1] = 31.0;
    assert_problem(&raw, &["outdoor.toml: zones[1]", "rect.max", "границ"]);
    let mut raw = minimal();
    raw.outdoor.blocks[0].min[0] = -21.0;
    assert_problem(&raw, &["outdoor.toml: blocks[0]", "min", "границ"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").blocks[0].max[2] = 30.5;
    assert_problem(
        &raw,
        &["buildings/warehouse.toml: blocks[0]", "max", "границ"],
    );
    let mut raw = minimal();
    raw.outdoor.water[0].exits.push([-20.5, 0.0, 25.0]);
    assert_problem(&raw, &["water[0]", "exits[1]", "границ"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").stairs[0].top = [9.0, 4.0, 35.0];
    assert_problem(&raw, &["stairs[0]", "top", "границ"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").stairs[0].bottom = [35.0, 0.0, 1.0];
    assert_problem(&raw, &["stairs[0]", "bottom", "границ"]);
    let mut raw = minimal();
    raw.level.bounds.max[1] = 7.0;
    assert_problem(&raw, &["entrances[0]", "warehouse.v1", "base", "границ"]);
}
