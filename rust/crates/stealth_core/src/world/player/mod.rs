//! Игрок в мире («Такт»): режимы, модель передвижения, способности, выбор жертвы.
//!
//! Кадр игрока — две половины до такта мира:
//! 1. [`World::player_step`] — до движения тела: режим (забирание, вис, путь, блокировка), шаг
//!    модели передвижения, прибытие рывка. Возвращает, как двигать тело ([`PlayerMotion`]).
//! 2. [`World::report_player_pose`] — после `move_and_slide`: шумы тела с радиусом из
//!    `noise.toml` на груди после шага, перезарядка и прицел телепорта, выбор жертвы по агентам
//!    мира, заметность занятия.
//!
//! Шумы, устранение, отказ и исход рывка ложатся в очередь игрока ([`PlayerAction`]) и
//! применяются в такте этого же кадра, после команд Godot: охранник падает в кадре нажатия,
//! подписчики слышат шум игрока без задержки. Порядок решений повторяет прежний кадр `Player` в
//! GDScript: состояние, телепорт, устранение, заметность.

mod door_noise;
mod mode;

use glam::Vec3;
use serde::Serialize;

pub use self::mode::{PlayerCues, PlayerMode, TraversePath};
use super::agents::DownKind;
use super::error::WorldError;
use super::ids::AgentIndex;
use super::{World, WorldEvent};
use crate::GameTuning;
use crate::abilities::{AbilityId, AbilitySlot, Refusal, can_use};
use crate::activity::Load;
use crate::activity::{PlayerActivity, activity_exposure};
use crate::challenge::{PlayerPhase, PlayerSupport};
use crate::config::AbilityTuning;
use crate::locomotion::{
    BodyContext, FallDamage, LocomotionInput, LocomotionModel, LocomotionStep,
};
use crate::moves::TraverseClock;
use crate::noise::NoiseEvent;
use crate::takedown::{self, Attacker, TakedownAssist, TakedownBlock, TakedownHint, Victim};
use crate::traversal::{self, BlinkOutcome, BlinkPlan, SpatialQuery};
use crate::view_feel::ViewEvent;

/// Намерение игрока на кадр: ввод, переведённый в мировые оси.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerIntent {
    /// Ход, бег, присед, нажатие прыжка, направление и взгляд тела.
    pub locomotion: LocomotionInput,
    /// Есть ввод движения (перемахивание только на ходу).
    pub moving: bool,
    pub jump_held: bool,
    /// Нажатие «вперёд» на этом кадре (подъём из виса).
    pub forward_pressed: bool,
    pub blink_held: bool,
    /// Нажатие «убить» (`attack`, ЛКМ) на этом кадре: устранение при подсказке.
    pub attack_pressed: bool,
    /// Нажатие «оглушить» (`knockout`, V) на этом кадре: то же правило, исход — оглушение.
    pub knockout_pressed: bool,
}

/// Тело на начало шага. Приходит вместе с намерением: сцена может переставить тело между кадрами
/// (появление, тесты), и прошлый отчёт тела тогда устарел бы.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerBody {
    pub feet: Vec3,
    pub velocity: Vec3,
    pub on_floor: bool,
    /// Нормаль пола от движка; в воздухе — вверх.
    pub floor_normal: Vec3,
}

/// Как двигать тело в этом кадре.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerMotion {
    /// Шаг модели: скорость в тело, ступени (`plan_step_up` до движения, если тело было на полу
    /// и не летит вверх; `plan_step_down` после) и `move_and_slide`.
    Walk { velocity: Vec3, was_on_floor: bool },
    /// Перенести ступни в точку пути, без скольжения по коллизиям.
    Place { feet: Vec3 },
    /// Тело без управления: скорость в тело и `move_and_slide`, без ступеней.
    Drift { velocity: Vec3 },
    /// Тело в этом кадре не двигается (вис, начало перемещения).
    Still,
}

/// Итог первой половины кадра.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerStep {
    pub motion: PlayerMotion,
    /// Шаг модели передвижения этого кадра (покачивание камеры, отладка); `None` — тело двигала не
    /// модель.
    pub locomotion: Option<LocomotionStep>,
    /// Последствия приземления этого кадра.
    pub fall: Option<FallDamage>,
    /// Стойка после шага: форму тела Godot меняет после движения.
    pub crouching: bool,
    pub cues: PlayerCues,
}

