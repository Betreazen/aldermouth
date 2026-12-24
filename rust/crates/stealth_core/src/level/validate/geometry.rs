//! Геометрия зданий: прямоугольники, этажи по возрастанию без наложений, комнаты и пустоты внутри
//! пятна своего этажа, входы на своей грани и в пределах этажа, балконы, интерьер, вырез кровли.
//! Допуск «на грани» и «в пределах» — `abilities.ledge.surface_skin` из настроек.

use super::{at, building_file};
use crate::config::{GameTuning, Scope, Validator};
use crate::level::schema::{BuildingFile, Entrance, EntranceKind, Point, Rect, Side, Storey};

pub(super) fn check(buildings: &[BuildingFile], tuning: &GameTuning, v: &mut Validator) {
    let skin = tuning.abilities.ledge.surface_skin;
    for b in buildings {
        building(b, skin, v);
    }
}

/// `min < max` по обеим осям.
pub(super) fn rect(s: &mut Scope<'_>, field: &str, r: &Rect) {
    if !(r.min[0] < r.max[0] && r.min[1] < r.max[1]) {
        s.fail(
            field,
            format!("min {:?} должен быть меньше max {:?}", r.min, r.max),
        );
    }
}

/// `min < max` по всем трём осям.
pub(super) fn aabb(s: &mut Scope<'_>, (min_field, min): (&str, Point), max: (&str, Point)) {
    if !(0..3).all(|i| min[i] < max.1[i]) {
        s.fail(
            max.0,
            format!(
                "{min_field} {min:?} должен быть меньше {} {:?}",
                max.0, max.1
            ),
        );
    }
}

/// Прямоугольник `inner` лежит в `outer` с допуском `skin`.
fn inside(inner: &Rect, outer: &Rect, skin: f32) -> bool {
    (0..2).all(|i| inner.min[i] >= outer.min[i] - skin && inner.max[i] <= outer.max[i] + skin)
}

fn building(b: &BuildingFile, skin: f32, v: &mut Validator) {
    let file = building_file(&b.id);
    let mut s = v.scope(&file);
    rect(&mut s, "footprint", &b.footprint);
    s.positive("shell.wall_thickness", b.shell.wall_thickness);
    if b.enterable != b.interior.is_some() {
        s.fail(
            "interior",
            "сцена интерьера есть ровно у входимого здания (enterable = true)",
        );
    }
    storeys(b, &file, skin, v);
    let at_b = Building {
        b,
        file: &file,
        skin,
    };
    rooms(&at_b, v);
    voids(&at_b, v);
    for (i, st) in b.stairs.iter().enumerate() {
        let mut s = v.scope(&at(&file, "stairs", i, &st.id));
        upward(&mut s, st.from_level, st.to_level);
    }
    for (i, e) in b.entrances.iter().enumerate() {
        let mut s = v.scope(&at(&file, "entrances", i, &e.id));
        if let Some(st) = at_b.storey(e.level) {
            entrance(&mut s, e, st, &at_b.plan(st), skin);
        }
    }
    for (i, blk) in b.blocks.iter().enumerate() {
        let mut s = v.scope(&at(&file, "blocks", i, &blk.id));
        aabb(&mut s, ("min", blk.min), ("max", blk.max));
    }
}

/// Здание с его файлом и допуском. Несуществующий этаж здесь пропускается: о нём сообщает
/// проверка ссылок (`references`), чтобы ошибка не повторялась.
struct Building<'a> {
    b: &'a BuildingFile,
    file: &'a str,
    skin: f32,
}

impl Building<'_> {
    fn storey(&self, n: u32) -> Option<&Storey> {
        self.b.levels.iter().find(|l| l.index == n)
    }

    /// Пятно этажа: своё у частичного этажа, иначе пятно здания.
    fn plan(&self, st: &Storey) -> Rect {
        st.footprint.unwrap_or(self.b.footprint)
    }
}

fn rooms(at_b: &Building<'_>, v: &mut Validator) {
    for (i, r) in at_b.b.rooms.iter().enumerate() {
        let mut s = v.scope(&at(at_b.file, "rooms", i, &r.id));
        rect(&mut s, "rect", &r.rect);
        let Some(st) = at_b.storey(r.level) else {
            continue;
        };
        if !inside(&r.rect, &at_b.plan(st), at_b.skin) {
            s.fail("rect", "комната выходит за пятно своего этажа");
        }
        let top = st.elevation + st.height;
        if !(r.floor_y >= st.elevation - at_b.skin && r.floor_y < top) {
            s.fail(
                "floor_y",
                format!(
                    "пол {} вне этажа {} ({}…{top})",
                    r.floor_y, st.index, st.elevation
                ),
            );
        }
    }
}

