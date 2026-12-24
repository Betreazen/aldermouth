//! Проверка данных уровня («Проверка в ядре»): ссылки, геометрия, земля и уличные
//! лестницы, правила игрока из настроек, вода. Все ошибки собираются одним списком с путём до поля:
//! `buildings/warehouse.toml: entrances[0] "warehouse.v1".door: нет двери «warehouse.d9» …`.

mod challenge;
mod geometry;
mod ground;
mod index;
mod mission;
mod player;
mod points;
mod references;
mod water;

use super::schema::{BlockKind, RawLevel};
use crate::config::{GameTuning, Validator};
use crate::error::ConfigResult;

pub use mission::EXTRACTION_AREA;
pub use references::MAX_KEYS;

/// Проверяет ссылки, геометрию, землю, правила игрока и воду. Ошибки — списком с путём до поля.
pub fn validate(raw: &RawLevel, tuning: &GameTuning) -> ConfigResult<()> {
    let mut v = Validator::default();
    let index = index::Index::build(raw, &mut v);
    references::check(raw, &index, tuning, &mut v);
    mission::check(raw, &index, &mut v);
    challenge::check(raw, &index, &mut v);
    geometry::check(&raw.buildings, tuning, &mut v);
    points::check(raw, &mut v);
    player::check(raw, tuning, &mut v);
    water::check(raw, tuning, &mut v);
    ground::check(raw, tuning, &mut v);
    checks(raw, &mut v);
    block_materials(raw, &mut v);
    metrics(raw, &mut v);
    v.finish()
}

/// Метрики (`metrics.toml`) от `m1` до этой включительно (`m25` — кадры).
const LAST_METRIC: u32 = 25;

/// Параметры изовистов и порогов метрик положительны, коридоры — известных метрик без повторов,
/// `min ≤ max`.
fn metrics(raw: &RawLevel, v: &mut Validator) {
    let m = &raw.metrics;
    let mut s = v.scope("metrics.toml");
    s.positive("isovist_step", m.isovist_step);
    s.positive("isovist_range", m.isovist_range);
    s.angle("isovist_fov_deg", m.isovist_fov_deg, 360.0);
    if m.probe_points == 0 {
        s.fail("probe_points", "должно быть ≥ 1");
    }
    let p = &m.params;
    let mut sp = v.scope("metrics.toml: params");
    sp.positive("above_street", p.above_street);
    sp.positive("same_height", p.same_height);
    sp.positive("cover_reach", p.cover_reach);
    sp.positive("roof_gap_near", p.roof_gap_near);
    sp.less(
        ("roof_gap_near", p.roof_gap_near),
        ("roof_gap_far", p.roof_gap_far),
    );
    sp.positive("ambush_reach", p.ambush_reach);
    sp.positive("ambush_height[0]", p.ambush_height[0]);
    sp.positive("ambush_height[1]", p.ambush_height[1]);
    sp.less(
        ("ambush_height[0]", p.ambush_height[0]),
        ("ambush_height[1]", p.ambush_height[1]),
    );
    let mut seen = std::collections::HashSet::new();
    for (i, c) in m.corridors.iter().enumerate() {
        let mut s = v.scope(&format!("metrics.toml: corridors[{i}] \"{}\"", c.metric));
        let known = c
            .metric
            .strip_prefix('m')
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|n| (1..=LAST_METRIC).contains(&n) && format!("m{n}") == c.metric);
        if !known {
            s.fail(
                "metric",
                format!("нет метрики «{}» (m1…m{LAST_METRIC})", c.metric),
            );
        }
        if !seen.insert(c.metric.as_str()) {
            s.fail(
                "metric",
                format!("коридор метрики «{}» повторяется", c.metric),
            );
        }
        if !(c.min.is_finite() && c.max.is_finite() && c.min <= c.max) {
            s.fail(
                "max",
                format!("нужно min ≤ max, сейчас {} и {}", c.min, c.max),
            );
        }
    }
    for (i, point) in m.perf_points.iter().enumerate() {
        let mut s = v.scope(&at("metrics.toml", "perf_points", i, &point.id));
        if !point.yaw_deg.is_finite() {
            s.fail("yaw_deg", "должно быть числом");
        }
        if !(point.pitch_deg.is_finite() && (-90.0..=90.0).contains(&point.pitch_deg)) {
            s.fail(
                "pitch_deg",
                format!(
                    "наклон должен быть в [−90, 90]°, сейчас {}",
                    point.pitch_deg
                ),
            );
        }
    }
}

/// Допуски проверок уровня положительны.
fn checks(raw: &RawLevel, v: &mut Validator) {
    let c = &raw.metrics.checks;
    let mut s = v.scope("metrics.toml: checks");
    s.positive("navmesh_distance", c.navmesh_distance);
    s.positive("floor_height", c.floor_height);
    s.positive("route_reach", c.route_reach);
    s.positive("jamb_probe", c.jamb_probe);
    for (field, n) in [
        ("nav_ready_frames", c.nav_ready_frames),
        ("hang_samples", c.hang_samples),
        ("blink_aim_steps", c.blink_aim_steps),
    ] {
        if n == 0 {
            s.fail(field, "должно быть ≥ 1");
        }
    }
    if c.sample_fractions.is_empty() {
        s.fail("sample_fractions", "нужна хотя бы одна доля");
    }
    for (i, f) in c.sample_fractions.iter().enumerate() {
        if !(f.is_finite() && *f > 0.0 && *f < 1.0) {
            s.fail(
                &format!("sample_fractions[{i}]"),
                format!("доля должна быть в (0, 1), сейчас {f}"),
            );
        }
    }
}

/// Путь до записи списка: `buildings/warehouse.toml: entrances[0] "warehouse.v1"`.
fn at(file: &str, list: &str, i: usize, id: &str) -> String {
    format!("{file}: {list}[{i}] \"{id}\"")
}

/// Файл здания по его id.
fn building_file(id: &str) -> String {
    format!("buildings/{id}.toml")
}

/// Имена материалов-заготовок `level.toml [block_materials]` — имена файлов без путей: строчные
/// латинские буквы, цифры и `_` (как id уровня). Есть ли сам файл, проверяет Godot-сторона.
fn block_materials(raw: &RawLevel, v: &mut Validator) {
    let mut s = v.scope("level.toml: block_materials");
    for (kind, name) in &raw.level.block_materials {
        let plain = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !plain {
            s.fail(
                &kind_name(*kind),
                format!("имя материала «{name}» — строчные латинские буквы, цифры и _"),
            );
        }
    }
}

/// Имя типа блока, как в данных (`water_bed`).
fn kind_name(kind: BlockKind) -> String {
    toml::Value::try_from(kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{kind:?}"))
}
