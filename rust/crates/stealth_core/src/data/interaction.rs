//! Взаимодействие (`interaction.toml`): как Godot выбирает объект в фокусе героя.
//! Правило «можно ли» — в ядре (`world::interact`); здесь только дальность и угол выбора.

use serde::{Deserialize, Serialize};

use super::validate::{Scope, Validate};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionTuning {
    pub focus: FocusTuning,
}

/// Объект в фокусе (`InteractionService`): сначала луч взгляда, иначе ближайший в конусе.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FocusTuning {
    /// Дальность от глаз до объекта, м.
    pub max_distance: f32,
    /// Полуугол конуса вокруг взгляда, градусы.
    pub cone_deg: f32,
}

/// Наибольший полуугол конуса: дальше 90° объект уже не «впереди».
const MAX_CONE_DEG: f32 = 90.0;

impl Validate for InteractionTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        let mut sf = s.scope("focus");
        sf.positive("max_distance", self.focus.max_distance);
        sf.angle("cone_deg", self.focus.cone_deg, MAX_CONE_DEG);
    }
}
