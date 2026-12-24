//! Режимы игрока (бывшие состояния GDScript `ground`, `hang`, `traverse`, `locked`) и их входы.
//!
//! Вход в режим меняет тело и показ так же, как прежний `enter()` состояния: скорость, выпрямление
//! камеры, поворот к стене, сброс шагов. Godot получает эти перемены подсказками показа
//! ([`PlayerCues`]) и исполняет их.

use glam::Vec3;
use serde::Serialize;

use crate::GameTuning;
use crate::activity::PlayerActivity;
use crate::locomotion::{Gait, LocomotionModel, LocomotionStep};
use crate::moves::{self, MantleAttempt, MantleInput, TraverseClock};
use crate::takedown;
use crate::traversal::{
    self, BlinkPlan, HangPlan, MantleKind, MantlePlan, MantleQuery, MantleTrigger, SpatialQuery,
};
use crate::view_feel::ViewEvent;

use super::{PlayerBody, PlayerIntent, PlayerMotion, PlayerState};

/// Чем занят игрок.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum PlayerMode {
    /// Обычное передвижение моделью: ход, бег, присед, подкат, прыжок, забирание и перемахивание.
    Ground,
    /// Вис на краю уступа: вперёд или прыжок — подъём (`climb`), присед — отпустить.
    Hang { climb: MantlePlan },
    /// Перемещение по готовому пути: рывок, подъём на уступ, подход к жертве.
    Traverse {
        path: TraversePath,
        clock: TraverseClock,
    },
    /// Без управления: тихое убийство идёт `left` секунд, затем земля; `None` — бессрочно (конец
    /// миссии). Время — в `f64`, как прежний `float` GDScript.
    Locked { left: Option<f64> },
}

impl PlayerMode {
    /// Код режима для Godot (`WorldHost.PLAYER_*`). Порядок стабилен.
    pub const GROUND_CODE: i64 = 0;
    pub const HANG_CODE: i64 = 1;
    pub const TRAVERSE_CODE: i64 = 2;
    pub const LOCKED_CODE: i64 = 3;

    pub const fn code(&self) -> i64 {
        match self {
            Self::Ground => Self::GROUND_CODE,
            Self::Hang { .. } => Self::HANG_CODE,
            Self::Traverse { .. } => Self::TRAVERSE_CODE,
            Self::Locked { .. } => Self::LOCKED_CODE,
        }
    }

    /// Занятие для заметности и способностей. На ходу — стойка и походка последнего шага модели,
    /// до первого шага (и после сброса движения) — стоит в текущей стойке.
    pub fn activity(
        &self,
        motor: &LocomotionModel,
        last: Option<&LocomotionStep>,
    ) -> PlayerActivity {
        match self {
            Self::Ground => match last {
                Some(step) => PlayerActivity::Moving {
                    crouching: step.crouching,
                    gait: step.gait,
                },
                None => PlayerActivity::Moving {
                    crouching: motor.crouching(),
                    gait: Gait::Idle,
                },
            },
            Self::Hang { .. } => PlayerActivity::Hanging,
            Self::Traverse { .. } => PlayerActivity::Traversing,
            Self::Locked { .. } => PlayerActivity::Locked,
        }
    }
}

/// Путь перемещения и что сделать по прибытии.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum TraversePath {
    /// Подъём на уступ из `start`; по прибытии — земля со скоростью выхода от `entry_speed`.
    Mantle {
        start: Vec3,
        top: Vec3,
        entry_speed: f32,
        kind: MantleKind,
    },
    /// Рывок телепорта из `from` по плану; по прибытии — шум прибытия, исход рывка.
    Blink { from: Vec3, plan: BlinkPlan },
    /// Спуск с края в вис из `start`; по прибытии — вис по плану.
    Lower { start: Vec3, plan: HangPlan },
    /// Подтягивание в позу тихого убийства; по прибытии — блокировка на `takedown.duration`.
    Approach { from: Vec3, pose: Vec3 },
}

impl TraversePath {
    /// Ступни на доле пути `progress` (кривые — в ядре: `traversal`, `takedown`).
    pub fn point(&self, tuning: &GameTuning, progress: f32) -> Vec3 {
        let abilities = &tuning.abilities;
        match *self {
            Self::Mantle { start, top, .. } => {
                traversal::mantle_point(start, top, &abilities.mantle, progress)
            }
            Self::Blink { from, plan } => {
                traversal::blink_point(from, plan.feet, &abilities.blink, progress)
            }
            Self::Approach { from, pose } => {
                takedown::approach_point(from, pose, &abilities.takedown, progress)
            }
            Self::Lower { start, plan } => {
                traversal::lower_point(start, plan.feet, &abilities.mantle, progress)
            }
        }
    }

