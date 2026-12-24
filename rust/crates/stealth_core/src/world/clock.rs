//! Часы мира: номер такта, время мира (с замедлением) и реальное время.
//!
//! Таймеры ИИ, перезарядки и ожидания считаются по времени мира. Масштаб времени задают источники
//! замедлений; Godot замедляет физику сам, и такт получает уже уменьшенный шаг мира.

use serde::{Deserialize, Serialize};

/// Номер такта мира, с 1 для первого такта.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Tick(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
#[error("шаг такта должен быть конечным и неотрицательным: мир {world} с, реальный {real} с")]
pub struct TickDeltaError {
    pub world: f64,
    pub real: f64,
}

/// Шаг такта, с: время мира и реальное. Создаётся только проверенным; в сохранение не входит
/// (такт его не хранит), поэтому и не читается из файла в обход проверки. Хранится в `f64`, как шаг
/// физики Godot: время мира — та же сумма шагов, по которой восприятие считает время обновлений.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickDelta {
    world: f64,
    real: f64,
}

impl TickDelta {
    pub fn new(world: f64, real: f64) -> Result<Self, TickDeltaError> {
        let valid = |dt: f64| dt.is_finite() && dt >= 0.0;
        if valid(world) && valid(real) {
            Ok(Self { world, real })
        } else {
            Err(TickDeltaError { world, real })
        }
    }

    /// Шаг без замедления: время мира идёт как реальное.
    pub fn unscaled(dt: f64) -> Result<Self, TickDeltaError> {
        Self::new(dt, dt)
    }

    pub const fn world(self) -> f64 {
        self.world
    }

    /// Шаг мира для правил, которые считают в `f32` (восприятие, мозг) — как прежде `delta as f32`
    /// в Godot.
    pub fn world_f32(self) -> f32 {
        self.world as f32
    }

    pub const fn real(self) -> f64 {
        self.real
    }
}

/// Время копится в `f64`: за часы игры `f32` потерял бы доли миллисекунды.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SimClock {
    tick: Tick,
    world_time: f64,
    real_time: f64,
}

impl SimClock {
    pub fn advance(&mut self, delta: TickDelta) {
        self.tick = Tick(self.tick.0 + 1);
        self.world_time += delta.world;
        self.real_time += delta.real;
    }

    /// Номер последнего такта (0 — тактов ещё не было).
    pub const fn tick(&self) -> Tick {
        self.tick
    }

    /// Время мира, с.
    pub const fn world_time(&self) -> f64 {
        self.world_time
    }

    /// Реальное время, с.
    pub const fn real_time(&self) -> f64 {
        self.real_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_counts_ticks_and_both_times() {
        let mut clock = SimClock::default();
        clock.advance(TickDelta::new(0.5, 1.0).expect("шаг"));
        clock.advance(TickDelta::unscaled(0.25).expect("шаг"));
        assert_eq!(clock.tick(), Tick(2));
        assert_eq!(clock.world_time(), 0.75);
        assert_eq!(clock.real_time(), 1.25);
    }

    #[test]
    fn bad_delta_is_rejected() {
        assert!(TickDelta::new(-0.1, 0.1).is_err());
        assert!(TickDelta::new(0.1, f64::NAN).is_err());
        assert!(TickDelta::unscaled(f64::INFINITY).is_err());
        assert!(TickDelta::unscaled(0.0).is_ok());
    }
}
