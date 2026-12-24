//! Исполнитель проверки: замереть → подойти → осмотреться → ждать, пока успокоится.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::{BrainInput, GuardIntent, GuardMode, arrived, idle};
use crate::config::BehaviourProfile;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Phase {
    /// Замер и смотрит на источник; `left` — сколько ещё, с.
    React { left: f32 },
    /// Идёт к источнику.
    Approach,
    /// Осматривается на месте.
    LookAround { left: f32 },
    /// Ждёт, пока успокоится.
    #[default]
    Hold,
}

/// Фаза текущей проверки.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Investigation {
    phase: Phase,
}

impl Investigation {
    /// Проверка только что выбрана: «Хм?» — сначала пауза реакции.
    pub(super) fn start(&mut self, b: &BehaviourProfile) {
        self.phase = Phase::React {
            left: b.reaction_delay,
        };
    }

    /// Уже настороже, новое место: идёт сразу, без повторной паузы.
    pub(super) fn refocus(&mut self) {
        self.phase = Phase::Approach;
    }

    pub(super) fn pursue(
        &mut self,
        b: &BehaviourProfile,
        input: &BrainInput,
        focus: Option<Vec3>,
    ) -> GuardIntent {
        let (next, move_target, look_at) = self.step(b, input, focus);
        self.phase = next;
        GuardIntent {
            mode: GuardMode::Investigate,
            move_target,
            speed: b.investigate_speed,
            look_at,
            ..idle()
        }
    }

    /// Следующая фаза, куда идти и куда смотреть.
    fn step(
        &self,
        b: &BehaviourProfile,
        input: &BrainInput,
        focus: Option<Vec3>,
    ) -> (Phase, Option<Vec3>, Option<Vec3>) {
        let dt = input.dt;
        match (self.phase, focus) {
            (Phase::React { left }, _) if left > dt => {
                // «Хм?»: сначала замер без поворота, потом медленный поворот к источнику.
                let frozen = b.reaction_delay - left < b.hear_turn_delay;
                let look = if frozen { None } else { focus };
                (Phase::React { left: left - dt }, None, look)
            }
            (Phase::React { .. }, Some(f)) => (Phase::Approach, Some(f), None),
            (Phase::Approach, Some(f)) if !arrived(b, input, f) => (Phase::Approach, Some(f), None),
            (Phase::React { .. } | Phase::Approach, _) => (
                Phase::LookAround {
                    left: b.investigate_look_time,
                },
                None,
                None,
            ),
            (Phase::LookAround { left }, _) if left > dt => {
                (Phase::LookAround { left: left - dt }, None, None)
            }
            (Phase::LookAround { .. } | Phase::Hold, _) => (Phase::Hold, None, None),
        }
    }
}
