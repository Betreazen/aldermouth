//! # stealth_godot
//!
//! Тонкий слой GDExtension над `stealth_core`. Регистрирует в Godot:
//! - `GameConfig` — настройки с доступом по пути;
//! - `WorldHost` — мир ядра: такт с восприятием и мозгом охраны, пакет поз, команды агентам,
//!   команды и события;
//! - `TraversalSolver` — телепорт, уступы, ступени, кривые перемещений и проверки места;
//! - `TakedownSolver` — одна проверка тихого убийства и коды причин;
//! - `LevelData` — проверенные данные уровня;
//! - `TomlDocument` — разбор TOML без схемы ядра (отладочные таблицы GDScript: наборы `--focus`);
//! - `ViewFeel` — ощущения камеры;
//! - `PlayerStepInput`, `PlayerStepView`, `PlayerReportView` — граница кадра игрока с миром
//!   (`WorldHost.player_step`, `WorldHost.report_player_pose`).
//!
//! Правило слоя: никакой игровой логики, только перевод типов и доступ к движку.

// Макрос `#[class(init)]` gdext генерирует `base: base`; это не наш код.
#![allow(clippy::redundant_field_names)]

mod actors;
mod config;
mod convert;
mod level;
mod player_frame;
mod takedown;
mod toml_document;
mod traversal;
mod variant_convert;
mod world_host;

/// Точка входа GDExtension. `unsafe impl` требует сам контракт gdext; своих небезопасных операций
/// в крейте нет, поэтому разрешение ограничено этим модулем.
#[allow(unsafe_code)]
mod entry {
    use godot::prelude::*;

    struct StealthExtension;

    #[gdextension]
    unsafe impl ExtensionLibrary for StealthExtension {}
}
