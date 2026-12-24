//! Перевод данных ядра в значения Godot: `serde` → [`toml::Value`] → [`Variant`].
//!
//! Один перевод на все данные, которые GDScript читает по пути: настройки (`GameConfig.value`,
//! `GameConfig.section`) и данные уровня (`LevelData.to_dictionary`). Таблица становится
//! `Dictionary`, массив — `Array`, числа — `float`/`int`, строки и даты — `String`.

use godot::prelude::*;
use toml::{Table, Value};

/// Значение по пути через точку (`"player.locomotion.walk_speed"`). `None`, если пути нет.
/// Пустой путь — весь корень.
pub fn lookup<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    if path.is_empty() {
        return Some(root);
    }
    path.split('.').try_fold(root, |value, key| value.get(key))
}

pub fn to_variant(value: &Value) -> Variant {
    match value {
        Value::String(s) => s.to_variant(),
        Value::Integer(i) => i.to_variant(),
        Value::Float(f) => f.to_variant(),
        Value::Boolean(b) => b.to_variant(),
        Value::Datetime(d) => d.to_string().to_variant(),
        Value::Array(items) => items
            .iter()
            .map(to_variant)
            .collect::<VarArray>()
            .to_variant(),
        Value::Table(table) => to_dictionary(table).to_variant(),
    }
}

pub fn to_dictionary(table: &Table) -> VarDictionary {
    table
        .iter()
        .map(|(key, value)| (key.to_variant(), to_variant(value)))
        .collect()
}