/// Тело после движения.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerPose {
    pub feet: Vec3,
    /// Глаза камеры без покачивания и направление прицела: телепорт и выбор жертвы.
    pub eye: Vec3,
    pub aim: Vec3,
}

/// Подсказка тихого убийства для показа.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TakedownView {
    None,
    /// Можно устранить этого агента.
    Ready(AgentIndex),
    /// Жертва в досягаемости (или рядом на другой высоте), но нельзя по причине. `below` — жертва
    /// ниже героя (для `HeightGap` — подсказка удара сверху).
    Blocked {
        victim: AgentIndex,
        reason: TakedownBlock,
        below: bool,
    },
}

/// Итог второй половины кадра.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerReport {
    /// Заметность занятия: уходит в цель восприятия игрока.
    pub exposure: f32,
    /// Метка прибытия телепорта: план, пока прицел зажат и рывок возможен; `None` — скрыть.
    pub blink_marker: Option<BlinkPlan>,
    /// Доля оставшейся перезарядки телепорта, если она изменилась на этом кадре.
    pub blink_cooldown: Option<f64>,
    pub takedown: TakedownView,
    pub cues: PlayerCues,
}

/// Что игрок сделал в мире за свой кадр; применяется в такте этого же кадра, после команд Godot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum PlayerAction {
    /// Шум тела игрока; `radius` — `None`: радиус события из `noise.toml [events]`.
    Noise {
        event: NoiseEvent,
        position: Vec3,
        radius: Option<f32>,
    },
    /// Тихое убийство: жертва выводится из строя в этом такте.
    Takedown { victim: AgentIndex, kind: DownKind },
    /// Нажатие устранения не сработало: одна попытка на окно буфера.
    Refused {
        victim: AgentIndex,
        reason: TakedownBlock,
    },
    /// Рывок телепорта кончился: исход и ступни (испытания, телеметрия).
    BlinkFinished { outcome: BlinkOutcome, feet: Vec3 },
}

/// Состояние игрока в мире.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlayerState {
    motor: LocomotionModel,
    /// Шаг модели на прошлом движении моделью; сбрасывается вместе с движением (`reset_motion`).
    last: Option<LocomotionStep>,
    mode: PlayerMode,
    blink: AbilitySlot,
    /// Прицел телепорта зажат, и план последнего кадра прицела.
    aiming: bool,
    aim_plan: Option<BlinkPlan>,
    takedown: TakedownAssist,
    /// Вид исхода последнего нажатия устранения: живёт вместе с буфером нажатия, чтобы
    /// устранение из буфера было тем, что нажал игрок (ЛКМ — убить, V — оглушить). В снимке
    /// мира — только оглушение: снимок без нажатия V не меняется.
    #[serde(skip_serializing_if = "is_kill")]
    takedown_kind: DownKind,
    /// Вис после спуска с края: присед, зажатый при спуске, вис не отпускает — отпускает
    /// только новое нажатие. Снимается, когда присед отпущен.
    /// В снимке мира — только взведённая: снимок без спуска не меняется.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hang_release_latched: bool,
    /// Намерение текущего кадра: способности решают по нему во второй половине кадра.
    #[serde(skip)]
    intent: PlayerIntent,
    /// Шаг модели в первой половине этого кадра: его шумы звучат на груди после движения.
    #[serde(skip)]
    walked: Option<LocomotionStep>,
    /// Первая половина этого кадра прошла: отчёт тела без неё — ошибка, а не повтор прошлого кадра.
    #[serde(skip)]
    stepped: bool,
    /// Подсказки показа от вызовов вне кадра (сценарное устранение, конец миссии): уходят с
    /// ближайшим шагом.
    #[serde(skip)]
    cues: PlayerCues,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            motor: LocomotionModel::new(),
            last: None,
            mode: PlayerMode::Ground,
            blink: AbilitySlot::new(),
            aiming: false,
            aim_plan: None,
            takedown: TakedownAssist::new(),
            takedown_kind: DownKind::Kill,
            hang_release_latched: false,
            intent: PlayerIntent::default(),
            walked: None,
            stepped: false,
            cues: PlayerCues::default(),
        }
    }
}

