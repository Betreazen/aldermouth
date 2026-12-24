//! # stealth_core
//!
//! Правила стелс-игры без зависимости от движка: восприятие, тревога, поведение охраны, телепорт,
//! уступы, передвижение, ступени, ощущения камеры, шум и тихое убийство. Все числа приходят из
//! настроек ([`config`]).
//!
//! Слой Godot (`stealth_godot`) только переводит типы движка в типы ядра и обратно, а мир для
//! перемещений предоставляет через трейт [`traversal::SpatialQuery`].

pub mod ai;
pub mod body;
pub mod challenge;
pub mod data;
pub mod error;
pub mod level;
pub mod mission;
pub mod perception;
pub mod player;
pub mod util;
pub mod world;

// Старые пути сохранены реэкспортом; новые модули пишутся по новым путям.
pub use ai::brain as guard_brain;
pub use data::config;
pub use perception::{awareness, hearing, noise, vision};
pub use player::{abilities, activity, locomotion, moves, takedown, traversal, view_feel};
pub use util::{rng, scheduler};

#[cfg(test)]
mod golden;
#[cfg(test)]
use util::test_support;

pub use config::GameTuning;
pub use error::{ConfigError, ConfigResult};
/// Математика ядра. Реэкспорт, чтобы слой движка не расходился с ядром в версии `glam`.
pub use glam;