    /// Событие ощущений камеры, которое получает долю пути каждый кадр: кивок при подъёме.
    pub fn feel(&self, progress: f32) -> Option<ViewEvent> {
        matches!(self, Self::Mantle { .. }).then_some(ViewEvent::MantleNod { progress })
    }
}

/// Что показу (Godot) сделать с телом и камерой в этом кадре: перемены входа в режим и прибытия.
/// Последнее записанное побеждает, как прежние вызовы `Player` из состояний.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerCues {
    /// Задать телу скорость (вход в путь и вис — ноль, прибытие — скорость выхода).
    pub velocity: Option<Vec3>,
    /// Повернуть тело по горизонтали к направлению за столько секунд.
    pub turn: Option<(Vec3, f32)>,
    /// Сразу выпрямить выглядывание камеры.
    pub reset_lean: bool,
    /// Событие слоя ощущений камеры.
    pub feel: Option<ViewEvent>,
    /// Толчок поля зрения при рывке: градусы и время, с.
    pub fov_kick: Option<(f32, f32)>,
}

/// Путь длительностью `duration` секунд: часы с нуля.
pub(super) fn traverse(path: TraversePath, duration: f32) -> PlayerMode {
    PlayerMode::Traverse {
        path,
        clock: TraverseClock::new(duration),
    }
}

/// Подъём на уступ: путь из `start` к верху уступа.
pub(super) fn mantle(plan: &MantlePlan, start: Vec3, entry_speed: f32) -> PlayerMode {
    traverse(
        TraversePath::Mantle {
            start,
            top: plan.ledge.top_feet,
            entry_speed,
            kind: plan.kind,
        },
        plan.duration,
    )
}

/// Спуск с края в вис: на полу, присед зажат, ввод — назад от взгляда (не слабее
/// `ledge.lower_back_threshold`), край за спиной по правилу ядра
/// ([`traversal::plan_lower_to_hang`]).
pub(super) fn lower_plan(
    tuning: &GameTuning,
    intent: &PlayerIntent,
    body: &PlayerBody,
    space: &impl SpatialQuery,
) -> Option<HangPlan> {
    let input = &intent.locomotion;
    let backwards =
        input.wish_dir.dot(input.facing) <= -tuning.abilities.ledge.lower_back_threshold;
    if !(body.on_floor && input.crouch && backwards) {
        return None;
    }
    // Тело стоя: в висе герой вытянут, хотя спускается из приседа.
    let rules = traversal::player_rules(tuning, false);
    traversal::plan_lower_to_hang(space, &rules, body.feet, -input.facing)
}

/// Спуск в вис из `start` по плану: путь длительностью `ledge.lower_to_hang_time`.
pub(super) fn lower(plan: HangPlan, start: Vec3, tuning: &GameTuning) -> PlayerMode {
    traverse(
        TraversePath::Lower { start, plan },
        tuning.abilities.ledge.lower_to_hang_time,
    )
}

/// Переходы между режимами: входы, вис, блокировка, подъём, конец спуска с края.
impl PlayerState {
    /// Вис: тело держится; вперёд или прыжок — подъём из виса, если путь тела вверх свободен (
    /// под закрытой кромкой герой висит и не поднимается); присед — отпустить (после спуска с края —
    /// только новое нажатие).
    pub(super) fn hang_step(
        &mut self,
        climb: &MantlePlan,
        intent: &PlayerIntent,
        body: &PlayerBody,
        tuning: &GameTuning,
        space: &impl SpatialQuery,
        cues: &mut PlayerCues,
    ) -> PlayerMotion {
        cues.velocity = Some(Vec3::ZERO);
        if !intent.locomotion.crouch {
            self.hang_release_latched = false;
        }
        let pull_up = intent.locomotion.jump || intent.forward_pressed;
        if pull_up && hang_climb_is_clear(tuning, body, climb, space) {
            self.start_mantle(climb, body.feet, tuning, cues);
        } else if intent.locomotion.crouch && !self.hang_release_latched {
            self.enter(PlayerMode::Ground, tuning, cues);
        }
        PlayerMotion::Still
    }

    /// Без управления: тело падает по той же гравитации игрока, что и в шаге модели; таймер
    /// устранения (`f64`, как прежний `float` GDScript) кончается землёй.
    pub(super) fn locked_step(
        &mut self,
        left: Option<f64>,
        body: &PlayerBody,
        dt: f64,
        tuning: &GameTuning,
        cues: &mut PlayerCues,
    ) -> PlayerMotion {
        let velocity = crate::locomotion::uncontrolled_velocity(
            &tuning.player.locomotion,
            body.velocity,
            body.on_floor,
            dt as f32,
        );
        if let Some(left) = left {
            let left = left - dt;
            self.mode = PlayerMode::Locked { left: Some(left) };
            if left <= 0.0 {
                self.enter(PlayerMode::Ground, tuning, cues);
            }
        }
        PlayerMotion::Drift { velocity }
    }

