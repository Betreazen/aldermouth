//! Зрение: геометрия конусов и скорость набора подозрения.
//!
//! Проверка разбита на две стадии, чтобы не тратить лучи впустую:
//! 1. [`zone_gain`]: чистая геометрия, попадает ли точка цели в какую-то зону зрения;
//! 2. луч прямой видимости пускает движок, и только для точек с ненулевым усилением;
//! 3. [`sight_rate`] складывает видимые точки в скорость набора подозрения.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::config::VisionTuning;

/// Глаза наблюдателя: положение и направление взгляда (единичный вектор).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Eye {
    pub position: Vec3,
    pub forward: Vec3,
}

/// Усиление зрения для точки: подозрение в секунду при полной видимости. 0 — точка вне всех зон.
///
/// Зоны:
/// - ближний конус: широкий, постоянное сильное усиление;
/// - дальний конус: узкий, усиление линейно падает от ближней границы к дальней;
/// - периферия: вплотную со всех сторон, «чувствует спиной».
pub fn zone_gain(tuning: &VisionTuning, eye: &Eye, point: Vec3) -> f32 {
    let offset = point - eye.position;
    let distance = offset.length();
    if distance <= f32::EPSILON {
        return tuning.near_gain.max(tuning.peripheral_gain);
    }
    let angle = eye.forward.angle_between(offset / distance).to_degrees();

    let near = if distance <= tuning.near_range && angle <= tuning.near_half_angle_deg {
        tuning.near_gain
    } else {
        0.0
    };

    let far = if distance <= tuning.far_range && angle <= tuning.far_half_angle_deg {
        let span = (tuning.far_range - tuning.near_range).max(f32::EPSILON);
        let falloff = 1.0 - ((distance - tuning.near_range).max(0.0) / span);
        tuning.far_gain * falloff.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let peripheral = if distance <= tuning.peripheral_range {
        tuning.peripheral_gain
    } else {
        0.0
    };

    near.max(far).max(peripheral)
}

/// Точка цели, прошедшая проверку прямой видимости.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisibleSample {
    pub gain: f32,
    pub weight: f32,
}

/// Скорость набора подозрения (ед./с) по видимым точкам цели.
///
/// Каждая точка вносит `gain × weight / сумма весов`. Итог умножается на заметность цели (`exposure`):
/// присевшего видно хуже, бегущего лучше.
pub fn sight_rate(visible: &[VisibleSample], total_weight: f32, exposure: f32) -> f32 {
    if total_weight <= 0.0 {
        return 0.0;
    }
    let weighted: f32 = visible.iter().map(|s| s.gain * s.weight).sum();
    weighted / total_weight * exposure.max(0.0)
}

/// Доля видимой «площади» цели в [0, 1]: сумма весов видимых точек к общей сумме.
pub fn visible_fraction(visible: &[VisibleSample], total_weight: f32) -> f32 {
    if total_weight <= 0.0 {
        return 0.0;
    }
    (visible.iter().map(|s| s.weight).sum::<f32>() / total_weight).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuning() -> VisionTuning {
        VisionTuning {
            near_range: 8.0,
            near_half_angle_deg: 60.0,
            near_gain: 2.0,
            far_range: 20.0,
            far_half_angle_deg: 30.0,
            far_gain: 1.0,
            peripheral_range: 1.5,
            peripheral_gain: 0.5,
            wide_range: 12.0,
            wide_half_angle_deg: 75.0,
        }
    }

    fn eye() -> Eye {
        Eye {
            position: Vec3::ZERO,
            forward: Vec3::NEG_Z,
        }
    }

    #[test]
    fn sees_in_front_within_near_cone() {
        assert_eq!(zone_gain(&tuning(), &eye(), Vec3::new(0.0, 0.0, -5.0)), 2.0);
    }

    #[test]
    fn far_cone_falls_off_with_distance() {
        let t = tuning();
        let close = zone_gain(&t, &eye(), Vec3::new(0.0, 0.0, -10.0));
        let distant = zone_gain(&t, &eye(), Vec3::new(0.0, 0.0, -19.0));
        assert!(close > distant && distant > 0.0);
    }

    #[test]
    fn far_cone_is_narrow() {
        // 45° в сторону на 12 м: вне ближнего (по дальности) и вне дальнего (по углу).
        let p = Vec3::new(12.0 * 0.707, 0.0, -12.0 * 0.707);
        assert_eq!(zone_gain(&tuning(), &eye(), p), 0.0);
    }

    #[test]
    fn does_not_see_behind_except_peripheral() {
        assert_eq!(zone_gain(&tuning(), &eye(), Vec3::new(0.0, 0.0, 5.0)), 0.0);
        assert_eq!(zone_gain(&tuning(), &eye(), Vec3::new(0.0, 0.0, 1.0)), 0.5);
    }

    #[test]
    fn rate_scales_with_visible_part_and_exposure() {
        let all = [
            VisibleSample {
                gain: 2.0,
                weight: 0.5,
            },
            VisibleSample {
                gain: 2.0,
                weight: 0.5,
            },
        ];
        let half = [VisibleSample {
            gain: 2.0,
            weight: 0.5,
        }];
        assert_eq!(sight_rate(&all, 1.0, 1.0), 2.0);
        assert_eq!(sight_rate(&half, 1.0, 1.0), 1.0);
        assert_eq!(sight_rate(&all, 1.0, 0.5), 1.0);
        assert_eq!(visible_fraction(&half, 1.0), 0.5);
    }
}
