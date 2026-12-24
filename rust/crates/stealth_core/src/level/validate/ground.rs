//! Земля и уличные лестницы («Кто строит землю», `outdoor.toml [[stairs]]`): нижняя
//! отметка уровня ниже всех полов зон, низа плит и дна всей воды, толщина плиты есть ровно у
//! `slab`, ступени и пандусы проходимы по правилам игрока. Числа — только из `GameTuning`.
//! Сравнения записаны как `!(конечно && a < b)`: NaN в любой отметке даёт ошибку, а не пропуск.

use super::{at, building_file};
use crate::config::{GameTuning, Scope, Validator};
use crate::level::schema::{RawLevel, StreetStair, StreetStairKind, ZoneSupport};

pub(super) fn check(raw: &RawLevel, tuning: &GameTuning, v: &mut Validator) {
    base_y(raw, v);
    let of = "outdoor.toml";
    for (i, z) in raw.outdoor.zones.iter().enumerate() {
        let mut s = v.scope(&at(of, "zones", i, &z.id));
        match (z.support, z.slab_thickness) {
            (ZoneSupport::Slab, None) => s.fail("slab_thickness", "у плиты нужна толщина"),
            (ZoneSupport::Slab, Some(t)) => s.positive("slab_thickness", t),
            (ZoneSupport::Solid | ZoneSupport::None, Some(_)) => {
                s.fail(
                    "slab_thickness",
                    "толщина бывает только у support = \"slab\"",
                );
            }
            (ZoneSupport::Solid | ZoneSupport::None, None) => {}
        }
    }
    for (i, st) in raw.outdoor.stairs.iter().enumerate() {
        stair(&mut v.scope(&at(of, "stairs", i, &st.id)), st, tuning);
    }
}

/// `base_y` строго ниже пола каждой зоны, низа каждой плиты и дна каждой воды (улицы и зданий).
fn base_y(raw: &RawLevel, v: &mut Validator) {
    let base = raw.level.base_y;
    let zones = raw
        .outdoor
        .zones
        .iter()
        .map(|z| (format!("зоны «{}»", z.id), z.elevation));
    let slabs = raw.outdoor.zones.iter().filter_map(|z| match z.support {
        ZoneSupport::Slab => z
            .slab_thickness
            .map(|t| (format!("низа плиты зоны «{}»", z.id), z.elevation - t)),
        ZoneSupport::Solid | ZoneSupport::None => None,
    });
    let outdoor_water = raw
        .outdoor
        .water
        .iter()
        .map(|w| ("outdoor.toml".to_owned(), w));
    let building_water = raw
        .buildings
        .iter()
        .flat_map(|b| b.water.iter().map(move |w| (building_file(&b.id), w)));
    let water = outdoor_water.chain(building_water).map(|(file, w)| {
        (
            format!("дна воды «{}» ({file})", w.id),
            w.surface_y - w.depth,
        )
    });
    let mut s = v.scope("level.toml");
    if !base.is_finite() {
        s.fail(
            "base_y",
            format!("должно быть конечным числом, сейчас {base}"),
        );
        return;
    }
    for (what, y) in zones.chain(slabs).chain(water) {
        if !(y.is_finite() && base < y) {
            s.fail(
                "base_y",
                format!("нижняя отметка {base} должна быть ниже {what} ({y})"),
            );
        }
    }
}

/// Лестница идёт вверх, ширина положительна; подъём ступени и уклон пандуса — в пределах игрока.
fn stair(s: &mut Scope<'_>, st: &StreetStair, tuning: &GameTuning) {
    s.positive("width", st.width);
    let rise = st.top[1] - st.bottom[1];
    if !(rise.is_finite() && rise > 0.0) {
        s.fail(
            "top",
            format!("верх {} должен быть выше низа {}", st.top[1], st.bottom[1]),
        );
        return;
    }
    let run = (st.top[0] - st.bottom[0]).hypot(st.top[2] - st.bottom[2]);
    match (st.kind, st.step_count) {
        (StreetStairKind::Steps, None) => s.fail("step_count", "у ступеней нужно их число"),
        (StreetStairKind::Steps, Some(0)) => s.fail("step_count", "ступеней должно быть ≥ 1"),
        (StreetStairKind::Steps, Some(n)) => steps(s, rise, run, n, tuning),
        (StreetStairKind::Ramp, Some(_)) => {
            s.fail(
                "step_count",
                "число ступеней бывает только у kind = \"steps\"",
            );
        }
        (StreetStairKind::Ramp, None) => ramp(s, rise, run, tuning),
    }
}

/// Подъём одной ступени не выше `player.steps.max_height` с допуском `abilities.ledge.surface_skin`
/// (как подоконник окна), площадка не мельче `min_depth`. Площадку задают концы лестницы, поэтому
/// её ошибка — на поле `top`.
fn steps(s: &mut Scope<'_>, rise: f32, run: f32, count: u32, tuning: &GameTuning) {
    let limits = &tuning.player.steps;
    let skin = tuning.abilities.ledge.surface_skin;
    let n = count as f32;
    let step_rise = rise / n;
    if !(step_rise.is_finite() && step_rise <= limits.max_height + skin) {
        s.fail(
            "step_count",
            format!(
                "подъём ступени {step_rise:.3} выше предельной ступени игрока {} \
                 (player.steps.max_height)",
                limits.max_height
            ),
        );
    }
    let step_depth = run / n;
    if !(step_depth.is_finite() && step_depth >= limits.min_depth) {
        s.fail(
            "top",
            format!(
                "площадка ступени {step_depth:.3} мельче {} (player.steps.min_depth)",
                limits.min_depth
            ),
        );
    }
}

/// Пандус — пол: его нормаль смотрит вверх не меньше `abilities.ledge.floor_min_normal_y` (та же
/// граница пола, что у движка и ядра).
fn ramp(s: &mut Scope<'_>, rise: f32, run: f32, tuning: &GameTuning) {
    let min_normal_y = tuning.abilities.ledge.floor_min_normal_y;
    let normal_y = run / run.hypot(rise);
    if !normal_y.is_finite() || normal_y < min_normal_y {
        s.fail(
            "top",
            format!(
                "пандус круче предела пола: нормаль вверх {normal_y:.3} < {min_normal_y} \
                 (abilities.ledge.floor_min_normal_y)"
            ),
        );
    }
}
