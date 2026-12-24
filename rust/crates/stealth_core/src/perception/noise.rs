//! Шум: события, которые слышат охранники.
//!
//! Шум описывается радиусом слышимости. Это понятная геймдизайнеру величина: «бег слышно за 11 м».
//! Слушатель сам решает, что услышал, с учётом своей чувствительности и стен (см. [`crate::hearing`]).
//!
//! Виды шума — только перечисление [`NoiseEvent`]: неизвестного вида не бывает.
//! У каждого подозрительного вида есть класс угрозы (`noise.toml` → `[threat]`). Минорный звук (шаги,
//! приземление) — это «что-то»: охранник оборачивается и может пойти проверить, но тревогу и поиск
//! звук не поднимает. Мажорный (падение тела) — это «кто-то»: осознанный риск.

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Класс угрозы подозрительного шума.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseThreat {
    /// «Что-то»: подозрение не выше `minor_cap`, внимание переключается не чаще `refocus_interval`.
    Minor,
    /// «Кто-то»: может довести до поиска.
    Major,
}

impl NoiseThreat {
    /// Числовой код для передачи в Godot (`WorldHost.THREAT_*`). Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Minor => 0,
            Self::Major => 1,
        }
    }
}

/// Что означает шум для слушателя.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum NoiseMeaning {
    /// Подозрительный звук: шаги, падение, возня. Слушатель идёт проверить источник. Вид шума
    /// нужен слуху: у шага игрока свой спад ([`crate::hearing::suspicion_from`]).
    Suspicious {
        threat: NoiseThreat,
        event: NoiseEvent,
    },
    /// Тревога от союзника: крик «нарушитель там». Несёт место, где видели нарушителя.
    Alarm { intruder_at: Vec3 },
}

/// Единичное шумовое событие в мире.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Noise {
    pub position: Vec3,
    pub radius: f32,
    pub meaning: NoiseMeaning,
}

/// Вид шума. Имя варианта в `snake_case` — ключ в `noise.toml` (`[events]`, `[threat]`) и ключ
/// звука. Новый вид — вариант здесь, радиус и класс в `noise.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseEvent {
    Takedown,
    BlinkArrival,
    BodyFall,
    /// Крик тревоги охранника. Командой не приходит: его порождает правило охраны.
    Shout,
    /// Шаг игрока. Радиус — по виду шага (`[footsteps]`).
    Footstep,
    /// Приземление игрока. Радиус — по высоте падения (`[landing]`).
    Landing,
    /// Скрежет подката (`[slide]`).
    Slide,
    /// Герой открыл или закрыл дверь обычной походкой: ход, бег трусцой, стоя.
    DoorOpen,
    /// Герой открыл или закрыл дверь в приседе или медленным шагом: тише, но не бесшумно.
    DoorOpenQuiet,
    /// Хлопок: дверь открыли или закрыли на рывке, «кто-то».
    DoorSlam,
    /// Тело положили тихо на пол или на уступ: минорный, тише плеска.
    BodyDropSoft,
    /// Тело бросили, в том числе в воду: «кто-то».
    BodyThrow,
    /// Тело опустили в воду: плеск, минорный.
    BodyWaterSoft,
    /// Тело упало с высоты `carry.loud_drop_height` и выше: сброшено с уступа или крыши.
    BodyFallHigh,
}

impl NoiseEvent {
    /// Все виды по порядку кодов: код — индекс в этом списке.
    pub const ALL: [Self; 14] = [
        Self::Takedown,
        Self::BlinkArrival,
        Self::BodyFall,
        Self::Shout,
        Self::Footstep,
        Self::Landing,
        Self::Slide,
        Self::DoorOpen,
        Self::DoorOpenQuiet,
        Self::DoorSlam,
        Self::BodyDropSoft,
        Self::BodyThrow,
        Self::BodyWaterSoft,
        Self::BodyFallHigh,
    ];

    /// Числовой код для передачи в Godot (`WorldHost.NOISE_*`). Порядок стабилен.
    pub const fn code(self) -> i64 {
        self as i64
    }

    /// Вид по коду из Godot. `None` — неизвестный код.
    pub fn from_code(code: i64) -> Option<Self> {
        usize::try_from(code)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
    }

