//! Проверка данных уровня без Godot: загрузка и все проверки ядра на поставляемых настройках
//! (`game/data/tuning/`).
//!
//! ```text
//! tools/cargo.sh run -q -p stealth_core --example check_level -- harbor
//! tools/cargo.sh run -q -p stealth_core --example check_level -- game/data/levels/harbor
//! ```
//!
//! Аргумент ищется по порядку: id уровня (папка в `game/data/levels/`), путь как есть, путь от
//! корня репозитория. Уровней можно передать несколько. Итог по уровню — в stdout: «ок» и сводка
//! либо список ошибок с именем файла и путём до поля (нет папки — тоже ошибка уровня). Код
//! выхода: 0 — все уровни прошли; 1 — есть ошибки или не загрузились настройки (сообщение в
//! stderr); 2 — нет аргументов.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use stealth_core::level::LevelData;
use stealth_core::{ConfigError, GameTuning};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Использование: check_level <id уровня или папка уровня>...");
        return ExitCode::from(2);
    }
    let root = repo_root();
    let tuning = match GameTuning::load_dir(&root.join("game/data/tuning")) {
        Ok(tuning) => tuning,
        Err(e) => {
            eprintln!("настройки не загрузились: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut all_ok = true;
    for arg in &args {
        all_ok &= check(arg, &level_dir(&root, arg), &tuning);
    }
    if all_ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Корень репозитория: крейт лежит в `rust/crates/stealth_core`.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Папка уровня по аргументу: id уровня, путь как есть, путь от корня репозитория. Не нашлась —
/// путь как есть (о нём сообщит проверка).
fn level_dir(root: &Path, arg: &str) -> PathBuf {
    let candidates = [
        root.join("game/data/levels").join(arg),
        PathBuf::from(arg),
        root.join(arg),
    ];
    candidates
        .into_iter()
        .find(|path| path.is_dir())
        .unwrap_or_else(|| PathBuf::from(arg))
}

/// Проверяет уровень в папке `dir` и печатает итог под именем `name`. `true` — уровень прошёл.
fn check(name: &str, dir: &Path, tuning: &GameTuning) -> bool {
    if !dir.is_dir() {
        println!("{name}: нет папки уровня {}", dir.display());
        return false;
    }
    match LevelData::load(dir, tuning) {
        Ok(level) => {
            println!("{name}: ок — {}", summary(&level));
            true
        }
        Err(e) => {
            let errors = match e {
                ConfigError::Invalid(list) => list,
                other => vec![other.to_string()],
            };
            println!("{name}: ошибок {}", errors.len());
            for error in &errors {
                // У ошибки разбора TOML несколько строк (строка файла и указатель): с отступом.
                println!("  - {}", error.replace('\n', "\n    "));
            }
            false
        }
    }
}

/// Сводка уровня: зоны, блоки (улица и здания), здания, заявленные пути.
fn summary(level: &LevelData) -> String {
    let raw = level.raw();
    let street_blocks = raw.outdoor.blocks.len();
    let building_blocks: usize = raw.buildings.iter().map(|b| b.blocks.len()).sum();
    format!(
        "зон {}, блоков {} (улица {street_blocks}, здания {building_blocks}), зданий {}, путей {}",
        raw.outdoor.zones.len(),
        street_blocks + building_blocks,
        raw.buildings.len(),
        raw.routes.routes.len(),
    )
}
