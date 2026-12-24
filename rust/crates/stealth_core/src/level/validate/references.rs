//! Ссылки: каждая ссылка ведёт на существующую сущность нужного вида, и связи согласованы.

use std::collections::HashSet;

use super::index::Index;
use super::{at, building_file};
use crate::config::{GameTuning, Scope, Validator};
use crate::level::schema::{
    BuildingFile, EntranceKind, Guard, GuardKind, KeyHolder, Ladder, OutdoorFile, PickupKind,
    PlacementFile, RawLevel, Refuge, RoofKind, ZoneKind,
};

/// Ключей на уровень не больше: у запертой двери свой слой навигации на ключ, слоёв 32, один из
/// них общий. Это предел движка, а не число геймплея.
pub const MAX_KEYS: usize = 31;

pub(super) fn check(raw: &RawLevel, ix: &Index<'_>, tuning: &GameTuning, v: &mut Validator) {
    for b in &raw.buildings {
        building(b, ix, v);
    }
    outdoor(&raw.outdoor, ix, v);
    for (i, l) in raw.lights.lights.iter().enumerate() {
        let mut s = v.scope(&at("lights.toml", "lights", i, &l.id));
        one_place(&mut s, ("in_zone", &l.in_zone), ("in_room", &l.in_room), ix);
        if tuning.lamp(&l.preset).is_err() {
            missing(&mut s, "preset", "пресета лампы", &l.preset);
        }
    }
    placement(&raw.placement, ix, tuning, v);
}

/// Сообщение «нет такой сущности».
fn missing(s: &mut Scope<'_>, field: &str, what: &str, id: &str) {
    s.fail(field, format!("нет {what} «{id}»"));
}

/// Ровно одно из двух мест (зона улицы или комната здания), и оно существует.
fn one_place(
    s: &mut Scope<'_>,
    zone: (&str, &Option<String>),
    room: (&str, &Option<String>),
    ix: &Index<'_>,
) {
    match (zone.1, room.1) {
        (Some(z), None) => {
            if !ix.zones.contains_key(z.as_str()) {
                missing(s, zone.0, "зоны", z);
            }
        }
        (None, Some(r)) => {
            if !ix.rooms.contains_key(r.as_str()) {
                missing(s, room.0, "комнаты", r);
            }
        }
        _ => s.fail(
            zone.0,
            format!("нужно ровно одно из `{}` и `{}`", zone.0, room.0),
        ),
    }
}

// ---------------------------------------------------------------------------------------------
// Здания
// ---------------------------------------------------------------------------------------------