fn voids(at_b: &Building<'_>, v: &mut Validator) {
    let b = at_b.b;
    let top = b.levels.iter().map(|l| l.index).max();
    for (i, vd) in b.voids.iter().enumerate() {
        let mut s = v.scope(&at(at_b.file, "voids", i, &vd.id));
        rect(&mut s, "rect", &vd.rect);
        upward(&mut s, vd.from_level, vd.to_level);
        let fp = at_b
            .storey(vd.from_level)
            .map_or(b.footprint, |st| at_b.plan(st));
        if !inside(&vd.rect, &fp, at_b.skin) {
            s.fail("rect", "пустота выходит за пятно своего этажа");
        }
        // До крыши — номер на единицу выше верхнего этажа (другие номера отвергает `references`).
        let reaches_roof = top.is_some_and(|t| vd.to_level == t + 1);
        match (reaches_roof, vd.roof_cap.is_some()) {
            (true, false) => s.fail("roof_cap", "пустота доходит до крыши: нужен вырез кровли"),
            (false, true) => s.fail("roof_cap", "пустота не доходит до крыши: выреза нет"),
            _ => {}
        }
    }
}

/// `to_level` выше `from_level`: пустоты и лестницы описываются снизу вверх.
fn upward(s: &mut Scope<'_>, from: u32, to: u32) {
    if to <= from {
        s.fail(
            "to_level",
            format!("этаж {to} должен быть выше from_level {from}"),
        );
    }
}

fn storeys(b: &BuildingFile, file: &str, skin: f32, v: &mut Validator) {
    for (i, st) in b.levels.iter().enumerate() {
        let mut s = v.scope(&format!("{file}: levels[{i}]"));
        s.positive("height", st.height);
        if let Some(fp) = &st.footprint {
            rect(&mut s, "footprint", fp);
            if !inside(fp, &b.footprint, skin) {
                s.fail("footprint", "пятно этажа выходит за пятно здания");
            }
        }
        let Some(prev) = i.checked_sub(1).map(|j| &b.levels[j]) else {
            continue;
        };
        if st.index <= prev.index {
            s.fail(
                "index",
                format!("этажи по возрастанию: {} после {}", st.index, prev.index),
            );
        }
        let prev_top = prev.elevation + prev.height;
        if st.elevation + skin < prev_top {
            s.fail(
                "elevation",
                format!(
                    "этаж {} начинается на {}, ниже верха этажа {} ({prev_top})",
                    st.index, st.elevation, prev.index
                ),
            );
        }
    }
}

fn entrance(s: &mut Scope<'_>, e: &Entrance, st: &Storey, plan: &Rect, skin: f32) {
    s.positive("size[0]", e.size[0]);
    s.positive("size[1]", e.size[1]);
    if !on_face(plan, e.side, e.base, e.size[0], skin) {
        s.fail(
            "base",
            format!(
                "вход {:?} не лежит на стороне {} пятна своего этажа",
                e.base,
                side_name(e.side)
            ),
        );
    }
    let (floor, ceiling) = (st.elevation, st.elevation + st.height);
    let wall = !matches!(e.side, Side::Top | Side::Bottom);
    let top = if wall {
        e.base[1] + e.size[1]
    } else {
        e.base[1]
    };
    if e.base[1] < floor - skin || top > ceiling + skin {
        s.fail(
            "base",
            format!(
                "проём {}…{} не умещается в этаж {} ({floor}…{ceiling})",
                e.base[1], top, st.index
            ),
        );
    }
    let is_balcony = e.kind == EntranceKind::Balcony;
    match (is_balcony, e.depth) {
        (true, None) => s.fail("depth", "у балкона нужна глубина плиты"),
        (false, Some(_)) => s.fail("depth", "глубина бывает только у балкона"),
        (true, Some(d)) => s.positive("depth", d),
        (false, None) => {}
    }
}

/// Вход с серединой `base` и шириной `width` лежит на стороне `side` пятна `plan`.
fn on_face(plan: &Rect, side: Side, base: Point, width: f32, skin: f32) -> bool {
    let [x, _, z] = base;
    let half = width * 0.5;
    let along = |v: f32, axis: usize| {
        v - half >= plan.min[axis] - skin && v + half <= plan.max[axis] + skin
    };
    let near = |v: f32, edge: f32| (v - edge).abs() <= skin;
    let within = |v: f32, axis: usize| v >= plan.min[axis] - skin && v <= plan.max[axis] + skin;
    match side {
        Side::North => near(z, plan.min[1]) && along(x, 0),
        Side::South => near(z, plan.max[1]) && along(x, 0),
        Side::West => near(x, plan.min[0]) && along(z, 1),
        Side::East => near(x, plan.max[0]) && along(z, 1),
        Side::Top | Side::Bottom => within(x, 0) && within(z, 1),
    }
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::North => "north",
        Side::South => "south",
        Side::East => "east",
        Side::West => "west",
        Side::Top => "top",
        Side::Bottom => "bottom",
    }
}
