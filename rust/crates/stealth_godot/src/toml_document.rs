//! `TomlDocument` — разбор TOML-текста в `Dictionary` для данных без схемы ядра.
//!
//! Для отладочных таблиц, которые читает только GDScript: сейчас это наборы режима проверки
//! (`FocusSets`, `data/debug/focus.toml` и `focus.toml` уровня). Данные игры со схемой идут через
//! ядро (`GameConfig`, `LevelData`).
//! Перевод в `Variant` — общий (`variant_convert`).

use godot::prelude::*;

use crate::variant_convert::to_dictionary;

/// Разбор TOML-текста без схемы.
#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct TomlDocument;

#[godot_api]
impl TomlDocument {
    /// Корневая таблица текста `text` словарём. Битый TOML — ошибка в журнал (с `source`, откуда
    /// текст) и пустой словарь: для вызывающего это «данных нет», поведение по умолчанию; отличать
    /// битый файл от пустого ему не нужно — ошибка уже в журнале.
    #[func]
    fn parse(text: GString, source: GString) -> VarDictionary {
        match parse_table(&text.to_string()) {
            Ok(table) => to_dictionary(&table),
            Err(e) => {
                godot_error!("TOML {source} не разобран: {e}");
                VarDictionary::new()
            }
        }
    }
}

/// Корневая таблица TOML-текста; ошибка — текстом с местом.
fn parse_table(text: &str) -> Result<toml::Table, String> {
    text.parse::<toml::Table>().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::parse_table;

    #[test]
    fn parses_sections_and_arrays() {
        let table = parse_table("a = 1\n[sets.doors]\nclasses = [\"Door\"]\n").unwrap();
        assert_eq!(table["a"].as_integer(), Some(1));
        let classes = table["sets"]["doors"]["classes"].as_array().unwrap();
        assert_eq!(classes[0].as_str(), Some("Door"));
    }

    #[test]
    fn broken_text_is_an_error_with_place() {
        let error = parse_table("[sets\nclasses = 1").unwrap_err();
        assert!(error.contains("line 1"), "{error}");
    }
}
