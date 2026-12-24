//! Земля и уличные лестницы («Кто строит землю», `outdoor.toml [[stairs]]`): нижняя
//! отметка уровня, опора зон, ступени и пандусы. Пределы — из поставляемых настроек.

use stealth_core::glam::Vec3;
use stealth_core::level::{LevelData, StreetStairKind, Zone, ZoneKind, ZoneSupport};

use crate::support::{assert_problem, assert_valid, copy_fixture, edit, minimal, tuning};

/// Лестница фикстуры `wall_steps`: 8 ступеней от (16, 0, 0) до (20, 4, 0).
fn wall_steps(raw: &mut stealth_core::level::RawLevel) -> &mut stealth_core::level::StreetStair {
    &mut raw.outdoor.stairs[0]
}

// ---------------------------------------------------------------------------------------------
// base_y
// ---------------------------------------------------------------------------------------------

#[test]
fn base_y_not_below_a_zone_floor_is_refused() {
    let mut raw = minimal();
    raw.level.base_y = 0.0;
    assert_problem(&raw, &["level.toml", "base_y", "зоны «street»"]);
}

#[test]
fn base_y_not_below_the_water_bottom_is_refused() {
    let mut raw = minimal();
    // Дно канала фикстуры — −1,0 − 1,5 = −2,5.
    raw.level.base_y = -2.5;
    assert_problem(&raw, &["level.toml", "base_y", "дна воды «canal»"]);
}

#[test]
fn base_y_just_below_the_water_bottom_passes() {
    let mut raw = minimal();
    raw.level.base_y = -2.51;
    assert_valid(&raw);
}

#[test]
fn missing_base_y_is_a_read_error() {
    let dir = copy_fixture("minimal");
    edit(&dir, "level.toml", |t| t.replace("base_y = -3.0\n", ""));
    let errors = match stealth_core::level::load_dir(&dir) {
        Err(stealth_core::ConfigError::Invalid(list)) => list,
        other => panic!("ожидалась ошибка разбора, а пришло: {other:?}"),
    };
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("level.toml: ") && e.contains("base_y")),
        "{errors:#?}"
    );
}

// ---------------------------------------------------------------------------------------------
// support и slab_thickness
// ---------------------------------------------------------------------------------------------

#[test]
fn missing_support_is_a_read_error() {
    let dir = copy_fixture("minimal");
    edit(&dir, "outdoor.toml", |t| {
        t.replacen("support = \"solid\"\n", "", 1)
    });
    let errors = match stealth_core::level::load_dir(&dir) {
        Err(stealth_core::ConfigError::Invalid(list)) => list,
        other => panic!("ожидалась ошибка разбора, а пришло: {other:?}"),
    };
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("outdoor.toml: ") && e.contains("support")),
        "{errors:#?}"
    );
}

#[test]
fn slab_without_thickness_is_refused() {
    let mut raw = minimal();
    raw.outdoor.zones[1].support = ZoneSupport::Slab;
    assert_problem(&raw, &["zones[1]", "wall_top", "slab_thickness"]);
}

#[test]
fn slab_thickness_must_be_positive() {
    for t in [0.0, -0.4] {
        let mut raw = minimal();
        raw.outdoor.zones[1].support = ZoneSupport::Slab;
        raw.outdoor.zones[1].slab_thickness = Some(t);
        assert_problem(&raw, &["zones[1]", "slab_thickness", "> 0"]);
    }
}

#[test]
fn solid_zone_with_thickness_is_refused() {
    let mut raw = minimal();
    raw.outdoor.zones[1].slab_thickness = Some(0.4);
    assert_problem(&raw, &["zones[1]", "slab_thickness", "slab"]);
}

#[test]
fn slab_with_thickness_passes() {
    let mut raw = minimal();
    raw.outdoor.zones[1].support = ZoneSupport::Slab;
    raw.outdoor.zones[1].slab_thickness = Some(0.4);
    assert_valid(&raw);
}

