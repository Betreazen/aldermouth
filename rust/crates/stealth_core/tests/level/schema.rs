//! Схема: чтение папки, строгий разбор.

use stealth_core::ConfigError;
use stealth_core::level::{self, BlockKind, LevelData};

use crate::support::{
    assert_problem, assert_valid, copy_fixture, edit, fixture_dir, minimal, tuning,
};

#[test]
fn minimal_fixture_loads_without_errors() {
    let raw = minimal();
    assert_eq!(raw.level.id, "minimal");
    assert_eq!(raw.buildings.len(), 1);
    assert_eq!(raw.buildings[0].levels.len(), 2);
    assert_eq!(raw.placement.guards.len(), 1);
    assert_eq!(raw.routes.routes.len(), 1);
    assert_eq!(raw.routes.sightlines.len(), 1);
    assert_valid(&raw);
    let data = LevelData::load(&fixture_dir("minimal"), &tuning())
        .unwrap_or_else(|e| panic!("уровень не загрузился: {e}"));
    assert_eq!(data.raw().level.id, "minimal");
}

/// Ошибки разбора: одна строка на файл, с именем файла.
fn read_errors(dir: &std::path::Path) -> Vec<String> {
    match level::load_dir(dir) {
        Err(ConfigError::Invalid(list)) => list,
        Ok(_) => panic!("испорченные данные прочитались"),
        Err(other) => panic!("ожидался список ошибок, а пришло: {other}"),
    }
}

#[test]
fn unknown_field_is_an_error_with_file_and_field() {
    let dir = copy_fixture("minimal");
    edit(&dir, "buildings/warehouse.toml", |t| {
        t.replace("level = 2\nside = \"north\"", "level = 2\nsid = \"north\"")
    });
    let errors = read_errors(&dir);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        errors[0].starts_with("buildings/warehouse.toml: "),
        "{errors:#?}"
    );
    assert!(errors[0].contains("sid"), "{errors:#?}");
}

/// флага `walkable_top` у блока больше нет (скрытых запретов лазания нет) — старое поле в
/// данных — понятная ошибка с файлом и полем, а не молчаливый пропуск.
#[test]
fn removed_walkable_top_is_an_error_with_file_and_field() {
    let dir = copy_fixture("minimal");
    edit(&dir, "outdoor.toml", |t| {
        t.replace("id = \"crate\"", "id = \"crate\"\nwalkable_top = true")
    });
    let errors = read_errors(&dir);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].starts_with("outdoor.toml: "), "{errors:#?}");
    assert!(
        errors[0].contains("unknown field `walkable_top`"),
        "{errors:#?}"
    );
}

#[test]
fn missing_required_field_is_an_error_with_file_and_field() {
    let dir = copy_fixture("minimal");
    edit(&dir, "placement.toml", |t| {
        t.replace("kind = \"post\"\n", "")
    });
    let errors = read_errors(&dir);
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("placement.toml: ") && e.contains("kind")),
        "{errors:#?}"
    );
}

#[test]
fn errors_of_all_files_are_collected_in_one_list() {
    let dir = copy_fixture("minimal");
    edit(&dir, "lights.toml", |t| t.replace("preset", "presett"));
    edit(&dir, "routes.toml", |t| t.replace("visible", "visibl"));
    let errors = read_errors(&dir);
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert!(errors.iter().any(|e| e.starts_with("lights.toml: ")));
    assert!(errors.iter().any(|e| e.starts_with("routes.toml: ")));
}

#[test]
fn missing_file_is_an_error_with_its_name() {
    let dir = copy_fixture("minimal");
    std::fs::remove_file(dir.join("metrics.toml")).expect("файл удаляется");
    let errors = read_errors(&dir);
    assert!(
        errors.iter().any(|e| e.starts_with("metrics.toml: ")),
        "{errors:#?}"
    );
}

#[test]
fn building_file_name_matches_its_id() {
    let dir = copy_fixture("minimal");
    std::fs::rename(
        dir.join("buildings/warehouse.toml"),
        dir.join("buildings/store.toml"),
    )
    .expect("файл переименовывается");
    let errors = read_errors(&dir);
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("buildings/store.toml: ") && e.contains("warehouse")),
        "{errors:#?}"
    );
}

#[test]
fn buildings_are_read_in_file_name_order() {
    let dir = copy_fixture("minimal");
    let text = std::fs::read_to_string(dir.join("buildings/warehouse.toml")).expect("читается");
    std::fs::write(
        dir.join("buildings/a_shed.toml"),
        text.replace("warehouse", "a_shed"),
    )
    .expect("пишется");
    let raw = level::load_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let ids: Vec<_> = raw.buildings.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["a_shed", "warehouse"]);
}

