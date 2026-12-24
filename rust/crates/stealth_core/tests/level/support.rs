//! Помощники тестов: фикстуры, поставляемые настройки, сбор ошибок проверки.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use stealth_core::level::{self, RawLevel};
use stealth_core::{ConfigError, GameTuning};

/// Папка фикстуры уровня `name`.
pub fn fixture_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/levels")
        .join(name)
}

/// Поставляемые данные игры: `game/data/`.
pub fn game_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../game/data")
}

/// Настройки игры из поставляемых файлов: правила игрока проверяются на реальных числах.
pub fn tuning() -> GameTuning {
    GameTuning::load_dir(&game_data_dir().join("tuning"))
        .unwrap_or_else(|e| panic!("поставляемые настройки не загрузились: {e}"))
}

/// Минимальная фикстура, прочитанная без проверки.
pub fn minimal() -> RawLevel {
    level::load_dir(&fixture_dir("minimal"))
        .unwrap_or_else(|e| panic!("минимальная фикстура не прочиталась: {e}"))
}

/// Ошибки проверки данных (пусто, если данные верны).
pub fn problems(raw: &RawLevel) -> Vec<String> {
    match level::validate(raw, &tuning()) {
        Ok(()) => Vec::new(),
        Err(ConfigError::Invalid(list)) => list,
        Err(other) => panic!("ожидался список ошибок проверки, а пришло: {other}"),
    }
}

/// Среди ошибок проверки есть строка, содержащая все `needles`.
#[track_caller]
pub fn assert_problem(raw: &RawLevel, needles: &[&str]) {
    let list = problems(raw);
    assert!(
        list.iter().any(|p| needles.iter().all(|n| p.contains(n))),
        "нет ошибки с {needles:?}; ошибки: {list:#?}"
    );
}

/// Данные верны.
#[track_caller]
pub fn assert_valid(raw: &RawLevel) {
    let list = problems(raw);
    assert!(list.is_empty(), "лишние ошибки: {list:#?}");
}

/// Копия фикстуры во временной папке — для правки текста файлов.
pub fn copy_fixture(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let to = std::env::temp_dir().join(format!(
        "stealth_level_{name}_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    // Папка с тем же именем могла остаться от прошлого процесса с тем же pid (Windows их
    // переиспользует) — с файлами, которые дописал другой тест.
    if to.exists() {
        std::fs::remove_dir_all(&to).expect("старая временная папка удаляется");
    }
    copy_dir(&fixture_dir(name), &to);
    to
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("временная папка создаётся");
    for entry in std::fs::read_dir(from).expect("фикстура читается") {
        let entry = entry.expect("запись папки читается");
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("файл копируется");
        }
    }
}

/// Правит текст файла `file` в папке `dir`.
pub fn edit(dir: &Path, file: &str, change: impl FnOnce(String) -> String) {
    let path = dir.join(file);
    let text = std::fs::read_to_string(&path).expect("файл фикстуры читается");
    std::fs::write(&path, change(text)).expect("файл фикстуры пишется");
}

/// Здание фикстуры по id.
pub fn building<'a>(raw: &'a mut RawLevel, id: &str) -> &'a mut level::BuildingFile {
    raw.buildings
        .iter_mut()
        .find(|b| b.id == id)
        .unwrap_or_else(|| panic!("нет здания {id}"))
}