/// Зона `none` (пол строит здание или блок) читается из файла и проходит проверку.
#[test]
fn zone_with_no_support_loads() {
    let dir = copy_fixture("minimal");
    edit(&dir, "outdoor.toml", |t| {
        let from = "kind = \"wall\"\nsupport = \"solid\"";
        assert!(t.contains(from), "в фикстуре нет зоны стены");
        t.replacen(from, "kind = \"wall\"\nsupport = \"none\"", 1)
    });
    let data = LevelData::load(&dir, &tuning()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(data.raw().outdoor.zones[1].support, ZoneSupport::None);
}

#[test]
fn zone_with_no_support_and_thickness_is_refused() {
    let mut raw = minimal();
    raw.outdoor.zones[1].support = ZoneSupport::None;
    raw.outdoor.zones[1].slab_thickness = Some(0.4);
    assert_problem(&raw, &["zones[1]", "wall_top", "slab_thickness", "slab"]);
}

/// `zone_at` и `surface_at` отвечают по зоне `none` так же, как по любой другой.
#[test]
fn zone_with_no_support_answers_queries() {
    let mut raw = minimal();
    raw.outdoor.zones[1].support = ZoneSupport::None;
    raw.outdoor.zones[1].surface = stealth_core::level::Surface::Slate;
    let data = LevelData::from_raw(raw, &tuning()).unwrap_or_else(|e| panic!("{e}"));
    let top = Vec3::new(20.5, 4.0, 5.0);
    assert_eq!(data.zone_at(top).map(|z| z.id.as_str()), Some("wall_top"));
    assert_eq!(
        data.surface_at(top),
        Some(stealth_core::level::Surface::Slate)
    );
}

/// Терраса на 4,5 над аркадой на 0 — один и тот же прямоугольник; `zone_at` различает их по высоте.
#[test]
fn terrace_over_arcade_in_one_rect_is_told_apart_by_height() {
    let mut raw = minimal();
    let rect = stealth_core::level::Rect {
        min: [-10.0, -20.0],
        max: [10.0, -16.0],
    };
    let zone = |id: &str, elevation, support, slab_thickness| Zone {
        id: id.to_owned(),
        rect,
        elevation,
        surface: stealth_core::level::Surface::Stone,
        kind: ZoneKind::Yard,
        support,
        slab_thickness,
    };
    // Аркада и улица фикстуры на одной высоте 0: при равной высоте побеждает первая в файле, поэтому
    // аркада и терраса идут перед улицей.
    let terrace = zone("terrace", 4.5, ZoneSupport::Slab, Some(0.4));
    let arcade = zone("arcade", 0.0, ZoneSupport::Solid, None);
    raw.outdoor.zones.splice(0..0, [terrace, arcade]);
    let data = LevelData::from_raw(raw, &tuning()).unwrap_or_else(|e| panic!("{e}"));
    let at = |y: f32| {
        data.zone_at(Vec3::new(0.0, y, -18.0))
            .map(|z| z.id.as_str())
    };
    assert_eq!(at(0.0), Some("arcade"), "под террасой — аркада");
    assert_eq!(at(2.0), Some("arcade"), "в проходе аркады");
    assert_eq!(at(4.5), Some("terrace"), "на террасе");
}

// ---------------------------------------------------------------------------------------------
// Уличные лестницы
// ---------------------------------------------------------------------------------------------

#[test]
fn stair_ids_are_unique() {
    let mut raw = minimal();
    let copy = raw.outdoor.stairs[0].clone();
    raw.outdoor.stairs.push(copy);
    assert_problem(&raw, &["stairs[1]", "wall_steps", "повторяется"]);
}

#[test]
fn stair_must_go_up() {
    let mut raw = minimal();
    wall_steps(&mut raw).top[1] = 0.0;
    assert_problem(&raw, &["stairs[0]", "wall_steps", "top", "выше"]);
}

#[test]
fn stair_width_must_be_positive() {
    let mut raw = minimal();
    wall_steps(&mut raw).width = 0.0;
    assert_problem(&raw, &["stairs[0]", "width"]);
}

#[test]
fn stair_ends_lie_within_bounds() {
    let mut raw = minimal();
    wall_steps(&mut raw).top = [40.0, 4.0, 0.0];
    assert_problem(&raw, &["stairs[0]", "top", "вне границ"]);
}

#[test]
fn steps_need_their_count_and_ramp_has_none() {
    let mut raw = minimal();
    wall_steps(&mut raw).step_count = None;
    assert_problem(&raw, &["stairs[0]", "step_count", "число"]);

    let mut raw = minimal();
    wall_steps(&mut raw).step_count = Some(0);
    assert_problem(&raw, &["stairs[0]", "step_count", "≥ 1"]);

    let mut raw = minimal();
    wall_steps(&mut raw).kind = StreetStairKind::Ramp;
    assert_problem(&raw, &["stairs[0]", "step_count", "steps"]);
}

/// Подъём одной ступени — не выше `player.steps.max_height` с допуском `abilities.ledge.surface_skin`
/// (как подоконник окна): предел и предел в пределах допуска проходят, выше допуска — нет.
#[test]
fn step_rise_is_held_to_the_player_step_height() {
    let t = tuning();
    let (max, skin) = (t.player.steps.max_height, t.abilities.ledge.surface_skin);
    let with_rise = |rise: f32| {
        let mut raw = minimal();
        let st = wall_steps(&mut raw);
        st.step_count = Some(4);
        st.top[1] = 4.0 * rise;
        raw
    };
    assert_valid(&with_rise(max));
    assert_valid(&with_rise(max + 0.5 * skin));
    assert_problem(
        &with_rise(max + skin + 0.01),
        &["stairs[0]", "step_count", "player.steps.max_height"],
    );
}

/// Уличная ступень выше предела игрока отказывается и при одной ступени (бордюр-стенка).
#[test]
fn single_street_step_above_the_limit_is_refused() {
    let t = tuning();
    let mut raw = minimal();
    let st = wall_steps(&mut raw);
    st.step_count = Some(1);
    st.top = [
        st.bottom[0] + 1.0,
        t.player.steps.max_height * 2.0,
        st.bottom[2],
    ];
    assert_problem(
        &raw,
        &["stairs[0]", "step_count", "player.steps.max_height"],
    );
}

/// Площадку ступени задают концы лестницы, поэтому ошибка — на поле `top`.
#[test]
fn step_depth_is_held_to_the_player_step_depth() {
    let min = tuning().player.steps.min_depth;
    let mut raw = minimal();
    let st = wall_steps(&mut raw);
    // 8 ступеней по 0,5 подъёма на пробеге чуть меньше 8 × min_depth.
    st.top[0] = st.bottom[0] + 8.0 * (min - 0.01);
    assert_problem(&raw, &["stairs[0]", "top", "player.steps.min_depth"]);
}

/// Низ плиты зоны `slab` — тоже выше `base_y`: плита толщиной до `base_y` отказывается.
#[test]
fn slab_bottom_not_above_base_y_is_refused() {
    let mut raw = minimal();
    raw.outdoor.zones[1].support = ZoneSupport::Slab;
    // Верх стены на 4,0, base_y = −3,0: плита 7,0 доходит до base_y.
    raw.outdoor.zones[1].slab_thickness = Some(7.0);
    assert_problem(
        &raw,
        &["level.toml", "base_y", "низа плиты зоны «wall_top»"],
    );

    let mut raw = minimal();
    raw.outdoor.zones[1].support = ZoneSupport::Slab;
    raw.outdoor.zones[1].slab_thickness = Some(6.9);
    assert_valid(&raw);
}

/// NaN в отметке зоны или воды — ошибка, а не пропуск сравнения.
#[test]
fn nan_heights_against_base_y_are_refused() {
    let mut raw = minimal();
    raw.outdoor.zones[0].elevation = f32::NAN;
    assert_problem(&raw, &["level.toml", "base_y", "зоны «street»"]);

    let mut raw = minimal();
    raw.outdoor.water[0].depth = f32::NAN;
    assert_problem(&raw, &["level.toml", "base_y", "дна воды «canal»"]);
}

/// Пандус — пол: нормаль вверх не меньше `abilities.ledge.floor_min_normal_y`. Подъём `rise` на
/// пробеге 4 м даёт нормаль 4 / √(16 + rise²).
#[test]
fn ramp_slope_is_held_to_the_floor_limit() {
    let n = tuning().abilities.ledge.floor_min_normal_y;
    let run = 4.0_f32;
    let limit_rise = run * (1.0 - n * n).sqrt() / n;
    let ramp = |rise: f32| {
        let mut raw = minimal();
        let st = wall_steps(&mut raw);
        st.kind = StreetStairKind::Ramp;
        st.step_count = None;
        st.top = [st.bottom[0] + run, rise, st.bottom[2]];
        raw
    };
    assert_valid(&ramp(limit_rise * 0.99));
    assert_problem(
        &ramp(limit_rise * 1.01),
        &["stairs[0]", "top", "abilities.ledge.floor_min_normal_y"],
    );
}