/// Тексты всех файлов фикстуры: ключ — путь от папки уровня через `/`.
fn fixture_sources() -> std::collections::BTreeMap<String, String> {
    let dir = fixture_dir("minimal");
    let mut files = std::collections::BTreeMap::new();
    for name in [
        "level.toml",
        "outdoor.toml",
        "lights.toml",
        "placement.toml",
        "routes.toml",
        "mission.toml",
        "metrics.toml",
        "buildings/warehouse.toml",
        "challenges/trial.toml",
    ] {
        let text = std::fs::read_to_string(dir.join(name)).expect("файл фикстуры читается");
        files.insert(name.to_owned(), text);
    }
    files
}

#[test]
fn level_loads_from_file_texts_as_from_disk() {
    let from_texts = LevelData::from_sources(&fixture_sources(), &tuning())
        .unwrap_or_else(|e| panic!("уровень не загрузился из текстов: {e}"));
    let from_disk = LevelData::load(&fixture_dir("minimal"), &tuning())
        .unwrap_or_else(|e| panic!("уровень не загрузился с диска: {e}"));
    assert_eq!(from_texts, from_disk);
}

#[test]
fn missing_and_unknown_file_texts_are_errors() {
    let mut files = fixture_sources();
    files.remove("routes.toml");
    files.insert("notes.toml".into(), String::new());
    let errors = match LevelData::from_sources(&files, &tuning()) {
        Err(ConfigError::Invalid(list)) => list,
        Ok(_) => panic!("неполный набор файлов загрузился"),
        Err(other) => panic!("ожидался список ошибок, а пришло: {other}"),
    };
    assert!(
        errors.iter().any(|e| e.starts_with("routes.toml: ")),
        "{errors:#?}"
    );
    assert!(
        errors.iter().any(|e| e.starts_with("notes.toml: ")),
        "{errors:#?}"
    );
}

#[test]
fn building_texts_are_taken_in_name_order() {
    let mut files = fixture_sources();
    let text = files["buildings/warehouse.toml"].replace("warehouse", "a_shed");
    files.insert("buildings/a_shed.toml".into(), text);
    let raw = level::load_sources(&files).unwrap_or_else(|e| panic!("{e}"));
    let ids: Vec<_> = raw.buildings.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["a_shed", "warehouse"]);
}

/// Допуски проверок уровня (`metrics.toml [checks]`) положительны.
#[test]
fn check_tolerances_must_be_positive() {
    let mut raw = crate::support::minimal();
    raw.metrics.checks.navmesh_distance = 0.0;
    crate::support::assert_problem(&raw, &["metrics.toml", "checks", "navmesh_distance"]);
    let mut raw = crate::support::minimal();
    raw.metrics.checks.route_reach = f32::NAN;
    crate::support::assert_problem(&raw, &["metrics.toml", "checks", "route_reach"]);
    let mut raw = crate::support::minimal();
    raw.metrics.checks.hang_samples = 0;
    crate::support::assert_problem(&raw, &["metrics.toml", "checks", "hang_samples"]);
    let mut raw = crate::support::minimal();
    raw.metrics.checks.sample_fractions = vec![0.5, 1.0];
    crate::support::assert_problem(&raw, &["checks", "sample_fractions[1]", "(0, 1)"]);
    let mut raw = crate::support::minimal();
    raw.metrics.checks.sample_fractions.clear();
    crate::support::assert_problem(&raw, &["checks", "sample_fractions"]);
}

/// Точки замера кадра: id без повторов, в границах уровня, наклон в [−90, 90].
#[test]
fn perf_points_are_unique_inside_bounds_with_sane_pitch() {
    let raw = crate::support::minimal();
    assert_eq!(raw.metrics.perf_points.len(), 1);
    let mut raw = crate::support::minimal();
    let copy = raw.metrics.perf_points[0].clone();
    raw.metrics.perf_points.push(copy);
    crate::support::assert_problem(&raw, &["metrics.toml: perf_points[1]", "повторяется id"]);
    let mut raw = crate::support::minimal();
    raw.metrics.perf_points[0].position = [500.0, 0.0, 0.0];
    crate::support::assert_problem(&raw, &["perf_points[0] \"street\".position", "вне границ"]);
    let mut raw = crate::support::minimal();
    raw.metrics.perf_points[0].pitch_deg = 120.0;
    crate::support::assert_problem(&raw, &["perf_points[0]", "pitch_deg"]);
}

