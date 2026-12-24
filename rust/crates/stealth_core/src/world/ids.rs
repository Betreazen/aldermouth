//! Идентификаторы мира.
//!
//! - `ContentId` — id из данных уровня (`"sergeant"`, `"mansion.d4"`); на него ссылаются
//!   сохранения, трек и сообщения об ошибках.
//! - `ArchetypeId` — архетип охранника из `guards.toml`.
//! - `AgentIndex` — индекс агента в `World`, только на время работы.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Строковый id из данных: сравнивается редко, поэтому без таблицы строк.
macro_rules! string_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Box<str>);

        impl $name {
            pub fn new(id: impl Into<Box<str>>) -> Self {
                Self(id.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

string_id!(
    /// Id объекта из данных уровня (агент, дверь, колокол; подкрепление — `"bell_yard.r2"`).
    ContentId
);

string_id!(
    /// Архетип охранника из `guards.toml`.
    ArchetypeId
);

/// Индекс агента в `World`. Агенты внутри миссии не удаляются, а сброс района и загрузка создают
/// новый `World`, поэтому поколение у индекса не нужно. Агент в сохранении записан под
/// своим `ContentId`, а индекс — это его место в порядке появления.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AgentIndex(u32);

impl AgentIndex {
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for AgentIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_id_serializes_as_plain_string() {
        let id = ContentId::new("mansion.d4");
        assert_eq!(serde_json::to_string(&id).expect("json"), "\"mansion.d4\"");
        assert_eq!(id.as_str(), "mansion.d4");
        assert_eq!(id.to_string(), "mansion.d4");
    }

    #[test]
    fn agent_index_serializes_as_number() {
        let index = AgentIndex::new(3);
        assert_eq!(index.get(), 3);
        assert_eq!(serde_json::to_string(&index).expect("json"), "3");
    }
}