impl PlayerState {
    pub fn mode(&self) -> &PlayerMode {
        &self.mode
    }

    pub fn crouching(&self) -> bool {
        self.motor.crouching()
    }

    pub fn sliding(&self) -> bool {
        self.motor.sliding()
    }

    /// Чем занят игрок (заметность, способности).
    pub fn activity(&self) -> PlayerActivity {
        self.mode.activity(&self.motor, self.last.as_ref())
    }

    /// Можно ли применить способность сейчас.
    pub fn can_use(&self, id: AbilityId, abilities: &AbilityTuning) -> Result<(), Refusal> {
        let slot = match id {
            AbilityId::Blink => self.blink,
            // У устранения перезарядки нет: всегда готовый слот.
            AbilityId::Takedown => AbilitySlot::new(),
        };
        // Ноши в мире пока нет: признак «несёт тело» включит перенос.
        can_use(id, self.activity(), Load::Free, &slot, abilities)
    }

    /// Доля оставшейся перезарядки способности при полной `cooldown`, с: 1 — только что
    /// использована, 0 — готова. Всегда в [0, 1]: после горячей перезагрузки настроек (F6) остаток
    /// прежней перезарядки может быть больше новой полной.
    pub fn cooldown_ratio(&self, id: AbilityId, cooldown: f32) -> f64 {
        match id {
            AbilityId::Blink => self.blink.ratio(cooldown).clamp(0.0, 1.0),
            // У устранения перезарядки нет. Появится — эту ветку пересмотреть (свой слот).
            AbilityId::Takedown => 0.0,
        }
    }
}

/// Режим игрока для метрик подъёма испытания.
const fn support_phase(mode: &PlayerMode) -> PlayerPhase {
    match mode {
        PlayerMode::Ground => PlayerPhase::Ground,
        PlayerMode::Traverse {
            path: TraversePath::Mantle { .. },
            ..
        } => PlayerPhase::Mantle,
        PlayerMode::Hang { .. } | PlayerMode::Traverse { .. } | PlayerMode::Locked { .. } => {
            PlayerPhase::Other
        }
    }
}

/// Вид исхода по умолчанию (убийство) в снимок мира не пишется.
fn is_kill(kind: &DownKind) -> bool {
    *kind == DownKind::Kill
}

/// Грудь игрока: ступни плюс половина роста стойки (точка шумов тела и луча «грудь — грудь»).
pub(in crate::world) fn chest(tuning: &GameTuning, feet: Vec3, crouching: bool) -> Vec3 {
    feet + Vec3::Y * (tuning.player.body.height(crouching) * 0.5)
}

fn finite_body(body: &PlayerBody, intent: &PlayerIntent) -> bool {
    [
        body.feet,
        body.velocity,
        body.floor_normal,
        intent.locomotion.wish_dir,
        intent.locomotion.facing,
    ]
    .iter()
    .all(|v| v.is_finite())
}

/// Шаг кадра конечный и неотрицательный: отрицательный растил бы буфер нажатия и таймер блокировки.
fn valid_dt(dt: f64, what: &'static str) -> Result<(), WorldError> {
    if !dt.is_finite() {
        return Err(WorldError::NonFinite { what });
    }
    if dt < 0.0 {
        return Err(WorldError::NegativeDelta { what, dt });
    }
    Ok(())
}

impl World {
    pub fn player(&self) -> &PlayerState {
        &self.player
    }