/// Коридоры — известных метрик `m1`…`m25`, без повторов, `min ≤ max`; пороги метрик положительны.
#[test]
fn corridors_and_metric_params_are_checked() {
    let mut raw = crate::support::minimal();
    raw.metrics.corridors[0].metric = "m99".into();
    crate::support::assert_problem(&raw, &["corridors[0] \"m99\".metric", "нет метрики"]);
    let mut raw = crate::support::minimal();
    raw.metrics.corridors[0].min = 10.0;
    crate::support::assert_problem(&raw, &["corridors[0]", ".max", "min ≤ max"]);
    let mut raw = crate::support::minimal();
    let copy = raw.metrics.corridors[0].clone();
    raw.metrics.corridors.push(copy);
    crate::support::assert_problem(&raw, &["corridors[1]", "повторяется"]);
    let mut raw = crate::support::minimal();
    raw.metrics.params.cover_reach = -1.0;
    crate::support::assert_problem(&raw, &["metrics.toml: params", "cover_reach"]);
    let mut raw = crate::support::minimal();
    raw.metrics.params.ambush_height = [4.0, 2.0];
    crate::support::assert_problem(&raw, &["params", "ambush_height[1]"]);
    let mut raw = crate::support::minimal();
    raw.metrics.isovist_step = 0.0;
    crate::support::assert_problem(&raw, &["metrics.toml", "isovist_step"]);
}

/// Id метрики пишется без нуля и знака (`m5`, не `m05`), иначе повтор не поймать; верх полосы засады
/// — число.
#[test]
fn metric_ids_are_canonical_and_ambush_band_is_finite() {
    let mut raw = crate::support::minimal();
    raw.metrics.corridors[0].metric = "m06".into();
    crate::support::assert_problem(&raw, &["corridors[0] \"m06\".metric", "нет метрики"]);
    let mut raw = crate::support::minimal();
    raw.metrics.params.ambush_height[1] = f32::NAN;
    crate::support::assert_problem(&raw, &["params", "ambush_height[1]"]);
}

/// Коридоры знают метрики `m1`…`m25` (М25 — кадры, `frame_probe.gd`); скрипт метрик считает М1–М24.
#[test]
fn last_metric_is_m25() {
    let mut raw = crate::support::minimal();
    raw.metrics.corridors[0].metric = "m25".into();
    crate::support::assert_valid(&raw);
    raw.metrics.corridors[0].metric = "m26".into();
    crate::support::assert_problem(&raw, &["corridors[0] \"m26\".metric", "нет метрики"]);
    let mut raw = crate::support::minimal();
    raw.metrics.params.roof_gap_far = 1.0;
    crate::support::assert_problem(&raw, &["params", "roof_gap_far"]);
}

/// Таблица «тип блока → материал-заготовка» (`level.toml [block_materials]`) необязательна.
#[test]
fn level_without_block_materials_has_empty_table() {
    assert!(minimal().level.block_materials.is_empty());
}

#[test]
fn block_materials_map_block_kinds_to_material_names() {
    let dir = copy_fixture("minimal");
    edit(&dir, "level.toml", |t| {
        format!("{t}\n[block_materials]\nwall = \"grey\"\nwater_bed = \"slate\"\n")
    });
    let raw = level::load_dir(&dir).unwrap_or_else(|e| panic!("таблица не прочиталась: {e}"));
    let table = &raw.level.block_materials;
    assert_eq!(table.len(), 2);
    assert_eq!(
        table.get(&BlockKind::Wall).map(String::as_str),
        Some("grey")
    );
    assert_eq!(
        table.get(&BlockKind::WaterBed).map(String::as_str),
        Some("slate")
    );
    assert_valid(&raw);
}

#[test]
fn unknown_block_kind_is_an_error_with_file_and_kind() {
    let dir = copy_fixture("minimal");
    edit(&dir, "level.toml", |t| {
        format!("{t}\n[block_materials]\nwindows = \"grey\"\n")
    });
    let errors = read_errors(&dir);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].starts_with("level.toml: "), "{errors:#?}");
    assert!(errors[0].contains("windows"), "{errors:#?}");
}

/// Имя материала — имя файла заготовки: без путей и пустых строк (файл проверяет Godot-сторона).
#[test]
fn block_material_name_is_a_plain_file_stem() {
    for bad in ["", "../materials/stone", "Grey", "foo/bar", "a.b", "a b"] {
        let mut raw = minimal();
        raw.level
            .block_materials
            .insert(BlockKind::Roof, bad.to_owned());
        assert_problem(&raw, &["level.toml", "block_materials.roof"]);
    }
}

/// Повтор типа в `[block_materials]` отвергает разбор TOML: ошибка с файлом и повторённым ключом.
#[test]
fn repeated_block_kind_is_an_error_with_file_and_key() {
    let dir = copy_fixture("minimal");
    edit(&dir, "level.toml", |t| {
        format!("{t}\n[block_materials]\nwall = \"grey\"\nwall = \"sand\"\n")
    });
    let errors = read_errors(&dir);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].starts_with("level.toml: "), "{errors:#?}");
    assert!(errors[0].contains("duplicate key"), "{errors:#?}");
    assert!(errors[0].contains("wall"), "{errors:#?}");
}
