//! `GameConfig` — настройки игры для Godot: загрузка, перечитывание и доступ по пути.
//!
//! Единственный источник чисел — TOML-файлы в каталоге настроек. GDScript читает значения по пути
//! (`value("player.locomotion.walk_speed")`, `section("player.camera")`), пути объявлены константами
//! `*_PATH` вверху скриптов, тест `test_config_paths.gd` проверяет, что все они есть.
//! Rust-классы читают типы ядра напрямую через [`GameConfig::tuning`]. После `reload()` все
//! читатели видят новые значения.

use std::sync::Arc;

use godot::classes::{FileAccess, IRefCounted, RefCounted};
use godot::prelude::*;
use stealth_core::{ConfigError, GameTuning};

use crate::variant_convert::{lookup, to_dictionary, to_variant};

#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct GameConfig {
    base: Base<RefCounted>,
    tuning: Arc<GameTuning>,
    /// Те же настройки деревом TOML: для доступа по пути.
    tree: toml::Value,
    directory: GString,
}

#[godot_api]
impl IRefCounted for GameConfig {}

#[godot_api]
impl GameConfig {
    /// Настройки перечитаны: значения, закэшированные в GDScript, нужно взять заново.
    #[signal]
    fn reloaded();

    /// Загружает настройки из каталога (`res://…`). При ошибке пишет её в лог и возвращает null.
    #[func]
    fn load_from(directory: GString) -> Option<Gd<GameConfig>> {
        match read_tuning(&directory) {
            Ok((tuning, tree)) => Some(Gd::from_init_fn(|base| Self {
                base,
                tuning: Arc::new(tuning),
                tree,
                directory,
            })),
            Err(e) => {
                godot_error!("Настройки не загружены из {directory}: {e}");
                None
            }
        }
    }

    /// Перечитывает файлы. При ошибке оставляет прежние значения и возвращает false.
    #[func(gd_self)]
    fn reload(mut this: Gd<Self>) -> bool {
        let directory = this.bind().directory.clone();
        match read_tuning(&directory) {
            Ok((tuning, tree)) => {
                {
                    let mut config = this.bind_mut();
                    config.tuning = Arc::new(tuning);
                    config.tree = tree;
                }
                this.signals().reloaded().emit();
                true
            }
            Err(e) => {
                godot_error!("Настройки не перечитаны, оставлены прежние: {e}");
                false
            }
        }
    }

    /// Значение по пути через точку: `"player.locomotion.walk_speed"` → `float`, раздел →
    /// `Dictionary`, список → `Array`. Неизвестный путь — ошибка в лог и `null`.
    #[func]
    fn value(&self, path: GString) -> Variant {
        match self.value_at(&path) {
            Some(value) => to_variant(value),
            None => {
                godot_error!("Нет настройки «{path}»");
                Variant::nil()
            }
        }
    }

    /// Раздел по пути (`"player.camera"`) целиком. Не раздел или неизвестный путь — ошибка в лог
    /// и пустой словарь.
    #[func]
    fn section(&self, path: GString) -> VarDictionary {
        match self.value_at(&path) {
            Some(toml::Value::Table(table)) => to_dictionary(table),
            Some(_) => {
                godot_error!("Настройка «{path}» — не раздел");
                VarDictionary::new()
            }
            None => {
                godot_error!("Нет раздела настроек «{path}»");
                VarDictionary::new()
            }
        }
    }

    /// Есть ли архетип с таким именем.
    #[func]
    fn has_archetype(&self, archetype: StringName) -> bool {
        self.tuning.archetype(&archetype.to_string()).is_ok()
    }
}

impl GameConfig {
    /// Текущие настройки. После `reload` придут новые: держите `Arc` только на время вычисления
    /// или сравнивайте указатели (`Arc::ptr_eq`), как `WorldHost`.
    pub fn tuning(&self) -> Arc<GameTuning> {
        Arc::clone(&self.tuning)
    }

    fn value_at(&self, path: &GString) -> Option<&toml::Value> {
        lookup(&self.tree, &path.to_string())
    }
}

fn read_tuning(directory: &GString) -> Result<(GameTuning, toml::Value), ConfigError> {
    let tuning = GameTuning::load_with(|domain| {
        let path = format!("{directory}/{domain}.toml");
        if !FileAccess::file_exists(&path) {
            return Err(format!("нет файла {path}"));
        }
        let text = FileAccess::get_file_as_string(&path);
        if text.is_empty() {
            return Err(format!("{path}: {:?}", FileAccess::get_open_error()));
        }
        Ok(text.to_string())
    })?;
    let tree = tuning.to_tree()?;
    Ok((tuning, tree))
}
