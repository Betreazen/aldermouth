//! Лампы (`lamps.toml`): числа света, от которых зависит стелс, по id пресета лампы.
//!
//! Рендер (светильник в Godot) и «тьма» в ядре берут дальность, силу и затухание отсюда, поэтому
//! картинка и правило не расходятся. Вид лампы (цвет, туман, блик, смещение) — в ресурсе
//! `LampPreset`; расстояния затухания картинки — в пресете графики.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::validate::{Scope, Validate};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LampTuning {
    /// Пресеты по id; id совпадает с именем ресурса `LampPreset` и с `preset` в `lights.toml`.
    pub presets: BTreeMap<String, LampStats>,
}

/// Числа одной лампы.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LampStats {
    /// Дальность света, м: дальше лампа не освещает.
    pub reach: f32,
    /// Сила света (энергия источника Godot).
    pub energy: f32,
    /// Показатель затухания с расстоянием (`omni_attenuation` Godot): 1 — физичное, больше — резче.
    pub attenuation: f32,
    /// Ориентир: дальность затухания только для вида, м — лампа видна издалека. Освещённость
    /// для стелса считается по `reach`, как у всех. Нет — обычная лампа (затухание из пресета графики).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landmark_view_range: Option<f32>,
}

impl Validate for LampTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        if self.presets.is_empty() {
            s.fail("presets", "нужен хотя бы один пресет лампы");
        }
        for (id, lamp) in &self.presets {
            let mut sp = s.scope(&format!("presets.{id}"));
            sp.positive("reach", lamp.reach);
            sp.non_negative("energy", lamp.energy);
            sp.positive("attenuation", lamp.attenuation);
            if let Some(view) = lamp.landmark_view_range {
                sp.at_least("landmark_view_range", view, lamp.reach);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Validator;
    use crate::test_support::tuning;

    fn problems(lamps: &LampTuning) -> Vec<String> {
        let mut v = Validator::default();
        lamps.validate(&mut v.scope("lamps"));
        match v.finish() {
            Ok(()) => Vec::new(),
            Err(crate::ConfigError::Invalid(list)) => list,
            Err(e) => panic!("{e}"),
        }
    }

    /// Поставляемые лампы: пресеты набора уровня и все пресеты замороженной гавани.
    #[test]
    fn shipped_lamps_cover_every_preset_in_use() {
        let t = tuning();
        for id in [
            "street_lamp",
            "wall_lantern",
            "gas_lamp",
            "gate",
            "terrace",
            "terrace_side",
            "ship_lantern",
            "clock",
        ] {
            assert!(t.lamp(id).is_ok(), "нет лампы {id}");
        }
        assert!(t.lamp("ghost").is_err());
    }

    #[test]
    fn non_positive_reach_and_empty_list_are_errors() {
        let mut lamps = tuning().lamps.clone();
        lamps.presets.get_mut("street_lamp").unwrap().reach = 0.0;
        lamps.presets.get_mut("wall_lantern").unwrap().energy = f32::NAN;
        let list = problems(&lamps);
        assert!(
            list.iter()
                .any(|p| p.contains("lamps.presets.street_lamp.reach")),
            "{list:?}"
        );
        assert!(
            list.iter()
                .any(|p| p.contains("lamps.presets.wall_lantern.energy")),
            "{list:?}"
        );
        let empty = LampTuning {
            presets: BTreeMap::new(),
        };
        assert!(problems(&empty).iter().any(|p| p.contains("presets")));
    }

    /// Ориентир: дальность вида не короче дальности света; без признака — обычная лампа.
    #[test]
    fn landmark_view_range_is_optional_and_not_shorter_than_reach() {
        let text = "[presets.a]\nreach = 10.0\nenergy = 1.0\nattenuation = 1.0\n\
                    landmark_view_range = 150.0\n[presets.b]\nreach = 9.0\nenergy = 1.0\n\
                    attenuation = 1.0\n";
        let mut lamps: LampTuning = toml::from_str(text).unwrap();
        assert_eq!(lamps.presets["a"].landmark_view_range, Some(150.0));
        assert_eq!(lamps.presets["b"].landmark_view_range, None);
        assert!(problems(&lamps).is_empty());
        lamps.presets.get_mut("a").unwrap().landmark_view_range = Some(5.0);
        let list = problems(&lamps);
        assert!(
            list.iter()
                .any(|p| p.contains("presets.a.landmark_view_range")),
            "{list:?}"
        );
    }

    #[test]
    fn unknown_field_is_a_parse_error() {
        let text = "[presets.a]\nreach = 1.0\nenergy = 1.0\nattenuation = 1.0\nrange = 2.0\n";
        assert!(toml::from_str::<LampTuning>(text).is_err());
    }
}