    /// Первая половина кадра игрока: до движения тела. `space` — тело игрока против геометрии
    /// (уступы, место встать). `dt` — шаг кадра, конечный и неотрицательный.
    pub fn player_step(
        &mut self,
        intent: PlayerIntent,
        body: PlayerBody,
        dt: f64,
        space: &impl SpatialQuery,
    ) -> Result<PlayerStep, WorldError> {
        // Прошлый кадр не переживает этот: отвергнутый шаг не оставляет отчёту ни нажатий, ни шагов.
        self.player.intent = PlayerIntent::default();
        self.player.walked = None;
        self.player.stepped = false;
        // Действия прошлого кадра, которые не съел такт (мир не тактовал): устарели — шумы на
        // старых позах и прошлые нажатия не должны прозвучать разом позже.
        if std::mem::take(&mut self.player_awaiting_tick) {
            self.player_actions.clear();
        }
        if !finite_body(&body, &intent) {
            return Err(WorldError::NonFinite {
                what: "шаг игрока"
            });
        }
        valid_dt(dt, "шаг игрока")?;
        let tuning = self.tuning.clone();
        let mut cues = std::mem::take(&mut self.player.cues);
        self.player.intent = intent;
        self.player.stepped = true;
        self.player_awaiting_tick = true;
        // Опора игрока на начало кадра — для условия испытания `landed_low`.
        self.player_support = Some(PlayerSupport {
            feet_y: body.feet.y,
            on_floor: body.on_floor,
            phase: support_phase(&self.player.mode),
        });
        let mut fall = None;
        let motion = match self.player.mode {
            PlayerMode::Ground => {
                let (motion, step) =
                    self.ground_step(&tuning, &intent, &body, dt, space, &mut cues);
                fall = step.and_then(|s| s.fall_damage);
                motion
            }
            PlayerMode::Hang { climb } => self
                .player
                .hang_step(&climb, &intent, &body, &tuning, space, &mut cues),
            PlayerMode::Traverse { path, clock } => {
                self.traverse_step(path, clock, dt, &tuning, &mut cues)
            }
            PlayerMode::Locked { left } => {
                self.player.locked_step(left, &body, dt, &tuning, &mut cues)
            }
        };
        Ok(PlayerStep {
            motion,
            locomotion: self.player.walked,
            fall,
            crouching: self.player.motor.crouching(),
            cues,
        })
    }

