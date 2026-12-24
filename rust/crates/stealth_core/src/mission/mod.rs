//! Миссия уровня (М17): определение из проверенного `mission.toml` ([`Mission`]) и
//! состояние в `World` ([`MissionState`]).
//!
//! Цели проверяются по состоянию мира в конце такта: устранение — агент-цель убит (`Kill`, любая
//! причина; оглушение не считается), «дойти» — капсула игрока касается коробки области.
//! Триггеры смотрят на события такта по порядку `seq`. Порядок всего — порядок файла (`Vec`),
//! флаги — `BTreeSet`: повтор прогона даёт те же события.

mod build;
mod state;

use glam::Vec3;
use serde::Serialize;

pub(crate) use build::{area, extraction};
pub use state::MissionState;
pub(crate) use state::MissionView;

use crate::world::ContentId;

/// Определение миссии: цели и триггеры по порядку файла.
#[derive(Debug, Clone, PartialEq)]
pub struct Mission {
    pub id: ContentId,
    pub objectives: Vec<ObjectiveDef>,
    pub triggers: Vec<TriggerDef>,
}

/// Цель миссии.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectiveDef {
    pub id: ContentId,
    /// Обязательная: миссия выполнена, когда выполнены все обязательные (побочная).
    pub required: bool,
    /// Индексы целей выше по списку, после которых открывается эта.
    pub requires: Vec<usize>,
    pub goal: Goal,
}

/// Что нужно сделать. Новый вид — код ядра, это редко.
#[derive(Debug, Clone, PartialEq)]
pub enum Goal {
    /// Убить агента с этим id (`AgentDown { kind: Kill }`, любая причина).
    Eliminate { target: ContentId },
    /// Дойти до области: капсула игрока касается её коробки.
    Reach { area: Area },
}

/// Область уровня: коробка в мировых координатах.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    pub id: ContentId,
    pub min: Vec3,
    pub max: Vec3,
}

/// Триггер: событие ядра с фильтром → действия по порядку.
#[derive(Debug, Clone, PartialEq)]
pub struct TriggerDef {
    pub on: TriggerEvent,
    pub actions: Vec<MissionAction>,
}

/// Событие триггера.
#[derive(Debug, Clone, PartialEq)]
pub enum TriggerEvent {
    /// Агент с этим id выведен из строя (любой вид и причина).
    AgentDown { agent: ContentId },
}

/// Действие триггера. Набор растёт по одному, когда в данных появляется случай.
#[derive(Debug, Clone, PartialEq)]
pub enum MissionAction {
    /// Поднять флаг миссии.
    SetFlag(String),
}

/// Состояние цели.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveStatus {
    /// Ждёт целей из `requires`.
    Locked,
    /// Открыта: выполняется по своему условию.
    Active,
    /// Выполнена; больше не меняется.
    Done,
}

impl ObjectiveStatus {
    /// Код для Godot (`WorldHost.OBJECTIVE_*`).
    pub const fn code(self) -> i64 {
        match self {
            Self::Locked => 0,
            Self::Active => 1,
            Self::Done => 2,
        }
    }
}

/// Тело игрока для цели «дойти»: вертикальная капсула от ступней.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerCapsule {
    pub feet: Vec3,
    pub radius: f32,
    pub height: f32,
}

impl PlayerCapsule {
    /// Капсула касается коробки: по горизонтали круг радиуса пересекает прямоугольник, по
    /// вертикали отрезки роста и коробки перекрываются. Скругление торцов не учитывается: оно меньше
    /// радиуса и для зоны в рост человека не важно.
    pub fn touches(&self, min: Vec3, max: Vec3) -> bool {
        let dx = (min.x - self.feet.x).max(0.0).max(self.feet.x - max.x);
        let dz = (min.z - self.feet.z).max(0.0).max(self.feet.z - max.z);
        let vertical = self.feet.y <= max.y && self.feet.y + self.height >= min.y;
        vertical && dx * dx + dz * dz <= self.radius * self.radius
    }
}

#[cfg(test)]
mod tests;
