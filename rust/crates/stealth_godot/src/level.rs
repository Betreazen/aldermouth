//! `LevelData` — проверенные данные уровня для Godot («Слой gdext»).
//!
//! Загрузка и проверка — в ядре (`stealth_core::level`). Здесь только перевод: файлы папки читаются
//! через `FileAccess` (как настройки, `config.rs`) и передаются ядру текстами, ошибки →
//! `PackedStringArray`, всё дерево данных → `Dictionary` общим переводом `variant_convert` (serde →
//! `toml::Value` → `Variant`), без ручных «видов» на каждое поле.

use std::collections::BTreeMap;

use godot::classes::{DirAccess, FileAccess, IRefCounted};
use godot::prelude::*;
use stealth_core::ConfigError;
use stealth_core::level::{self as core_level, LEVEL_FILES, LEVEL_FOLDERS, Surface};

use crate::config::GameConfig;
use crate::convert::to_vec3;
use crate::variant_convert::to_variant;

/// Данные уровня: результат загрузки папки `game/data/levels/<id>/` с проверкой.
#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct LevelData {
    /// Проверенные данные; `None`, если загрузка не удалась.
    data: Option<core_level::LevelData>,
    /// Ошибки загрузки и проверки с путём до поля.
    errors: Vec<String>,
}

#[godot_api]
impl IRefCounted for LevelData {}

#[godot_api]
impl LevelData {
    /// Читает и проверяет папку уровня (`res://…` или `user://…`) по настройкам `config`. Файлы
    /// читаются через `FileAccess`, поэтому работают и из pck экспортированной игры. Всегда
    /// возвращает объект: успех — `ok()`, ошибки — `errors()`.
    #[func]
    fn load(dir: GString, config: Gd<GameConfig>) -> Gd<LevelData> {
        let tuning = config.bind().tuning();
        let loaded = read_sources(&dir.to_string())
            .and_then(|files| core_level::LevelData::from_sources(&files, &tuning));
        let (data, errors) = match loaded {
            Ok(data) => (Some(data), Vec::new()),
            Err(ConfigError::Invalid(list)) => (None, list),
            Err(other) => (None, vec![other.to_string()]),
        };
        Gd::from_object(Self { data, errors })
    }

    /// Проверенные данные ядра; `None`, если загрузка не удалась.
    pub fn core(&self) -> Option<&core_level::LevelData> {
        self.data.as_ref()
    }

    /// Данные загружены и прошли проверку.
    #[func]
    fn ok(&self) -> bool {
        self.data.is_some()
    }

    /// Ошибки загрузки и проверки, по строке на ошибку, с путём до поля.
    #[func]
    fn errors(&self) -> PackedStringArray {
        self.errors.iter().map(GString::from).collect()
    }

    /// Все данные уровня деревом словарей: ключи — имена файлов (`level`, `outdoor`, `buildings`,
    /// …) и полей схемы, списки — `Array`, точки — массивы чисел. Отсутствующие `Option`-поля в
    /// словаре не появляются. Пустой словарь, если данные не загружены.
    #[func]
    fn to_dictionary(&self) -> VarDictionary {
        let Some(data) = &self.data else {
            return VarDictionary::new();
        };
        match toml::Value::try_from(data.raw()) {
            Ok(value) => to_variant(&value).to::<VarDictionary>(),
            Err(e) => {
                godot_error!("данные уровня не переводятся в словарь: {e}");
                VarDictionary::new()
            }
        }
    }

    /// Комната в точке: `{ building, level, room }`; пустой словарь, если точка не в комнате.
    #[func]
    fn room_at(&self, point: Vector3) -> VarDictionary {
        let mut out = VarDictionary::new();
        let Some(room) = self.data.as_ref().and_then(|d| d.room_at(to_vec3(point))) else {
            return out;
        };
        out.set("building", room.building);
        out.set("level", room.level);
        out.set("room", room.room);
        out
    }

    /// Поверхность под точкой (`stone`, `wood`, …); пустое имя, если под точкой ничего нет.
    #[func]
    fn surface_at(&self, point: Vector3) -> StringName {
        self.data
            .as_ref()
            .and_then(|d| d.surface_at(to_vec3(point)))
            .map_or_else(StringName::default, |s| StringName::from(surface_name(s)))
    }
}

/// Имя поверхности — как в данных.
fn surface_name(surface: Surface) -> &'static str {
    match surface {
        Surface::Stone => "stone",
        Surface::Wood => "wood",
        Surface::Metal => "metal",
        Surface::Slate => "slate",
        Surface::Water => "water",
        Surface::Carpet => "carpet",
    }
}

/// Тексты файлов папки уровня через `FileAccess`: обязательные файлы и `<папка>/*.toml` папок
/// `LEVEL_FOLDERS` (здания, испытания) в порядке имён. Отсутствующий файл пропускается — о нём
/// сообщит ядро; ошибка чтения — списком.
fn read_sources(dir: &str) -> Result<BTreeMap<String, String>, ConfigError> {
    let mut names: Vec<String> = LEVEL_FILES.iter().map(|&n| n.to_owned()).collect();
    for folder in LEVEL_FOLDERS {
        let path = format!("{dir}/{folder}");
        if !DirAccess::dir_exists_absolute(&path) {
            continue;
        }
        let mut stems: Vec<String> = DirAccess::get_files_at(&path)
            .as_slice()
            .iter()
            .map(GString::to_string)
            .filter(|f| f.ends_with(".toml"))
            .collect();
        stems.sort();
        names.extend(stems.into_iter().map(|f| format!("{folder}/{f}")));
    }
    let mut files = BTreeMap::new();
    let mut errors = Vec::new();
    for name in names {
        let path = format!("{dir}/{name}");
        if !FileAccess::file_exists(&path) {
            continue;
        }
        let text = FileAccess::get_file_as_string(&path);
        let error = FileAccess::get_open_error();
        if text.is_empty() && error != godot::global::Error::OK {
            errors.push(format!("{name}: файл не прочитан: {error:?}"));
            continue;
        }
        files.insert(name, text.to_string());
    }
    if errors.is_empty() {
        Ok(files)
    } else {
        Err(ConfigError::Invalid(errors))
    }
}