    /// Входит в режим `next` с его переменами тела и показа (прежний `enter()` состояния).
    pub(super) fn enter(&mut self, next: PlayerMode, tuning: &GameTuning, cues: &mut PlayerCues) {
        // Защёлка отпускания — только у виса после спуска: её ставит `finish_lower` после входа.
        self.hang_release_latched = false;
        match &next {
            PlayerMode::Ground => {}
            PlayerMode::Hang { climb } => {
                cues.velocity = Some(Vec3::ZERO);
                let turn = tuning.player.camera.snap_turn_time;
                cues.turn = Some((-climb.ledge.wall_normal, turn));
                cues.reset_lean = true;
                self.reset_motion(false);
                cues.feel = Some(ViewEvent::HangCatch);
            }
            PlayerMode::Traverse { .. } => {
                cues.velocity = Some(Vec3::ZERO);
                cues.reset_lean = true;
            }
            PlayerMode::Locked { .. } => cues.reset_lean = true,
        }
        self.mode = next;
    }

    pub(super) fn reset_motion(&mut self, on_floor: bool) {
        self.motor.reset_motion(on_floor);
        self.last = None;
    }

    /// Возвращает игрока на землю после перемещения со скоростью `exit_velocity`.
    pub(super) fn land(&mut self, exit_velocity: Vec3, tuning: &GameTuning, cues: &mut PlayerCues) {
        cues.velocity = Some(exit_velocity);
        self.reset_motion(false);
        self.enter(PlayerMode::Ground, tuning, cues);
    }

    /// Конец спуска с края: вис на том же уступе, тело вытянуто. Присед, зажатый при спуске,
    /// вис не отпускает.
    pub(super) fn finish_lower(
        &mut self,
        plan: &HangPlan,
        tuning: &GameTuning,
        cues: &mut PlayerCues,
    ) {
        self.motor.leave_crouch();
        let climb = traversal::hang_mantle_plan(&tuning.abilities.mantle, plan.ledge);
        self.enter(PlayerMode::Hang { climb }, tuning, cues);
        self.hang_release_latched = self.intent.locomotion.crouch;
    }

    /// Подъём на уступ из `start`. В низкий проём тело приседает сразу и встаёт потом по обычным
    /// правилам.
    pub(super) fn start_mantle(
        &mut self,
        plan: &MantlePlan,
        start: Vec3,
        tuning: &GameTuning,
        cues: &mut PlayerCues,
    ) {
        let entry_speed = self.last.map_or(0.0, |s| s.wish_speed);
        if plan.ledge.crouch_only {
            self.motor.enter_crouch();
        }
        self.enter(mantle(plan, start, entry_speed), tuning, cues);
    }
}

/// Нарочное забирание (прыжок у края, удержание прыжка в полёте) или перемахивание на бегу.
pub(super) fn find_mantle(
    tuning: &GameTuning,
    intent: &PlayerIntent,
    body: &PlayerBody,
    crouching: bool,
    space: &impl SpatialQuery,
) -> Option<MantlePlan> {
    let attempt = moves::mantle_attempt(MantleInput {
        jump_pressed: intent.locomotion.jump,
        jump_held: intent.jump_held,
        on_floor: body.on_floor,
        crouching,
        moving: intent.moving,
    })?;
    let rules = traversal::player_rules(tuning, false);
    // Глаза в момент зацепа: ступни с прыжком и рост глаз в текущей стойке.
    let eye = body.feet + Vec3::Y * tuning.player.body.eye_height(crouching);
    let query = match attempt {
        MantleAttempt::Deliberate => MantleQuery {
            feet: body.feet,
            eye,
            crouched: crouching,
            facing: intent.locomotion.facing,
            fall_speed: moves::catch_fall_speed(body.on_floor, body.velocity.y).max(0.0),
            carrying_body: false,
            trigger: MantleTrigger::Deliberate,
        },
        MantleAttempt::Vault => {
            let flat = Vec3::new(body.velocity.x, 0.0, body.velocity.z);
            // Медленнее порога лучи не нужны: перемахивания всё равно не будет.
            if !traversal::vault_speed_reached(&tuning.abilities.mantle, flat.length()) {
                return None;
            }
            MantleQuery {
                feet: body.feet,
                eye,
                crouched: crouching,
                facing: flat,
                fall_speed: 0.0,
                carrying_body: false,
                trigger: MantleTrigger::Vault {
                    speed: flat.length(),
                },
            }
        }
    };
    traversal::find_mantle(space, &rules, &query)
}

/// Подтягивание из виса: путь тела от рук вверх и через кромку свободен.
fn hang_climb_is_clear(
    tuning: &GameTuning,
    body: &PlayerBody,
    climb: &MantlePlan,
    space: &impl SpatialQuery,
) -> bool {
    let rules = traversal::player_rules(tuning, false);
    traversal::hang_climb_is_clear(space, &rules, body.feet, &climb.ledge)
}
