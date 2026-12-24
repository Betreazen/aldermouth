//! Симуляция (`simulation.toml`): бюджет обновлений восприятия.

use serde::{Deserialize, Serialize};

use super::validate::{Scope, Validate};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationTuning {
    pub perception: PerceptionBudget,
}

/// Бюджет восприятия: как часто обновлять наблюдателей и сколько лучей пускать за такт.
///
/// Частота не падает с числом агентов: все потолки — предохранители выше худшего случая,
/// а не правило поведения.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PerceptionBudget {
    pub sensor_update_hz: f32,
    pub max_sensor_updates_per_tick: u32,
    /// Потолок лучей зрения ядра за такт. Свой у каждого канала: исчерпанный слух не слепит
    /// зрение. Старый `StealthDirector` потолки лучей не читает.
    pub max_vision_rays_per_tick: u32,
    /// Потолок лучей глушения звука ядра за такт.
    pub max_hearing_rays_per_tick: u32,
}

impl Validate for SimulationTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        let p = &self.perception;
        let mut sp = s.scope("perception");
        sp.positive("sensor_update_hz", p.sensor_update_hz);
        if p.max_sensor_updates_per_tick == 0 {
            sp.fail("max_sensor_updates_per_tick", "должно быть ≥ 1");
        }
        for (name, cap) in [
            ("max_vision_rays_per_tick", p.max_vision_rays_per_tick),
            ("max_hearing_rays_per_tick", p.max_hearing_rays_per_tick),
        ] {
            if cap == 0 {
                sp.fail(name, "должно быть ≥ 1");
            }
        }
    }
}