    /// Вторая половина кадра игрока: тело после движения. Шумы шага, телепорт, тихое убийство,
    /// заметность. `space` — тот же, что у шага.
    pub fn report_player_pose(
        &mut self,
        pose: PlayerPose,
        dt: f64,
        space: &impl SpatialQuery,
    ) -> Result<PlayerReport, WorldError> {
        if ![pose.feet, pose.eye, pose.aim]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(WorldError::NonFinite {
                what: "отчёт тела игрока",
            });
        }
        valid_dt(dt, "отчёт тела игрока")?;
        if !std::mem::take(&mut self.player.stepped) {
            return Err(WorldError::PlayerNotStepped);
        }
        self.remember_player_body(pose.feet);
        let tuning = self.tuning.clone();
        let mut cues = PlayerCues::default();
        if let Some(step) = self.player.walked.take() {
            self.walk_noises(&tuning, &step, pose.feet);
        }
        let (blink_marker, blink_cooldown) = self.blink(&tuning, &pose, dt, space, &mut cues);
        let takedown = self.takedown(&tuning, &pose, dt, space, &mut cues);
        let exposure = activity_exposure(&tuning.player, self.player.activity());
        Ok(PlayerReport {
            exposure,
            blink_marker,
            blink_cooldown,
            takedown,
            cues,
        })
    }

    /// Сценарное устранение (тесты, отладка): игрок из `from` подтягивается в позу `pose` лицом к
    /// `face`, жертва выводится из строя в ближайшем такте. Подсказки показа уходят с ближайшим
    /// шагом. Сценарий сильнее режима: правило (`can_use`, выбор жертвы) не проверяется, игрок
    /// уходит в подход из любого режима — так устроены сценарные команды стенда (`Takedown`).
    pub fn start_player_takedown(
        &mut self,
        victim: AgentIndex,
        from: Vec3,
        pose: Vec3,
        face: Vec3,
    ) -> Result<(), WorldError> {
        if !self.agents.contains(victim) {
            return Err(WorldError::UnknownAgent(victim));
        }
        if ![from, pose, face].iter().all(|v| v.is_finite()) {
            return Err(WorldError::NonFinite {
                what: "сценарное устранение",
            });
        }
        let tuning = self.tuning.clone();
        let mut cues = std::mem::take(&mut self.player.cues);
        self.player.takedown_kind = DownKind::Kill;
        self.begin_takedown(victim, from, pose, face, &tuning, &mut cues);
        self.player.cues = cues;
        Ok(())
    }

    /// Управление отключено насовсем (миссия окончена).
    pub fn lock_player(&mut self) {
        let tuning = self.tuning.clone();
        let mut cues = std::mem::take(&mut self.player.cues);
        let locked = PlayerMode::Locked { left: None };
        self.player.enter(locked, &tuning, &mut cues);
        self.player.cues = cues;
    }

    /// Тело перенесено извне (появление, тесты): шаги и приземление считаются заново.
    pub fn reset_player_motion(&mut self, on_floor: bool) {
        self.player.reset_motion(on_floor);
    }

    /// Путь: точка по доле пройденного, кивок при подъёме, по прибытии — конец пути.
    fn traverse_step(
        &mut self,
        path: TraversePath,
        mut clock: TraverseClock,
        dt: f64,
        tuning: &GameTuning,
        cues: &mut PlayerCues,
    ) -> PlayerMotion {
        let progress = clock.advance(dt);
        let feet = path.point(tuning, progress);
        self.player.mode = PlayerMode::Traverse { path, clock };
        if let Some(feel) = path.feel(progress) {
            cues.feel = Some(feel);
        }
        if clock.finished() {
            self.finish(path, feet, tuning, cues);
        }
        PlayerMotion::Place { feet }
    }

    /// Режим «на земле»: нарочное забирание или перемахивание, иначе шаг модели передвижения.
    fn ground_step(
        &mut self,
        tuning: &GameTuning,
        intent: &PlayerIntent,
        body: &PlayerBody,
        dt: f64,
        space: &impl SpatialQuery,
        cues: &mut PlayerCues,
    ) -> (PlayerMotion, Option<LocomotionStep>) {
        if let Some(plan) =
            mode::find_mantle(tuning, intent, body, self.player.motor.crouching(), space)
        {
            self.player.start_mantle(&plan, body.feet, tuning, cues);
            return (PlayerMotion::Still, None);
        }
        if let Some(plan) = mode::lower_plan(tuning, intent, body, space) {
            let lower = mode::lower(plan, body.feet, tuning);
            self.player.enter(lower, tuning, cues);
            return (PlayerMotion::Still, None);
        }
        let player = &mut self.player;
        let crouching = player.motor.crouching();
        let can_stand = !crouching || {
            let stand = traversal::player_rules(tuning, false).body;
            let lifted = body.feet + Vec3::Y * tuning.abilities.ledge.surface_skin;
            space.body_fits(lifted, stand)
        };
        let context = BodyContext {
            velocity: body.velocity,
            on_floor: body.on_floor,
            can_stand,
            feet_height: body.feet.y,
            floor_normal: body.floor_normal,
        };
        let step = player.motor.step(
            &tuning.player,
            &tuning.noise,
            intent.locomotion,
            context,
            dt as f32,
        );
        player.last = Some(step);
        player.walked = Some(step);
        let motion = PlayerMotion::Walk {
            velocity: step.velocity,
            was_on_floor: body.on_floor,
        };
        (motion, Some(step))
    }

    /// Шумы шага модели: шаг, скрежет подката, приземление — на груди после движения.
    fn walk_noises(&mut self, tuning: &GameTuning, step: &LocomotionStep, feet: Vec3) {
        let at = chest(tuning, feet, self.player.motor.crouching());
        let noises = [
            (NoiseEvent::Footstep, step.footstep_radius),
            (NoiseEvent::Slide, step.slide_noise_radius),
            (NoiseEvent::Landing, step.landing_radius),
        ];
        for (event, radius) in noises {
            if let Some(radius) = radius.filter(|r| *r > 0.0) {
                self.player_actions.push(PlayerAction::Noise {
                    event,
                    position: at,
                    radius: Some(radius),
                });
            }
        }
    }

    /// Конец пути: прибытие рывка, вершина уступа, поза убийства.
    fn finish(
        &mut self,
        path: TraversePath,
        feet: Vec3,
        tuning: &GameTuning,
        cues: &mut PlayerCues,
    ) {
        match path {
            TraversePath::Blink { plan, .. } => self.finish_blink(&plan, feet, tuning, cues),
            TraversePath::Lower { plan, .. } => self.player.finish_lower(&plan, tuning, cues),
            TraversePath::Mantle {
                start,
                top,
                entry_speed,
                kind,
            } => {
                let exit = traversal::mantle_exit_velocity(
                    start,
                    top,
                    &tuning.abilities.mantle,
                    entry_speed,
                    kind,
                );
                self.player.land(exit, tuning, cues);
            }
            TraversePath::Approach { .. } => {
                cues.velocity = Some(Vec3::ZERO);
                let left = Some(f64::from(tuning.abilities.takedown.duration));
                self.player.enter(PlayerMode::Locked { left }, tuning, cues);
            }
        }
    }

    /// Прибытие рывка: шум прибытия на груди, исход рывка, присед в низкой точке, вис или
    /// земля.
    fn finish_blink(
        &mut self,
        plan: &BlinkPlan,
        feet: Vec3,
        tuning: &GameTuning,
        cues: &mut PlayerCues,
    ) {
        let at = chest(tuning, feet, self.player.motor.crouching());
        self.player_actions.push(PlayerAction::Noise {
            event: NoiseEvent::BlinkArrival,
            position: at,
            radius: None,
        });
        self.player_actions.push(PlayerAction::BlinkFinished {
            outcome: plan.outcome,
            feet,
        });
        cues.feel = Some(ViewEvent::BlinkArrive);
        let player = &mut self.player;
        if plan.crouched {
            player.motor.enter_crouch();
        }
        match (plan.outcome, plan.ledge) {
            (BlinkOutcome::Hang, Some(ledge)) => {
                let climb = traversal::hang_mantle_plan(&tuning.abilities.mantle, ledge);
                player.enter(PlayerMode::Hang { climb }, tuning, cues);
            }
            _ => player.land(plan.exit_velocity, tuning, cues),
        }
    }

    /// Телепорт: перезарядка, прицел, рывок по отпусканию. Возвращает метку и перезарядку.
    fn blink(
        &mut self,
        tuning: &GameTuning,
        pose: &PlayerPose,
        dt: f64,
        space: &impl SpatialQuery,
        cues: &mut PlayerCues,
    ) -> (Option<BlinkPlan>, Option<f64>) {
        let blink = &tuning.abilities.blink;
        let player = &mut self.player;
        let cooldown = player.blink.tick(dt, blink.cooldown);
        if matches!(
            player.can_use(AbilityId::Blink, &tuning.abilities),
            Err(Refusal::Busy | Refusal::Carrying)
        ) {
            player.aiming = false;
            player.aim_plan = None;
            return (None, cooldown);
        }
        if player.intent.blink_held {
            player.aiming = true;
            player.aim_plan = if player.blink.is_ready() {
                let rules = traversal::player_rules(tuning, false);
                traversal::plan_blink(space, &rules, pose.feet, pose.eye, pose.aim)
            } else {
                None
            };
            return (player.aim_plan, cooldown);
        }
        if player.aiming {
            player.aiming = false;
            if let Some(plan) = player.aim_plan.take() {
                player.blink.trigger(blink.cooldown);
                cues.fov_kick = Some((blink.fov_kick_deg, blink.travel_time));
                let path = TraversePath::Blink {
                    from: pose.feet,
                    plan,
                };
                player.enter(mode::traverse(path, blink.travel_time), tuning, cues);
            }
        }
        (None, cooldown)
    }

    /// Тихое убийство: выбор жертвы по агентам мира, план — устранение в этом такте, нажатие без
    /// плана по истечении буфера — отказ.
    fn takedown(
        &mut self,
        tuning: &GameTuning,
        pose: &PlayerPose,
        dt: f64,
        space: &impl SpatialQuery,
        cues: &mut PlayerCues,
    ) -> TakedownView {
        if self
            .player
            .can_use(AbilityId::Takedown, &tuning.abilities)
            .is_err()
        {
            self.player.takedown = TakedownAssist::new();
            return TakedownView::None;
        }
        let attacker = Attacker {
            feet: pose.feet,
            chest: chest(tuning, pose.feet, self.player.motor.crouching()),
            look: pose.aim,
            sliding: self.player.motor.sliding(),
        };
        let (agents, victims) = self.takedown_victims();
        let rules = takedown::player_rules(tuning);
        let intent = self.player.intent;
        let pressed = intent.attack_pressed || intent.knockout_pressed;
        if pressed {
            // Обе клавиши в одном кадре — оглушение: из двух исходов он обратимый.
            self.player.takedown_kind = if intent.knockout_pressed {
                DownKind::KnockOut
            } else {
                DownKind::Kill
            };
        }
        let (hint, plan) = self
            .player
            .takedown
            .step(space, &rules, &attacker, &victims, pressed, dt as f32);
        let refusal = self.player.takedown.take_refusal();
        let view = hint_view(hint, &agents, &victims, &attacker);
        if let Some(plan) = plan
            && let Some(&victim) = agents.get(plan.index)
        {
            self.begin_takedown(victim, pose.feet, plan.pose_feet, plan.face, tuning, cues);
            return TakedownView::None;
        }
        let refused = refusal.and_then(|r| {
            let at = victims.iter().position(|v| v.id == r.victim)?;
            Some((agents[at], r.reason))
        });
        if let Some((victim, reason)) = refused {
            self.player_actions
                .push(PlayerAction::Refused { victim, reason });
        }
        view
    }

    /// Живые агенты мира как жертвы правила выбора. Индекс агента — id жертвы: по нему отказ и
    /// план называют агента. Поза, грудь и взгляд — из пакета поз, тревога — из команды агента
    /// прошлого такта.
    fn takedown_victims(&self) -> (Vec<AgentIndex>, Vec<Victim>) {
        self.agents
            .iter()
            .filter(|(_, agent)| agent.is_active())
            .map(|(index, agent)| {
                let victim = Victim {
                    id: i64::from(index.get()),
                    feet: agent.pose().position,
                    chest: agent.chest(),
                    forward: agent.pose().forward,
                    state: agent.command().display.awareness,
                };
                (index, victim)
            })
            .unzip()
    }

    /// Устранение решено: жертва падает в ближайшем такте, игрок подтягивается в позу.
    fn begin_takedown(
        &mut self,
        victim: AgentIndex,
        from: Vec3,
        pose: Vec3,
        face: Vec3,
        tuning: &GameTuning,
        cues: &mut PlayerCues,
    ) {
        // Вид — по клавише нажатия; сценарное устранение ставит убийство перед вызовом.
        let kind = self.player.takedown_kind;
        self.player_actions
            .push(PlayerAction::Takedown { victim, kind });
        let t = &tuning.abilities.takedown;
        // Горизонталь поворота и нулевое направление разбирает показ (`Player.turn_towards`).
        cues.turn = Some((face, t.snap_time));
        let path = TraversePath::Approach { from, pose };
        self.player
            .enter(mode::traverse(path, t.snap_time), tuning, cues);
    }

    /// Действия игрока этого кадра — в такте, после команд Godot. Шумы копятся в `heard`.
    pub(super) fn apply_player_actions(
        &mut self,
        heard: &mut Vec<crate::perception::system::HeardNoise>,
    ) {
        for action in std::mem::take(&mut self.player_actions) {
            match action {
                PlayerAction::Noise {
                    event,
                    position,
                    radius,
                } => self.emit_noise(event, position, radius, None, heard),
                PlayerAction::Takedown { victim, kind } => self.take_down(victim, kind, heard),
                PlayerAction::Refused { victim, reason } => {
                    let refusal = WorldEvent::TakedownRefused { victim, reason };
                    self.events.push(self.clock.tick(), refusal);
                }
                PlayerAction::BlinkFinished { outcome, feet } => {
                    let event = WorldEvent::BlinkFinished { outcome, feet };
                    self.events.push(self.clock.tick(), event);
                }
            }
        }
    }
}

/// Подсказка правила выбора для показа: индексы жертв — в агентов мира.
fn hint_view(
    hint: TakedownHint,
    agents: &[AgentIndex],
    victims: &[Victim],
    attacker: &Attacker,
) -> TakedownView {
    match hint {
        TakedownHint::None => TakedownView::None,
        TakedownHint::Ready(i) => agents
            .get(i)
            .map_or(TakedownView::None, |&a| TakedownView::Ready(a)),
        TakedownHint::Blocked(i, reason) => match (agents.get(i), victims.get(i)) {
            (Some(&victim), Some(v)) => TakedownView::Blocked {
                victim,
                reason,
                below: takedown::victim_below(attacker, v),
            },
            _ => TakedownView::None,
        },
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod lower_tests;

#[cfg(test)]
mod edge_rule_tests;
