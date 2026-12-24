//! Чтение папки уровня: все файлы разбираются строго, ошибки всех файлов — одним списком.
//!
//! Ядро разбирает тексты файлов ([`load_sources`]), а откуда они взялись — дело вызывающего: игра
//! читает их через `FileAccess` (в экспорте файлы лежат в pck), тесты и инструменты — с диска
//! ([`load_dir`]).

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;

use serde::de::DeserializeOwned;

use super::schema::{BuildingFile, CHALLENGES_DIR, ChallengeFile, RawLevel};
use crate::error::{ConfigError, ConfigResult};

/// Папка зданий внутри папки уровня.
pub const BUILDINGS_DIR: &str = "buildings";

/// Папки уровня с файлами `<id>.toml`, по файлу на сущность: здания и испытания. Папки может
/// не быть — тогда сущностей нет.
pub const LEVEL_FOLDERS: [&str; 2] = [BUILDINGS_DIR, CHALLENGES_DIR];

/// Обязательные файлы папки уровня, кроме папок [`LEVEL_FOLDERS`].
pub const LEVEL_FILES: [&str; 7] = [
    "level.toml",
    "outdoor.toml",
    "lights.toml",
    "placement.toml",
    "routes.toml",
    "mission.toml",
    "metrics.toml",
];

/// Разбирает тексты файлов уровня без проверки ссылок и геометрии.
///
/// Ключ — путь от папки уровня через `/`: `level.toml`, `buildings/mansion.toml`,
/// `challenges/i1.toml`. Здания и испытания — все ключи `<папка>/*.toml` в порядке имён; имя файла
/// совпадает с id. Нет обязательного файла или есть лишний — ошибка. Ошибки всех файлов собираются
/// в [`ConfigError::Invalid`], по строке на ошибку: `buildings/mansion.toml: <причина с номером
/// строки и полем>`.
pub fn load_sources(files: &BTreeMap<String, String>) -> ConfigResult<RawLevel> {
    let mut errors = Vec::new();
    for name in files.keys() {
        let in_folder = LEVEL_FOLDERS.iter().any(|f| folder_stem(name, f).is_some());
        if !LEVEL_FILES.contains(&name.as_str()) && !in_folder {
            errors.push(format!("{name}: неизвестный файл в папке уровня"));
        }
    }
    let mut read = Reader {
        files,
        errors: &mut errors,
    };
    let level = read.file("level.toml");
    let outdoor = read.file("outdoor.toml");
    let lights = read.file("lights.toml");
    let placement = read.file("placement.toml");
    let routes = read.file("routes.toml");
    let mission = read.file("mission.toml");
    let metrics = read.file("metrics.toml");
    let buildings = read.folder(BUILDINGS_DIR, |b: &BuildingFile| &b.id);
    let challenges = read.folder(CHALLENGES_DIR, |c: &ChallengeFile| &c.id);
    match (level, outdoor, lights, placement, routes, mission, metrics) {
        (
            Some(level),
            Some(outdoor),
            Some(lights),
            Some(placement),
            Some(routes),
            Some(mission),
            Some(metrics),
        ) if errors.is_empty() => Ok(RawLevel {
            level,
            outdoor,
            buildings,
            lights,
            placement,
            routes,
            mission,
            metrics,
            challenges,
        }),
        _ => Err(ConfigError::Invalid(errors)),
    }
}

/// Читает папку уровня `dir` с диска и разбирает её ([`load_sources`]). Для тестов и инструментов;
/// игра читает файлы через Godot.
pub fn load_dir(dir: &Path) -> ConfigResult<RawLevel> {
    load_sources(&read_dir_sources(dir)?)
}

/// Тексты файлов папки уровня с диска: обязательные файлы и `<папка>/*.toml` из [`LEVEL_FOLDERS`].
/// Отсутствующий файл или папка пропускаются (о файле сообщит [`load_sources`]); другие ошибки
/// чтения — списком.
pub fn read_dir_sources(dir: &Path) -> ConfigResult<BTreeMap<String, String>> {
    let mut names: Vec<String> = LEVEL_FILES.iter().map(|&n| n.to_owned()).collect();
    let mut errors = Vec::new();
    for folder in LEVEL_FOLDERS {
        match toml_file_stems(&dir.join(folder)) {
            Ok(stems) => names.extend(stems.iter().map(|s| format!("{folder}/{s}.toml"))),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => errors.push(format!("{folder}/: папка не прочитана: {e}")),
        }
    }
    let mut files = BTreeMap::new();
    for name in names {
        match std::fs::read_to_string(dir.join(&name)) {
            Ok(text) => {
                files.insert(name, text);
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => errors.push(format!("{name}: файл не прочитан: {e}")),
        }
    }
    if errors.is_empty() {
        Ok(files)
    } else {
        Err(ConfigError::Invalid(errors))
    }
}

/// Id сущности по ключу `<folder>/<id>.toml`.
fn folder_stem<'a>(name: &'a str, folder: &str) -> Option<&'a str> {
    name.strip_prefix(folder)?
        .strip_prefix('/')?
        .strip_suffix(".toml")
        .filter(|stem| !stem.is_empty() && !stem.contains('/'))
}

struct Reader<'a> {
    files: &'a BTreeMap<String, String>,
    errors: &'a mut Vec<String>,
}

impl Reader<'_> {
    /// Разбирает файл `name`. Нет файла или ошибка разбора — пишет её в список.
    fn file<T: DeserializeOwned>(&mut self, name: &str) -> Option<T> {
        let Some(text) = self.files.get(name) else {
            self.errors.push(format!("{name}: нет файла"));
            return None;
        };
        parse(name, text, self.errors)
    }

    /// Все файлы папки `folder` в порядке имён (порядок ключей `BTreeMap`); id из файла (`id_of`)
    /// совпадает с именем файла.
    fn folder<T: DeserializeOwned>(&mut self, folder: &str, id_of: fn(&T) -> &String) -> Vec<T> {
        let mut out = Vec::new();
        for (name, text) in self.files {
            let Some(stem) = folder_stem(name, folder) else {
                continue;
            };
            let Some(item) = parse::<T>(name, text, self.errors) else {
                continue;
            };
            let id = id_of(&item);
            if id != stem {
                self.errors.push(format!(
                    "{name}: id «{id}» не совпадает с именем файла «{stem}»"
                ));
            }
            out.push(item);
        }
        out
    }
}

fn parse<T: DeserializeOwned>(name: &str, text: &str, errors: &mut Vec<String>) -> Option<T> {
    toml::from_str(text)
        .map_err(|e| errors.push(format!("{name}: {}", e.to_string().trim_end())))
        .ok()
}

/// Имена файлов `*.toml` папки без расширения, по алфавиту. Другие файлы (например, `.import`)
/// пропускаются; имя не в UTF-8 — ошибка.
fn toml_file_stems(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| {
            std::io::Error::other(format!("имя файла не в UTF-8: {}", path.display()))
        })?;
        names.push(stem.to_owned());
    }
    names.sort();
    Ok(names)
}
