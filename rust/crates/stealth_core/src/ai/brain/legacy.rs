//! Образец для теста равносильности: мозг-автомат без изменений, кроме имени и путей.
//!
//! Новый мозг (список целей) обязан давать на тех же входах те же намерения. Когда поведение
//! мозга начнёт меняться (корзины, отряд, память фактов), образец удаляется вместе с тестом.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::{BrainInput, GuardIntent, GuardMode, PatrolPoint};
use crate::awareness::{AwarenessSnapshot, AwarenessState};
use crate::config::BehaviourProfile;
use crate::rng::Pcg32;
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum InvestigatePhase {
    /// Замер и смотрит на источник.
    React { left: f32 },
    /// Идёт к источнику.
    Approach,
    /// Осматривается на месте.
    LookAround { left: f32 },
    /// Ждёт, пока успокоится.
    Hold,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LegacyBrain {
    route: Vec<PatrolPoint>,
    home: Vec3,
    route_index: usize,
    patrol_wait: Option<f32>,
    mode: GuardMode,
    investigate: InvestigatePhase,
    seen_focus_revision: u32,
    seen_alarm_revision: u32,
    search_points: Vec<Vec3>,
    search_index: usize,
    search_wait: f32,
    shout_cooldown: f32,
    rng: Pcg32,
}

impl LegacyBrain {
    /// `home` — где стоять, если маршрут пуст. `seed` делает поиск воспроизводимым.
    pub fn new(route: Vec<PatrolPoint>, home: Vec3, seed: u64) -> Self {
        Self {
            route,
            home,
            route_index: 0,
            patrol_wait: None,
            mode: GuardMode::Patrol,
            investigate: InvestigatePhase::Hold,
            seen_focus_revision: 0,
            seen_alarm_revision: 0,
            search_points: Vec::new(),
            search_index: 0,
            search_wait: 0.0,
            shout_cooldown: 0.0,
            rng: Pcg32::new(seed, 0x5EA2C4),
        }
    }

    pub fn mode(&self) -> GuardMode {
        self.mode
    }

    pub fn think(&mut self, b: &BehaviourProfile, input: &BrainInput) -> GuardIntent {
        let a = &input.awareness;
        let shout = self.update_shout(b, a, input.dt);
        let focus_changed = a.focus_revision != self.seen_focus_revision;
        self.seen_focus_revision = a.focus_revision;

        let mut intent = match a.state {
            AwarenessState::Alerted => self.chase(b, input),
            AwarenessState::Searching => self.search(b, input, focus_changed),
            AwarenessState::Suspicious => self.investigate(b, input, focus_changed),
            AwarenessState::Unaware => self.patrol(b, input),
        };
        intent.shout = shout;
        intent.turn_speed = if self.mode == GuardMode::Investigate {
            b.alert_turn_speed_deg
        } else {
            b.turn_speed_deg
        };
        intent
    }

    fn update_shout(&mut self, b: &BehaviourProfile, a: &AwarenessSnapshot, dt: f32) -> bool {
        self.shout_cooldown = (self.shout_cooldown - dt).max(0.0);
        if a.alarm_revision == self.seen_alarm_revision {
            return false;
        }
        self.seen_alarm_revision = a.alarm_revision;
        if self.shout_cooldown > 0.0 {
            return false;
        }
        self.shout_cooldown = b.shout_cooldown;
        true
    }

    fn chase(&mut self, b: &BehaviourProfile, input: &BrainInput) -> GuardIntent {
        self.mode = GuardMode::Chase;
        let a = &input.awareness;
        let catch_intruder = a.sees_intruder
            && a.focus
                .is_some_and(|f| f.distance(input.position) <= b.catch_distance);
        GuardIntent {
            mode: self.mode,
            move_target: a.focus,
            speed: b.chase_speed,
            look_at: a.focus,
            turn_speed: b.turn_speed_deg,
            shout: false,
            catch_intruder,
        }
    }

    fn search(
        &mut self,
        b: &BehaviourProfile,
        input: &BrainInput,
        focus_changed: bool,
    ) -> GuardIntent {
        if self.mode != GuardMode::Search || focus_changed || self.search_points.is_empty() {
            let center = input.awareness.focus.unwrap_or(input.position);
            self.plan_search(b, center);
        }
        self.mode = GuardMode::Search;

        let target = self.search_points[self.search_index];
        let mut move_target = Some(target);
        if arrived(b, input, target) {
            move_target = None;
            self.search_wait += input.dt;
            if self.search_wait >= b.search_point_wait {
                self.search_wait = 0.0;
                self.search_index = (self.search_index + 1) % self.search_points.len();
            }
        }
        GuardIntent {
            mode: self.mode,
            move_target,
            speed: b.search_speed,
            ..idle()
        }
    }

    fn plan_search(&mut self, b: &BehaviourProfile, center: Vec3) {
        // Первая точка — само место, затем точки в круге вокруг (равномерно по площади).
        let extra = (0..b.search_point_count).map(|_| {
            let angle = self.rng.range(0.0, std::f32::consts::TAU);
            let radius = b.search_radius * self.rng.next_f32().sqrt();
            center + Vec3::new(angle.cos() * radius, 0.0, angle.sin() * radius)
        });
        self.search_points = std::iter::once(center).chain(extra).collect();
        self.search_index = 0;
        self.search_wait = 0.0;
    }

    fn investigate(
        &mut self,
        b: &BehaviourProfile,
        input: &BrainInput,
        focus_changed: bool,
    ) -> GuardIntent {
        if self.mode != GuardMode::Investigate {
            self.investigate = InvestigatePhase::React {
                left: b.reaction_delay,
            };
        } else if focus_changed {
            // Уже настороже: на новый звук идёт сразу, без повторной паузы.
            self.investigate = InvestigatePhase::Approach;
        }
        self.mode = GuardMode::Investigate;

        let focus = input.awareness.focus;
        let dt = input.dt;
        let (next, move_target, look_at) = match (self.investigate, focus) {
            (InvestigatePhase::React { left }, _) if left > dt => {
                // «Хм?»: сначала замер без поворота, потом медленный поворот к источнику.
                let frozen = b.reaction_delay - left < b.hear_turn_delay;
                let look = if frozen { None } else { focus };
                (InvestigatePhase::React { left: left - dt }, None, look)
            }
            (InvestigatePhase::React { .. }, Some(f)) => {
                (InvestigatePhase::Approach, Some(f), None)
            }
            (InvestigatePhase::Approach, Some(f)) if !arrived(b, input, f) => {
                (InvestigatePhase::Approach, Some(f), None)
            }
            (InvestigatePhase::React { .. } | InvestigatePhase::Approach, _) => (
                InvestigatePhase::LookAround {
                    left: b.investigate_look_time,
                },
                None,
                None,
            ),
            (InvestigatePhase::LookAround { left }, _) if left > dt => {
                (InvestigatePhase::LookAround { left: left - dt }, None, None)
            }
            (InvestigatePhase::LookAround { .. } | InvestigatePhase::Hold, _) => {
                (InvestigatePhase::Hold, None, None)
            }
        };
        self.investigate = next;
        GuardIntent {
            mode: self.mode,
            move_target,
            speed: b.investigate_speed,
            look_at,
            ..idle()
        }
    }

    fn patrol(&mut self, b: &BehaviourProfile, input: &BrainInput) -> GuardIntent {
        if matches!(
            self.mode,
            GuardMode::Investigate | GuardMode::Search | GuardMode::Chase
        ) {
            self.route_index = self.nearest_route_point(input.position);
            self.patrol_wait = None;
            self.mode = GuardMode::Return;
        }

        let Some(point) = self.route.get(self.route_index).copied() else {
            let move_target = (!arrived(b, input, self.home)).then_some(self.home);
            self.mode = GuardMode::Patrol;
            return GuardIntent {
                mode: self.mode,
                move_target,
                speed: b.patrol_speed,
                ..idle()
            };
        };

        if let Some(left) = self.patrol_wait {
            let left = left - input.dt;
            if left > 0.0 {
                self.patrol_wait = Some(left);
                return GuardIntent {
                    mode: self.mode,
                    speed: b.patrol_speed,
                    ..idle()
                };
            }
            self.patrol_wait = None;
            self.route_index = (self.route_index + 1) % self.route.len();
        } else if arrived(b, input, point.position) {
            self.mode = GuardMode::Patrol;
            self.patrol_wait = Some(point.wait);
            return GuardIntent {
                mode: self.mode,
                speed: b.patrol_speed,
                ..idle()
            };
        }

        let target = self.route[self.route_index].position;
        GuardIntent {
            mode: self.mode,
            move_target: Some(target),
            speed: b.patrol_speed,
            ..idle()
        }
    }

    fn nearest_route_point(&self, position: Vec3) -> usize {
        self.route
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                a.position
                    .distance_squared(position)
                    .total_cmp(&b.position.distance_squared(position))
            })
            .map_or(0, |(i, _)| i)
    }
}

fn arrived(b: &BehaviourProfile, input: &BrainInput, target: Vec3) -> bool {
    let flat = Vec3::new(
        target.x - input.position.x,
        0.0,
        target.z - input.position.z,
    );
    input.reached_target || flat.length() <= b.arrive_distance
}

const fn idle() -> GuardIntent {
    GuardIntent {
        mode: GuardMode::Patrol,
        move_target: None,
        speed: 0.0,
        look_at: None,
        turn_speed: 0.0,
        shout: false,
        catch_intruder: false,
    }
}
