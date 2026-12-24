//! Указатель сущностей по id и проверка уникальности id в своём виде.

use std::collections::{HashMap, HashSet};

use super::{at, building_file};
use crate::config::Validator;
use crate::level::schema::{
    Bell, Block, BuildingFile, Checkpoint, Conversation, Door, Dormer, Entrance, Guard, Hazard,
    HideSpot, Key, Ladder, Light, MaskingSource, Objective, PerfPoint, Pickup, RawLevel, Refuge,
    Room, Route, Safe, SearchPoint, Stair, StreetHatch, StreetStair, Void, Water, Zone,
};

/// Сущности уровня по id. При повторе id в указатель идёт первая запись (сам повтор сообщает
/// `check_unique`).
pub(super) struct Index<'a> {
    pub zones: HashMap<&'a str, &'a Zone>,
    pub rooms: HashMap<&'a str, (&'a BuildingFile, &'a Room)>,
    pub entrances: HashMap<&'a str, (&'a BuildingFile, &'a Entrance)>,
    pub doors: HashMap<&'a str, (&'a BuildingFile, &'a Door)>,
    pub guards: HashMap<&'a str, &'a Guard>,
    pub keys: HashMap<&'a str, &'a Key>,
    pub pickups: HashMap<&'a str, &'a Pickup>,
    pub conversations: HashMap<&'a str, &'a Conversation>,
    pub refuges: HashMap<&'a str, &'a Refuge>,
}

impl<'a> Index<'a> {
    /// Строит указатель и проверяет: id уникален в своём виде, у сущностей здания id составной.
    pub fn build(raw: &'a RawLevel, v: &mut Validator) -> Self {
        let entries = entries(raw);
        check_unique(&entries, v);
        check_building_prefix(&entries, v);
        let p = &raw.placement;
        let mut index = Self {
            zones: by_id(&raw.outdoor.zones),
            rooms: HashMap::new(),
            entrances: HashMap::new(),
            doors: HashMap::new(),
            guards: by_id(&p.guards),
            keys: by_id(&p.keys),
            pickups: by_id(&p.pickups),
            conversations: by_id(&p.conversations),
            refuges: by_id(&p.refuges),
        };
        for b in &raw.buildings {
            for r in &b.rooms {
                index.rooms.entry(&r.id).or_insert((b, r));
            }
            for e in &b.entrances {
                index.entrances.entry(&e.id).or_insert((b, e));
            }
            for d in &b.doors {
                index.doors.entry(&d.id).or_insert((b, d));
            }
        }
        index
    }
}

/// Одна запись списка с id: где лежит и как называется.
struct Entry<'a> {
    file: String,
    /// Имя списка — он же вид сущности (`blocks` здания и улицы — один вид).
    list: &'static str,
    i: usize,
    id: &'a str,
    /// Здание, если запись из файла здания: тогда id начинается с `<здание>.`.
    building: Option<&'a str>,
}

/// Сущность с id.
trait HasId {
    fn id(&self) -> &str;
}

macro_rules! has_id {
    ($($t:ty),* $(,)?) => {$(
        impl HasId for $t {
            fn id(&self) -> &str {
                &self.id
            }
        }
    )*};
}

has_id!(
    Zone,
    Block,
    Water,
    Ladder,
    StreetHatch,
    StreetStair,
    Entrance,
    Door,
    Room,
    Void,
    Stair,
    Dormer,
    Light,
    Guard,
    Bell,
    SearchPoint,
    Conversation,
    Checkpoint,
    Pickup,
    Key,
    Safe,
    Refuge,
    Hazard,
    MaskingSource,
    HideSpot,
    Route,
    Objective,
    PerfPoint,
);

fn by_id<T: HasId>(items: &[T]) -> HashMap<&str, &T> {
    let mut map = HashMap::new();
    for item in items {
        map.entry(item.id()).or_insert(item);
    }
    map
}

/// Добавляет записи списка `items`.
fn add<'a, T: HasId>(
    out: &mut Vec<Entry<'a>>,
    file: &str,
    list: &'static str,
    items: &'a [T],
    building: Option<&'a str>,
) {
    for (i, item) in items.iter().enumerate() {
        out.push(Entry {
            file: file.to_owned(),
            list,
            i,
            id: item.id(),
            building,
        });
    }
}

/// Все записи с id во всех файлах уровня.
fn entries(raw: &RawLevel) -> Vec<Entry<'_>> {
    let mut out = Vec::new();
    let o = &raw.outdoor;
    let of = "outdoor.toml";
    add(&mut out, of, "zones", &o.zones, None);
    add(&mut out, of, "blocks", &o.blocks, None);
    add(&mut out, of, "water", &o.water, None);
    add(&mut out, of, "stairs", &o.stairs, None);
    add(&mut out, of, "ladders", &o.ladders, None);
    add(&mut out, of, "hatches", &o.hatches, None);
    for b in &raw.buildings {
        let f = building_file(&b.id);
        let me = Some(b.id.as_str());
        add(&mut out, &f, "entrances", &b.entrances, me);
        add(&mut out, &f, "doors", &b.doors, me);
        add(&mut out, &f, "rooms", &b.rooms, me);
        add(&mut out, &f, "voids", &b.voids, me);
        add(&mut out, &f, "stairs", &b.stairs, me);
        add(&mut out, &f, "ladders", &b.ladders, me);
        add(&mut out, &f, "blocks", &b.blocks, me);
        add(&mut out, &f, "water", &b.water, me);
        add(&mut out, &f, "dormers", &b.dormers, me);
    }
    add(&mut out, "lights.toml", "lights", &raw.lights.lights, None);
    let p = &raw.placement;
    let pf = "placement.toml";
    add(&mut out, pf, "guards", &p.guards, None);
    add(&mut out, pf, "bells", &p.bells, None);
    add(&mut out, pf, "search_points", &p.search_points, None);
    add(&mut out, pf, "conversations", &p.conversations, None);
    add(&mut out, pf, "checkpoints", &p.checkpoints, None);
    add(&mut out, pf, "pickups", &p.pickups, None);
    add(&mut out, pf, "keys", &p.keys, None);
    add(&mut out, pf, "safes", &p.safes, None);
    add(&mut out, pf, "refuges", &p.refuges, None);
    add(&mut out, pf, "hazards", &p.hazards, None);
    add(&mut out, pf, "masking_sources", &p.masking_sources, None);
    add(&mut out, pf, "hide_spots", &p.hide_spots, None);
    add(&mut out, "routes.toml", "routes", &raw.routes.routes, None);
    let mission = &raw.mission.objectives;
    add(&mut out, "mission.toml", "objectives", mission, None);
    let perf = &raw.metrics.perf_points;
    add(&mut out, "metrics.toml", "perf_points", perf, None);
    out
}

fn check_unique(entries: &[Entry<'_>], v: &mut Validator) {
    let mut seen: HashSet<(&str, &str)> = HashSet::new();
    for e in entries {
        if !seen.insert((e.list, e.id)) {
            v.scope(&at(&e.file, e.list, e.i, e.id))
                .fail("id", format!("повторяется id «{}» среди {}", e.id, e.list));
        }
    }
}

fn check_building_prefix(entries: &[Entry<'_>], v: &mut Validator) {
    for e in entries {
        let Some(building) = e.building else { continue };
        let local =
            e.id.strip_prefix(building)
                .and_then(|r| r.strip_prefix('.'));
        if local.is_none_or(str::is_empty) {
            v.scope(&at(&e.file, e.list, e.i, e.id)).fail(
                "id",
                format!("id сущности здания пишется «{building}.<местный>»"),
            );
        }
    }
}
