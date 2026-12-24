//! Запросы к данным уровня: где стоит агент и по какой поверхности он идёт.
//!
//! Поиск — линейный проход: комнат, зон и блоков на уровне порядка сотни. Индекс вводится, только
//! если замер покажет, что проход дорог. По высоте точка может быть ниже пола на допуск `skin`
//! (`abilities.ledge.surface_skin`): ступни физического тела не всегда ровно на полу.

use glam::Vec3;

use super::LevelData;
use super::schema::{Block, BuildingFile, Rect, Room, Surface, Zone};

/// Комната, в которой находится точка.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomRef<'a> {
    /// Id здания.
    pub building: &'a str,
    /// Номер этажа комнаты.
    pub level: u32,
    /// Id комнаты.
    pub room: &'a str,
}

impl LevelData {
    /// Комната с наибольшим `floor_y` не выше точки, чей прямоугольник содержит точку на плане, а
    /// потолок выше точки. Потолок комнаты — верх её этажа; в пустоте, идущей с этажа комнаты, —
    /// верх пустоты. Комнаты этажей, чей пол вырезан пустотой в этом месте, не считаются. Границы
    /// прямоугольников включительно: у соседних комнат с одним `floor_y` побеждает первая в файле.
    pub fn room_at(&self, p: Vec3) -> Option<RoomRef<'_>> {
        let mut best: Option<(&BuildingFile, &Room)> = None;
        for b in &self.raw.buildings {
            for r in &b.rooms {
                let fits = contains(&r.rect, p)
                    && r.floor_y <= p.y + self.skin
                    && p.y < ceiling(b, r, p)
                    && !floor_cut(b, r, p)
                    && best.is_none_or(|(_, x)| r.floor_y > x.floor_y);
                if fits {
                    best = Some((b, r));
                }
            }
        }
        best.map(|(b, r)| RoomRef {
            building: &b.id,
            level: r.level,
            room: &r.id,
        })
    }

    /// Поверхность под точкой: комната, иначе вода, в которой стоит точка, иначе самая высокая
    /// опора не выше точки — блок или зона. `None` — точка вне всех зон.
    pub fn surface_at(&self, p: Vec3) -> Option<Surface> {
        if let Some(r) = self.room_at(p) {
            return self.room(r).map(|room| room.surface);
        }
        if self.in_water(p) {
            return Some(Surface::Water);
        }
        let block = self
            .blocks()
            .filter(|b| under(b, p, self.skin))
            .map(|b| (b.max[1], b.surface));
        let zone = self.zone_at(p).map(|z| (z.elevation, z.surface));
        block
            .chain(zone)
            .reduce(|a, b| if b.0 > a.0 { b } else { a })
            .map(|(_, surface)| surface)
    }

    /// Зона с наибольшей высотой пола не выше точки, чей прямоугольник содержит точку на плане.
    pub fn zone_at(&self, p: Vec3) -> Option<&Zone> {
        self.raw
            .outdoor
            .zones
            .iter()
            .filter(|z| contains(&z.rect, p) && z.elevation <= p.y + self.skin)
            .reduce(|a, b| if b.elevation > a.elevation { b } else { a })
    }

    fn room(&self, r: RoomRef<'_>) -> Option<&Room> {
        self.raw
            .buildings
            .iter()
            .find(|b| b.id == r.building)?
            .rooms
            .iter()
            .find(|x| x.id == r.room)
    }

    /// Все блоки: уличные и зданий.
    fn blocks(&self) -> impl Iterator<Item = &Block> {
        let buildings = self.raw.buildings.iter().flat_map(|b| &b.blocks);
        self.raw.outdoor.blocks.iter().chain(buildings)
    }

    /// Точка в толще воды (от дна до поверхности).
    fn in_water(&self, p: Vec3) -> bool {
        let buildings = self.raw.buildings.iter().flat_map(|b| &b.water);
        self.raw.outdoor.water.iter().chain(buildings).any(|w| {
            contains(&w.rect, p)
                && p.y <= w.surface_y + self.skin
                && p.y >= w.surface_y - w.depth - self.skin
        })
    }
}

/// Прямоугольник содержит точку на плане (границы включительно).
fn contains(r: &Rect, p: Vec3) -> bool {
    (r.min[0]..=r.max[0]).contains(&p.x) && (r.min[1]..=r.max[1]).contains(&p.z)
}

/// Пол комнаты вырезан пустотой здания в точке: этаж комнаты выше `from_level` и не выше
/// `to_level`.
fn floor_cut(b: &BuildingFile, r: &Room, p: Vec3) -> bool {
    b.voids
        .iter()
        .any(|v| r.level > v.from_level && r.level <= v.to_level && contains(&v.rect, p))
}

/// Блок под точкой: точка над ним на плане, верх не выше точки.
fn under(b: &Block, p: Vec3, skin: f32) -> bool {
    (b.min[0]..=b.max[0]).contains(&p.x)
        && (b.min[2]..=b.max[2]).contains(&p.z)
        && b.max[1] <= p.y + skin
}

/// Верх этажа `index` здания; нет такого этажа — минус бесконечность.
fn storey_top(b: &BuildingFile, index: u32) -> f32 {
    b.levels
        .iter()
        .find(|l| l.index == index)
        .map_or(f32::NEG_INFINITY, |l| l.elevation + l.height)
}

/// Потолок комнаты в точке: верх её этажа, а в пустоте, идущей с этажа комнаты, — верх пустоты
/// (верх этажа `to_level`, чей пол вырезан; пустота до крыши — до верха верхнего этажа).
fn ceiling(b: &BuildingFile, r: &Room, p: Vec3) -> f32 {
    b.voids
        .iter()
        .filter(|v| v.from_level == r.level && contains(&v.rect, p))
        .map(|v| storey_top(b, v.to_level).max(storey_top(b, v.to_level.saturating_sub(1))))
        .fold(storey_top(b, r.level), f32::max)
}
