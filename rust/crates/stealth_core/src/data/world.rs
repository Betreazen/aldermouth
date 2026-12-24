//! Мир (`world.toml`): двери.

use serde::{Deserialize, Serialize};

use super::validate::{Scope, Validate};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorldTuning {
    pub doors: DoorTuning,
}

/// Двери: открывает их команда охранника, закрывает ядро (`World.doors`).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DoorTuning {
    /// Через сколько секунд времени мира после конца удержания открытая дверь закрывается сама
    /// `f64`: таймер мира.
    pub auto_close_after: f64,
    /// Живой охранник или герой ближе этого (по 3D) держит дверь открытой, м.
    pub hold_radius: f32,
    /// Полоса этажа: держат дверь только те, чьи ступни (и тела) по высоте не дальше этого от
    /// порога, м. Меньше расстояния между соседними полами, иначе дверь держали бы этажом выше.
    pub hold_height: f32,
    /// Время хода створки при открытии и закрытии, с — одно для героя и охраны. Створку
    /// ведёт Godot; герой во время хода не стоит, повторное F разворачивает створку.
    pub open_time: f32,
    /// Створка ближе этого угла к закрытой — в проёме: её коллизия перекрывает проход, зрение и слух
    /// градусы. Дальше — проём свободен. Коллизию по углу ведёт Godot (`Door`).
    pub blocking_angle_deg: f32,
}

/// Наибольший угол «створка в проёме»: дальше 90° створка уже вдоль стены.
const MAX_BLOCKING_ANGLE_DEG: f32 = 90.0;

impl Validate for WorldTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        let d = &self.doors;
        let mut sd = s.scope("doors");
        if !(d.auto_close_after.is_finite() && d.auto_close_after > 0.0) {
            sd.fail(
                "auto_close_after",
                format!("должно быть > 0, сейчас {}", d.auto_close_after),
            );
        }
        sd.non_negative("hold_radius", d.hold_radius);
        sd.non_negative("hold_height", d.hold_height);
        sd.positive("open_time", d.open_time);
        sd.angle(
            "blocking_angle_deg",
            d.blocking_angle_deg,
            MAX_BLOCKING_ANGLE_DEG,
        );
    }
}