fn building(b: &BuildingFile, ix: &Index<'_>, v: &mut Validator) {
    let file = building_file(&b.id);
    let storeys: HashSet<u32> = b.levels.iter().map(|l| l.index).collect();
    let top = b.levels.iter().map(|l| l.index).max();
    let has = |n: u32| storeys.contains(&n);
    let no_storey = |s: &mut Scope<'_>, field: &str, n: u32| {
        s.fail(field, format!("у здания «{}» нет этажа {n}", b.id));
    };
    for (i, e) in b.entrances.iter().enumerate() {
        let mut s = v.scope(&at(&file, "entrances", i, &e.id));
        if !has(e.level) {
            no_storey(&mut s, "level", e.level);
        }
        if !own(ix.rooms.get(e.leads_to.as_str()).map(|x| x.0), b) {
            s.fail(
                "leads_to",
                format!("нет комнаты «{}» в здании «{}»", e.leads_to, b.id),
            );
        }
        match &e.door {
            Some(d) if !own(ix.doors.get(d.as_str()).map(|x| x.0), b) => {
                s.fail("door", format!("нет двери «{d}» в здании «{}»", b.id));
            }
            None if matches!(e.kind, EntranceKind::Door | EntranceKind::Balcony) => {
                s.fail("door", "у входа door и balcony нужна дверь из [[doors]]");
            }
            _ => {}
        }
    }
    for (i, d) in b.doors.iter().enumerate() {
        let mut s = v.scope(&at(&file, "doors", i, &d.id));
        let Some(k) = &d.key else { continue };
        match ix.keys.get(k.as_str()) {
            None => missing(&mut s, "key", "ключа", k),
            Some(key) if !key.opens.contains(&d.id) => s.fail(
                "key",
                format!("ключ «{k}» не открывает эту дверь: её нет в его `opens`"),
            ),
            Some(_) => {}
        }
    }
    for (i, r) in b.rooms.iter().enumerate() {
        if !has(r.level) {
            no_storey(
                &mut v.scope(&at(&file, "rooms", i, &r.id)),
                "level",
                r.level,
            );
        }
    }
    for (i, st) in b.stairs.iter().enumerate() {
        let mut s = v.scope(&at(&file, "stairs", i, &st.id));
        for (field, n) in [("from_level", st.from_level), ("to_level", st.to_level)] {
            if !has(n) {
                no_storey(&mut s, field, n);
            }
        }
    }
    // Пустота может доходить до крыши: номер на единицу выше верхнего этажа.
    let roof = top.map(|t| t + 1);
    for (i, vd) in b.voids.iter().enumerate() {
        let mut s = v.scope(&at(&file, "voids", i, &vd.id));
        if !has(vd.from_level) {
            no_storey(&mut s, "from_level", vd.from_level);
        }
        if !has(vd.to_level) && Some(vd.to_level) != roof {
            no_storey(&mut s, "to_level", vd.to_level);
        }
    }
    for (i, l) in b.ladders.iter().enumerate() {
        ladder(&mut v.scope(&at(&file, "ladders", i, &l.id)), l, ix);
    }
    dormers(b, &file, top, ix, v);
}

/// Сущность принадлежит зданию `b`.
fn own(owner: Option<&BuildingFile>, b: &BuildingFile) -> bool {
    owner.is_some_and(|o| o.id == b.id)
}

fn ladder(s: &mut Scope<'_>, l: &Ladder, ix: &Index<'_>) {
    for w in &l.landings {
        match ix.entrances.get(w.as_str()) {
            None => missing(s, "landings", "входа", w),
            Some((_, e)) if e.kind != EntranceKind::Window => {
                s.fail(
                    "landings",
                    format!("вход «{w}» не окно: площадки только у окон"),
                );
            }
            Some(_) => {}
        }
    }
}

