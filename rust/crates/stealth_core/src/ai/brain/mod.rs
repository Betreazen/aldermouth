//! Мозг охранника: список целей.
//!
//! Мозг получает снимок осведомлённости и своё положение и возвращает намерение: куда идти, с какой
//! скоростью, куда смотреть, кричать ли. Такт мозга делится на три части:
//!
//! 1. **Знание** ([`knowledge`]): снимок осведомлённости → взгляд мозга [`BrainView`] (что нового).
//! 2. **Выбор цели** ([`goal`]): чистая функция [`select_goal`] проходит правила по порядку.
//! 3. **Исполнитель цели** с короткими фазами: погоня, поиск, проверка, распорядок (патруль и
//!    возврат).
//!
//! Движение по навигационной сетке, повороты и анимации — дело движка. Мозг детерминирован:
//! случайные точки поиска берутся из своего генератора с зерном.

mod chase;
pub mod goal;
mod investigate;
pub mod knowledge;
mod routine;
mod search;

use crate::awareness::AwarenessSnapshot;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::config::BehaviourProfile;
use crate::rng::Pcg32;

pub use goal::{Clue, Goal, select_goal};
use investigate::Investigation;
pub use knowledge::BrainView;
use knowledge::Knowledge;
use routine::Routine;
use search::SearchPlan;

/// Режим охранника для Godot: показ, анимация, скорость. Выводится из цели мозга.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuardMode {
    Patrol,
    Return,
    Investigate,
    Search,
    Chase,
}

impl GuardMode {
    /// Числовой код для Godot. Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Patrol => 0,
            Self::Return => 1,
            Self::Investigate => 2,
            Self::Search => 3,
            Self::Chase => 4,
        }
    }
}

/// Точка маршрута патруля: `placement.toml [[guards]].points` или узел `PatrolPoint` сцены.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PatrolPoint {
    pub position: Vec3,
    /// Сколько стоять в точке, с. Поворот к `facing` входит в это время.
    pub wait: f32,
    /// Куда смотреть, стоя в точке: направление на плане `[x, z]`, не обязательно единичное, не
    /// нулевое. `None` — стоит лицом туда, куда пришёл.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facing: Option<Vec2>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrainInput {
    pub awareness: AwarenessSnapshot,
    pub position: Vec3,
    /// Движок дошёл до цели прошлого намерения (или до ближайшей достижимой к ней точки).
    pub reached_target: bool,
    pub dt: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuardIntent {
    pub mode: GuardMode,
    /// Куда идти. `None` — стоять на месте.
    pub move_target: Option<Vec3>,
    pub speed: f32,
    /// Куда смотреть. `None` — по направлению движения.
    pub look_at: Option<Vec3>,
    /// Скорость поворота, °/с: на звук и при проверке медленнее, чем в патруле и погоне.
    pub turn_speed: f32,
    /// Крикнуть союзникам «тревога» на этом кадре.
    pub shout: bool,
    /// Нарушитель пойман.
    pub catch_intruder: bool,
}

/// Задержка крика: о новой тревоге кричит, если с прошлого крика прошло `shout_cooldown`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct ShoutGate {
    cooldown: f32,
}

impl ShoutGate {
    fn update(&mut self, alarm_is_new: bool, cooldown: f32, dt: f32) -> bool {
        self.cooldown = (self.cooldown - dt).max(0.0);
        if !alarm_is_new || self.cooldown > 0.0 {
            return false;
        }
        self.cooldown = cooldown;
        true
    }
}

/// Мозг одного охранника: знание, текущая цель и состояние исполнителей целей. Сериализуется
/// вместе с миром; формат вложенный (знание, цель, исполнители).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuardBrain {
    knowledge: Knowledge,
    shout: ShoutGate,
    /// Цель прошлого такта: смена цели запускает вход в новую.
    goal: Goal,
    routine: Routine,
    investigation: Investigation,
    search: SearchPlan,
    rng: Pcg32,
}

impl GuardBrain {
    /// `home` — где стоять, если маршрут пуст. `seed` делает поиск воспроизводимым.
    pub fn new(route: Vec<PatrolPoint>, home: Vec3, seed: u64) -> Self {
        Self {
            knowledge: Knowledge::default(),
            shout: ShoutGate::default(),
            goal: Goal::Routine,
            routine: Routine::new(route, home),
            investigation: Investigation::default(),
            search: SearchPlan::default(),
            rng: Pcg32::new(seed, 0x5EA2C4),
        }
    }

    #[must_use]
    pub fn mode(&self) -> GuardMode {
        self.goal.mode(self.routine.mode())
    }

    /// Цель прошлого такта.
    #[must_use]
    pub fn goal(&self) -> Goal {
        self.goal
    }

    pub fn think(&mut self, b: &BehaviourProfile, input: &BrainInput) -> GuardIntent {
        let view = self.knowledge.observe(&input.awareness);
        let shout = self
            .shout
            .update(view.alarm_is_new, b.shout_cooldown, input.dt);
        let goal = select_goal(&view);
        let entered = !goal.same_kind(self.goal);
        self.goal = goal;

        let mut intent = self.pursue(b, input, goal, entered);
        intent.shout = shout;
        intent.turn_speed = if matches!(goal, Goal::Investigate(_)) {
            b.alert_turn_speed_deg
        } else {
            b.turn_speed_deg
        };
        intent
    }

    /// Исполнитель цели. `entered` — цель выбрана на этом такте (прошлый такт была другая).
    fn pursue(
        &mut self,
        b: &BehaviourProfile,
        input: &BrainInput,
        goal: Goal,
        entered: bool,
    ) -> GuardIntent {
        match goal {
            Goal::Chase { target, sees } => chase::pursue(b, input, target, sees),
            Goal::Search { center, fresh } => {
                let center = center.unwrap_or(input.position);
                let replan = entered || fresh;
                self.search.pursue(b, input, &mut self.rng, center, replan)
            }
            Goal::Investigate(clue) => {
                if entered {
                    self.investigation.start(b);
                } else if clue.fresh {
                    self.investigation.refocus();
                }
                self.investigation.pursue(b, input, clue.position)
            }
            Goal::Routine => {
                if entered {
                    self.routine.resume(input.position);
                }
                self.routine.pursue(b, input)
            }
        }
    }

    #[cfg(test)]
    fn search_points(&self) -> &[Vec3] {
        self.search.points()
    }
}

/// Дошёл ли до точки: движок сказал «дошёл» или точка ближе `arrive_distance` по горизонтали.
fn arrived(b: &BehaviourProfile, input: &BrainInput, target: Vec3) -> bool {
    input.reached_target || near(b, input.position, target)
}

/// Точка ближе `arrive_distance` по горизонтали — без флага движка «дошёл».
fn near(b: &BehaviourProfile, position: Vec3, target: Vec3) -> bool {
    let flat = Vec3::new(target.x - position.x, 0.0, target.z - position.z);
    flat.length() <= b.arrive_distance
}

/// Намерение «стоять»; исполнители заполняют свои поля поверх.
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

#[cfg(test)]
mod facing_tests;
#[cfg(test)]
mod legacy;
#[cfg(test)]
mod tests;
