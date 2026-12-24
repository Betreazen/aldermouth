//! Вода: у каждой воды есть выходы, и они лежат на её кромке.

use stealth_core::level::{Rect, Water};

use crate::support::{assert_problem, assert_valid, building, minimal};

#[test]
fn water_has_at_least_one_exit() {
    let mut raw = minimal();
    raw.outdoor.water[0].exits.clear();
    assert_problem(&raw, &["outdoor.toml: water[0]", "canal", "exits", "выход"]);
}

#[test]
fn exit_lies_on_the_water_edge() {
    let mut raw = minimal();
    raw.outdoor.water[0].exits = vec![[-15.0, 0.0, 25.0]];
    assert_problem(&raw, &["water[0]", "exits[0]", "кромк"]);
    let mut raw = minimal();
    raw.outdoor.water[0].exits = vec![[-5.0, 0.0, 25.0]];
    assert_problem(&raw, &["water[0]", "exits[0]", "вне воды"]);
    let mut raw = minimal();
    raw.outdoor.water[0].exits = vec![[-20.0, 0.0, 22.0], [-12.0, 0.0, 20.0]];
    assert_valid(&raw);
}

#[test]
fn water_in_a_building_is_checked_too() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").water.push(Water {
        id: "warehouse.pool".into(),
        rect: Rect {
            min: [1.0, 1.0],
            max: [3.0, 3.0],
        },
        surface_y: -0.5,
        depth: 1.0,
        exits: Vec::new(),
    });
    assert_problem(&raw, &["buildings/warehouse.toml: water[0]", "exits"]);
}

#[test]
fn water_rect_and_depth_are_valid() {
    let mut raw = minimal();
    raw.outdoor.water[0].depth = 0.0;
    raw.outdoor.water[0].rect.max[0] = -25.0;
    assert_problem(&raw, &["water[0]", "depth"]);
    assert_problem(&raw, &["water[0]", "rect"]);
}
