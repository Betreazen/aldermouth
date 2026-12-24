//! Исполнитель поиска: обойти место потери и случайные точки вокруг, в каждой постоять.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::{BrainInput, GuardIntent, GuardMode, arrived, idle};
use crate::config::BehaviourProfile;
use crate::rng::Pcg32;

/// План поиска: точки, текущая точка и сколько уже простоял в ней, с.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct SearchPlan {
    points: Vec<Vec3>,
    index: usize,
    wait: f32,
}

impl SearchPlan {
    #[cfg(test)]
    pub(super) fn points(&self) -> &[Vec3] {
        &self.points
    }

    /// Шаг поиска. `replan` — цель только что выбрана или центр новый: план строится заново.
    pub(super) fn pursue(
        &mut self,
        b: &BehaviourProfile,
        input: &BrainInput,
        rng: &mut Pcg32,
        center: Vec3,
        replan: bool,
    ) -> GuardIntent {
        if replan || self.points.is_empty() {
            self.plan(b, rng, center);
        }
        let target = self.points.get(self.index).copied().unwrap_or(center);
        let mut move_target = Some(target);
        if arrived(b, input, target) {
            move_target = None;
            self.wait += input.dt;
            if self.wait >= b.search_point_wait {
                self.wait = 0.0;
                self.index = (self.index + 1) % self.points.len();
            }
        }
        GuardIntent {
            mode: GuardMode::Search,
            move_target,
            speed: b.search_speed,
            ..idle()
        }
    }

    fn plan(&mut self, b: &BehaviourProfile, rng: &mut Pcg32, center: Vec3) {
        // Первая точка — само место, затем точки в круге вокруг (равномерно по площади).
        let extra = (0..b.search_point_count).map(|_| {
            let angle = rng.range(0.0, std::f32::consts::TAU);
            let radius = b.search_radius * rng.next_f32().sqrt();
            center + Vec3::new(angle.cos() * radius, 0.0, angle.sin() * radius)
        });
        self.points = std::iter::once(center).chain(extra).collect();
        self.index = 0;
        self.wait = 0.0;
    }
}
