//! Вода: у каждой воды есть хотя бы один выход, и выходы лежат на её кромке (допуск —
//! `abilities.ledge.surface_skin`).

use super::geometry::rect;
use super::{at, building_file};
use crate::config::{GameTuning, Validator};
use crate::level::schema::{RawLevel, Water};

pub(super) fn check(raw: &RawLevel, tuning: &GameTuning, v: &mut Validator) {
    let skin = tuning.abilities.ledge.surface_skin;
    let mut lists = vec![("outdoor.toml".to_owned(), &raw.outdoor.water)];
    lists.extend(
        raw.buildings
            .iter()
            .map(|b| (building_file(&b.id), &b.water)),
    );
    for (file, list) in lists {
        for (i, w) in list.iter().enumerate() {
            water(&file, i, w, skin, v);
        }
    }
}

fn water(file: &str, i: usize, w: &Water, skin: f32, v: &mut Validator) {
    let mut s = v.scope(&at(file, "water", i, &w.id));
    rect(&mut s, "rect", &w.rect);
    s.positive("depth", w.depth);
    if w.exits.is_empty() {
        s.fail("exits", "у воды нужен хотя бы один выход");
    }
    let r = &w.rect;
    for (j, &[x, _, z]) in w.exits.iter().enumerate() {
        let inside = x >= r.min[0] - skin
            && x <= r.max[0] + skin
            && z >= r.min[1] - skin
            && z <= r.max[1] + skin;
        let edge = [x - r.min[0], r.max[0] - x, z - r.min[1], r.max[1] - z]
            .into_iter()
            .map(f32::abs)
            .fold(f32::INFINITY, f32::min);
        let message = match (inside, edge <= skin) {
            (false, _) => "лежит вне воды",
            (true, false) => "лежит внутри воды, а не на кромке",
            (true, true) => continue,
        };
        s.fail(
            &format!("exits[{j}]"),
            format!("выход [{x}, {z}] {message}"),
        );
    }
}
