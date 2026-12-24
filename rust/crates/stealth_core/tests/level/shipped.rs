//! Поставляемые уровни: каждая папка `game/data/levels/*/` проходит загрузку и проверку на
//! поставляемых настройках. Сломанные данные уровня ловятся в CI, как и сломанные настройки.

use stealth_core::ConfigError;
use stealth_core::level::LevelData;

use crate::support::{game_data_dir, tuning};

#[test]
fn every_shipped_level_loads() {
    let tuning = tuning();
    let levels = game_data_dir().join("levels");
    let mut dirs: Vec<_> = std::fs::read_dir(&levels)
        .unwrap_or_else(|e| panic!("{} не читается: {e}", levels.display()))
        .map(|entry| entry.expect("запись папки читается").path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    assert!(!dirs.is_empty(), "в {} нет уровней", levels.display());

    let failures: Vec<String> = dirs
        .iter()
        .filter_map(|dir| {
            let errors = match LevelData::load(dir, &tuning) {
                Ok(_) => return None,
                Err(ConfigError::Invalid(list)) => list,
                Err(other) => vec![other.to_string()],
            };
            let name = dir.file_name().unwrap_or_default().to_string_lossy();
            Some(format!("{name}:\n  - {}", errors.join("\n  - ")))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "уровни не прошли проверку:\n{}",
        failures.join("\n")
    );
}

/// Ключи первой колонки `game/localization/strings.csv` (без строки заголовка).
fn string_keys() -> std::collections::BTreeSet<String> {
    let path = game_data_dir().join("../localization/strings.csv");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} не читается: {e}", path.display()));
    text.lines()
        .skip(1)
        .filter_map(|line| line.split(',').next())
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
        .collect()
}

/// Каждый ключ текста миссии и её целей (`title` в `mission.toml`) есть в `strings.csv`:
/// иначе HUD покажет сам ключ, а ошибка всплывёт только в игре.
#[test]
fn every_shipped_mission_title_has_a_string() {
    let keys = string_keys();
    let levels = game_data_dir().join("levels");
    let mut missing = Vec::new();
    let mut dirs: Vec<_> = std::fs::read_dir(&levels)
        .unwrap_or_else(|e| panic!("{} не читается: {e}", levels.display()))
        .map(|entry| entry.expect("запись папки читается").path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        let raw = stealth_core::level::load_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
        let name = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let m = &raw.mission;
        let titles = std::iter::once(&m.title).chain(m.objectives.iter().map(|o| &o.title));
        for title in titles.filter(|t| !keys.contains(t.as_str())) {
            missing.push(format!("{name}/mission.toml: {title}"));
        }
    }
    assert!(missing.is_empty(), "ключей нет в strings.csv: {missing:#?}");
}
