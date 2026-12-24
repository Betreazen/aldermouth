//! Данные: загрузка и проверка настроек из TOML.

pub mod config;
pub mod validate;

// Домены настроек: один файл `game/data/tuning/<домен>.toml` — один модуль.
pub mod abilities;
pub mod guards;
pub mod interaction;
pub mod lamps;
pub mod noise;
pub mod perception;
pub mod player;
pub mod simulation;
pub mod world;

#[cfg(test)]
mod error_texts;
