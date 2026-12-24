//! Ошибки ядра.

use thiserror::Error;

pub type ConfigResult<T> = Result<T, ConfigError>;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    #[error("не удалось прочитать настройки «{domain}»: {reason}")]
    Read { domain: String, reason: String },

    #[error("ошибка в файле настроек «{domain}»: {reason}")]
    Parse { domain: String, reason: String },

    #[error("недопустимые настройки:\n  - {}", .0.join("\n  - "))]
    Invalid(Vec<String>),

    /// Настройки не переводятся в дерево TOML для доступа по пути. Ошибка в коде ядра, не в данных.
    #[error("настройки не переводятся в дерево для доступа по пути: {0}")]
    Tree(String),

    #[error("неизвестный {kind}: «{id}»")]
    UnknownId { kind: &'static str, id: String },
}