fn dormers(b: &BuildingFile, file: &str, top: Option<u32>, ix: &Index<'_>, v: &mut Validator) {
    for (i, d) in b.dormers.iter().enumerate() {
        let mut s = v.scope(&at(file, "dormers", i, &d.id));
        if b.roof.kind != RoofKind::Pitched {
            s.fail(
                "id",
                "люкарна бывает только на скатной крыше: нужно roof.kind = pitched",
            );
        }
        let entrance = ix
            .entrances
            .get(d.entrance.as_str())
            .filter(|x| own(Some(x.0), b));
        let Some((_, e)) = entrance else {
            s.fail(
                "entrance",
                format!("нет входа «{}» в здании «{}»", d.entrance, b.id),
            );
            continue;
        };
        if e.kind != EntranceKind::Window {
            s.fail("entrance", format!("вход «{}» не окно", d.entrance));
        }
        if Some(e.level) != top {
            s.fail(
                "entrance",
                format!(
                    "вход «{}» на этаже {}, а люкарна — только у верхнего этажа",
                    d.entrance, e.level
                ),
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Улица
// ---------------------------------------------------------------------------------------------

fn outdoor(o: &OutdoorFile, ix: &Index<'_>, v: &mut Validator) {
    for (i, l) in o.ladders.iter().enumerate() {
        ladder(
            &mut v.scope(&at("outdoor.toml", "ladders", i, &l.id)),
            l,
            ix,
        );
    }
    for (i, h) in o.hatches.iter().enumerate() {
        let mut s = v.scope(&at("outdoor.toml", "hatches", i, &h.id));
        let to = h.leads_to.as_str();
        if !ix.rooms.contains_key(to) && !ix.zones.contains_key(to) {
            missing(&mut s, "leads_to", "комнаты или зоны", to);
        }
        if let Some(k) = &h.locked
            && !ix.keys.contains_key(k.as_str())
        {
            missing(&mut s, "locked", "ключа", k);
        }
        let [x, _, z] = h.position;
        let on_ground = o.zones.iter().any(|zone| {
            matches!(zone.kind, ZoneKind::Street | ZoneKind::Yard)
                && (zone.rect.min[0]..=zone.rect.max[0]).contains(&x)
                && (zone.rect.min[1]..=zone.rect.max[1]).contains(&z)
        });
        if !on_ground {
            s.fail("position", "люк должен лежать в зоне вида street или yard");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Расстановка
// ---------------------------------------------------------------------------------------------

const PF: &str = "placement.toml";

fn placement(p: &PlacementFile, ix: &Index<'_>, tuning: &GameTuning, v: &mut Validator) {
    let archetypes = &tuning.guards.archetypes;
    for (i, g) in p.guards.iter().enumerate() {
        let mut s = v.scope(&at(PF, "guards", i, &g.id));
        if !archetypes.contains_key(&g.archetype) {
            missing(&mut s, "archetype", "архетипа в guards.toml", &g.archetype);
        }
        one_place(&mut s, ("zone", &g.zone), ("room", &g.room), ix);
        guard(&mut s, g, ix);
    }
    for (i, b) in p.bells.iter().enumerate() {
        let mut s = v.scope(&at(PF, "bells", i, &b.id));
        for z in &b.runner_zones {
            if !ix.zones.contains_key(z.as_str()) {
                missing(&mut s, "runner_zones", "зоны", z);
            }
        }
        for (j, r) in b.reinforcements.iter().enumerate() {
            if !archetypes.contains_key(&r.archetype) {
                let field = format!("reinforcements[{j}].archetype");
                missing(&mut s, &field, "архетипа в guards.toml", &r.archetype);
            }
        }
    }
    for (i, sp) in p.search_points.iter().enumerate() {
        let mut s = v.scope(&at(PF, "search_points", i, &sp.id));
        one_place(&mut s, ("zone", &sp.zone), ("room", &sp.room), ix);
    }
    for (i, c) in p.conversations.iter().enumerate() {
        let mut s = v.scope(&at(PF, "conversations", i, &c.id));
        for g in &c.speakers {
            if !ix.guards.contains_key(g.as_str()) {
                missing(&mut s, "speakers", "охранника", g);
            }
        }
    }
    for (i, safe) in p.safes.iter().enumerate() {
        if !ix.rooms.contains_key(safe.room.as_str()) {
            let mut s = v.scope(&at(PF, "safes", i, &safe.id));
            missing(&mut s, "room", "комнаты", &safe.room);
        }
    }
    for (i, r) in p.refuges.iter().enumerate() {
        refuge(&mut v.scope(&at(PF, "refuges", i, &r.id)), r, ix);
    }
    for (i, m) in p.masking_sources.iter().enumerate() {
        if !tuning.noise.masking.contains_key(&m.profile) {
            let mut s = v.scope(&at(PF, "masking_sources", i, &m.id));
            missing(
                &mut s,
                "profile",
                "профиля маскировки в noise.toml [masking]",
                &m.profile,
            );
        }
    }
    pickups(p, ix, v);
    keys(p, ix, v);
}

fn guard(s: &mut Scope<'_>, g: &Guard, ix: &Index<'_>) {
    match (g.kind, g.points.len()) {
        (GuardKind::Post, 1) => {}
        (GuardKind::Post, n) => s.fail("points", format!("у поста одна точка, сейчас {n}")),
        (GuardKind::Patrol, n) if n < 2 => {
            s.fail(
                "points",
                format!("у маршрута не меньше двух точек, сейчас {n}"),
            );
        }
        (GuardKind::Patrol, _) => {}
    }
    if let Some(k) = &g.carries_key
        && !ix.keys.contains_key(k.as_str())
    {
        missing(s, "carries_key", "ключа", k);
    }
    for c in &g.conversations {
        match ix.conversations.get(c.as_str()) {
            None => missing(s, "conversations", "разговора", c),
            Some(conv) if !conv.speakers.contains(&g.id) => s.fail(
                "conversations",
                format!("охранника нет среди speakers разговора «{c}»"),
            ),
            Some(_) => {}
        }
    }
    if let Some(r) = &g.refuge
        && !ix.refuges.contains_key(r.as_str())
    {
        missing(s, "refuge", "укрытия", r);
    }
    // Молча пропадающих полей нет: задачу при тревоге мозг охраны пока не исполняет.
    if g.on_alarm.is_some() {
        s.fail(
            "on_alarm",
            "задача при тревоге ещё не исполняется охраной: уберите поле",
        );
    }
}

fn pickups(p: &PlacementFile, ix: &Index<'_>, v: &mut Validator) {
    for (i, item) in p.pickups.iter().enumerate() {
        let mut s = v.scope(&at(PF, "pickups", i, &item.id));
        let is_note = item.kind == PickupKind::Note;
        match (is_note, &item.note_key) {
            (true, None) => s.fail("note_key", "у записки нужен ключ текста"),
            (false, Some(_)) => s.fail("note_key", "ключ текста бывает только у записки"),
            _ => {}
        }
        if let Some(g) = &item.for_guard {
            if item.kind != PickupKind::Throwable {
                s.fail("for_guard", "пост для броска бывает только у throwable");
            }
            if !ix.guards.contains_key(g.as_str()) {
                missing(&mut s, "for_guard", "охранника", g);
            }
        }
    }
}

fn keys(p: &PlacementFile, ix: &Index<'_>, v: &mut Validator) {
    if p.keys.len() > MAX_KEYS {
        v.scope(PF).fail(
            "keys",
            format!(
                "ключей {}, а слоёв навигации под ключи не больше {MAX_KEYS}",
                p.keys.len()
            ),
        );
    }
    for (i, k) in p.keys.iter().enumerate() {
        let mut s = v.scope(&at(PF, "keys", i, &k.id));
        match &k.holder {
            KeyHolder::Guard(g) if !ix.guards.contains_key(g.as_str()) => {
                missing(&mut s, "holder", "охранника", g);
            }
            KeyHolder::Place(place) => match ix.pickups.get(place.as_str()) {
                None => missing(&mut s, "holder", "предмета", place),
                Some(item) if item.kind != PickupKind::Key => s.fail(
                    "holder",
                    format!("место ключа «{place}» — предмет не вида key"),
                ),
                Some(_) => {}
            },
            KeyHolder::Guard(_) => {}
        }
        for d in &k.opens {
            match ix.doors.get(d.as_str()) {
                None => missing(&mut s, "opens", "двери", d),
                Some((_, door)) if door.key.as_deref() != Some(k.id.as_str()) => {
                    s.fail("opens", format!("у двери «{d}» key не «{}»", k.id))
                }
                Some(_) => {}
            }
        }
    }
}

/// Укрытие: комната, дверь и входы существуют и все из здания комнаты.
fn refuge(s: &mut Scope<'_>, r: &Refuge, ix: &Index<'_>) {
    let home = ix.rooms.get(r.room.as_str()).map(|(b, _)| b.id.as_str());
    if home.is_none() {
        missing(s, "room", "комнаты", &r.room);
    }
    let mut same =
        |field: &str, what: &str, id: &str, owner: Option<&BuildingFile>| match (owner, home) {
            (None, _) => missing(s, field, what, id),
            (Some(b), Some(h)) if b.id != h => s.fail(
                field,
                format!("«{id}» из здания «{}», а комната укрытия — из «{h}»", b.id),
            ),
            _ => {}
        };
    same(
        "door",
        "двери",
        &r.door,
        ix.doors.get(r.door.as_str()).map(|x| x.0),
    );
    for e in &r.entrances {
        same(
            "entrances",
            "входа",
            e,
            ix.entrances.get(e.as_str()).map(|x| x.0),
        );
    }
}
