//! Команда агенту на кадр («Такт»): ядро решает, `Guard` в Godot исполняет — навигация,
//! `move_and_slide`, поворот, значок тревоги. Решений охранник в Godot не принимает.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::ai::brain::GuardIntent;
use crate::awareness::{AwarenessSnapshot, AwarenessState};

/// Что показывает охранник: фаза и заполнение значка тревоги.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AgentDisplay {
    pub awareness: AwarenessState,
    pub suspicion: f32,
}

impl AgentDisplay {
    pub fn of(snapshot: &AwarenessSnapshot) -> Self {
        Self {
            awareness: snapshot.state,
            suspicion: snapshot.suspicion,
        }
    }
}

impl Default for AgentDisplay {
    fn default() -> Self {
        Self {
            awareness: AwarenessState::Unaware,
            suspicion: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AgentCommand {
    /// Куда идти; `None` — стоять.
    pub move_to: Option<Vec3>,
    /// Скорость, м/с.
    pub speed: f32,
    /// Куда смотреть; `None` — по направлению движения.
    pub look_at: Option<Vec3>,
    /// Скорость поворота, °/с.
    pub turn_speed: f32,
    /// Агент схватил нарушителя на этом такте.
    pub catch_intruder: bool,
    pub display: AgentDisplay,
}

impl AgentCommand {
    /// Стоять на месте: мозгу нечего решать (нет профиля поведения) — охранник не доигрывает
    /// устаревшую команду.
    pub fn idle(display: AgentDisplay) -> Self {
        Self {
            display,
            ..Self::default()
        }
    }

    /// Команда из намерения мозга. Крик в команду не входит: его порождает ядро событием.
    pub fn from_intent(intent: &GuardIntent, display: AgentDisplay) -> Self {
        Self {
            move_to: intent.move_target,
            speed: intent.speed,
            look_at: intent.look_at,
            turn_speed: intent.turn_speed,
            catch_intruder: intent.catch_intruder,
            display,
        }
    }
}