    /// Ключ вида в файле настроек и в ключах звука.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Takedown => "takedown",
            Self::BlinkArrival => "blink_arrival",
            Self::BodyFall => "body_fall",
            Self::Shout => "shout",
            Self::Footstep => "footstep",
            Self::Landing => "landing",
            Self::Slide => "slide",
            Self::DoorOpen => "door_open",
            Self::DoorOpenQuiet => "door_open_quiet",
            Self::DoorSlam => "door_slam",
            Self::BodyDropSoft => "body_drop_soft",
            Self::BodyThrow => "body_throw",
            Self::BodyWaterSoft => "body_water_soft",
            Self::BodyFallHigh => "body_fall_high",
        }
    }

    /// Радиус задан в `noise.toml` → `[events]`. У шумов тела игрока радиус считает модель
    /// передвижения (`[footsteps]`, `[slide]`, `[landing]`).
    pub const fn has_event_radius(self) -> bool {
        matches!(
            self,
            Self::Takedown
                | Self::BlinkArrival
                | Self::BodyFall
                | Self::Shout
                | Self::DoorOpen
                | Self::DoorOpenQuiet
                | Self::DoorSlam
                | Self::BodyDropSoft
                | Self::BodyThrow
                | Self::BodyWaterSoft
                | Self::BodyFallHigh
        )
    }

    /// Шум движения героя: шаг и скрежет подката. Слух даёт ему пол у края радиуса
    /// (`hearing.movement_edge_gain`). Приземление сюда не входит: его не меняет. Список без `_`:
    /// новый вид шума требует решить, шум ли это движения.
    pub const fn is_hero_movement(self) -> bool {
        match self {
            Self::Footstep | Self::Slide => true,
            Self::Takedown
            | Self::BlinkArrival
            | Self::BodyFall
            | Self::Shout
            | Self::Landing
            | Self::DoorOpen
            | Self::DoorOpenQuiet
            | Self::DoorSlam
            | Self::BodyDropSoft
            | Self::BodyThrow
            | Self::BodyWaterSoft
            | Self::BodyFallHigh => false,
        }
    }

    /// Шум — подозрительный звук (с классом угрозы), а не крик тревоги.
    pub const fn is_suspicious(self) -> bool {
        !matches!(self, Self::Shout)
    }
}

/// Все подозрительные виды: каждому `noise.toml` → `[threat]` обязан задать класс угрозы.
pub fn suspicious() -> impl Iterator<Item = NoiseEvent> {
    NoiseEvent::ALL.into_iter().filter(|e| e.is_suspicious())
}

/// Радиус шума от приземления по высоте падения от вершины полёта, м. `None`, если приземление
/// бесшумное (обычный прыжок на тот же уровень).
pub fn landing_radius(tuning: &crate::config::LandingTuning, fall_height: f32) -> Option<f32> {
    let excess = fall_height - tuning.min_fall_height;
    if excess <= 0.0 {
        return None;
    }
    let radius = (excess * tuning.radius_per_meter).min(tuning.max_radius);
    (radius > 0.0).then_some(radius)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::config::LandingTuning;

    const LANDING: LandingTuning = LandingTuning {
        min_fall_height: 4.0,
        radius_per_meter: 2.0,
        max_radius: 10.0,
    };

    #[test]
    fn soft_landing_is_silent() {
        assert_eq!(landing_radius(&LANDING, 3.9), None);
    }

    #[test]
    fn hard_landing_grows_with_height_and_is_capped() {
        assert_eq!(landing_radius(&LANDING, 5.0), Some(2.0));
        assert_eq!(landing_radius(&LANDING, 100.0), Some(10.0));
    }

    #[test]
    fn codes_are_positions_in_all() {
        for (i, e) in NoiseEvent::ALL.into_iter().enumerate() {
            assert_eq!(e.code(), i64::try_from(i).expect("код"));
            assert_eq!(NoiseEvent::from_code(e.code()), Some(e));
        }
        assert_eq!(NoiseEvent::from_code(-1), None);
        let past_end = i64::try_from(NoiseEvent::ALL.len()).expect("длина");
        assert_eq!(NoiseEvent::from_code(past_end), None);
    }

    /// Прежние строковые виды шума (GDScript, `noise.toml`, ключи звука) — ровно имена
    /// вариантов: переименования в данных нет.
    #[test]
    fn former_string_kinds_are_exactly_the_keys() {
        let keys: BTreeSet<&str> = NoiseEvent::ALL.into_iter().map(NoiseEvent::key).collect();
        let former = BTreeSet::from([
            "footstep",
            "landing",
            "slide",
            "takedown",
            "blink_arrival",
            "body_fall",
            "shout",
            "door_open",
            "door_open_quiet",
            "door_slam",
            "body_drop_soft",
            "body_throw",
            "body_water_soft",
            "body_fall_high",
        ]);
        assert_eq!(keys, former);
        for e in NoiseEvent::ALL {
            let json = serde_json::to_string(&e).expect("serde");
            assert_eq!(json, format!("\"{}\"", e.key()), "serde и key() совпадают");
        }
    }

    #[test]
    fn only_shout_is_not_suspicious() {
        let loud: Vec<_> = NoiseEvent::ALL
            .into_iter()
            .filter(|e| !e.is_suspicious())
            .collect();
        assert_eq!(loud, [NoiseEvent::Shout]);
        assert_eq!(suspicious().count(), NoiseEvent::ALL.len() - 1);
    }
}
