//! Граница кадра игрока Godot ↔ мир ядра: вход шага, итог шага и итог
//! отчёта тела. Только перевод типов: правила — в `stealth_core::world::player`.
//!
//! GDScript заполняет `PlayerStepInput` каждый кадр, `WorldHost.player_step` отдаёт
//! `PlayerStepView` (как двигать тело и что показать), `WorldHost.report_player_pose` —
//! `PlayerReportView` (заметность, метка телепорта, подсказка устранения).

use godot::prelude::*;
use stealth_core::activity::Load;
use stealth_core::glam::Vec3;
use stealth_core::locomotion::{FallDamage, Gait, LocomotionInput, LocomotionStep};
use stealth_core::takedown::TakedownHint;
use stealth_core::world::{
    PlayerBody, PlayerCues, PlayerIntent, PlayerMotion, PlayerReport, PlayerStep, TakedownView,
};

use crate::convert::{to_vec3, to_vector3};

/// Вид движения тела в `PlayerStepView.motion`. Порядок стабилен.
pub(crate) mod motion {
    /// Скорость в тело, ступени и `move_and_slide`.
    pub const WALK: i64 = 0;
    /// Перенести ступни в `feet`.
    pub const PLACE: i64 = 1;
    /// Скорость в тело и `move_and_slide` без ступеней (тело без управления).
    pub const DRIFT: i64 = 2;
    /// Тело не двигается.
    pub const STILL: i64 = 3;
}

/// Вход шага игрока: намерение (ввод в мировых осях) и тело на начало кадра.
#[derive(GodotClass)]
#[class(init, base = RefCounted)]
pub struct PlayerStepInput {
    /// Направление движения в мире по вводу (без вертикали, длина ≤ 1).
    #[var]
    wish_dir: Vector3,
    /// Ввод движения как есть: есть ли он (перемахивание — только на ходу).
    #[var]
    move_input: Vector2,
    /// Взгляд тела по горизонтали (`-global_basis.z`).
    #[var]
    facing: Vector3,
    #[var]
    run: bool,
    #[var]
    slow: bool,
    #[var]
    crouch: bool,
    #[var]
    jump_pressed: bool,
    #[var]
    jump_held: bool,
    #[var]
    forward_pressed: bool,
    #[var]
    blink_held: bool,
    #[var]
    attack_pressed: bool,
    #[var]
    knockout_pressed: bool,
    /// Тело на начало кадра.
    #[var]
    feet: Vector3,
    #[var]
    velocity: Vector3,
    #[var]
    on_floor: bool,
    /// Нормаль пола от движка; в воздухе — вверх.
    #[var]
    #[init(val = Vector3::UP)]
    floor_normal: Vector3,
}

// Регистрирует класс и его свойства в Godot; своих методов у класса нет.
#[godot_api]
impl PlayerStepInput {}

impl PlayerStepInput {
    pub(crate) fn to_core(&self) -> (PlayerIntent, PlayerBody) {
        let intent = PlayerIntent {
            locomotion: LocomotionInput {
                wish_dir: to_vec3(self.wish_dir),
                facing: to_vec3(self.facing),
                run: self.run,
                slow: self.slow,
                crouch: self.crouch,
                jump: self.jump_pressed,
                // Ноши пока нет: признак «несёт тело» включит перенос.
                load: Load::Free,
            },
            moving: self.move_input != Vector2::ZERO,
            jump_held: self.jump_held,
            forward_pressed: self.forward_pressed,
            blink_held: self.blink_held,
            attack_pressed: self.attack_pressed,
            knockout_pressed: self.knockout_pressed,
        };
        let body = PlayerBody {
            feet: to_vec3(self.feet),
            velocity: to_vec3(self.velocity),
            on_floor: self.on_floor,
            floor_normal: to_vec3(self.floor_normal),
        };
        (intent, body)
    }
}

/// Перемены тела и камеры от входа в режим и прибытия (общее у итогов шага и отчёта).
#[derive(Debug, Clone, Copy, Default)]
struct CueFields {
    has_velocity: bool,
    velocity: Vector3,
    has_turn: bool,
    turn_direction: Vector3,
    turn_duration: f32,
    reset_lean: bool,
    feel_event: i64,
    feel_value: f32,
    fov_kick_deg: f32,
    fov_kick_time: f32,
}

impl CueFields {
    fn of(cues: &PlayerCues) -> Self {
        let (feel_event, feel_value) = cues.feel.map_or((0, 0.0), |e| (e.code(), e.value()));
        let (turn_direction, turn_duration) = cues.turn.unwrap_or((Vec3::ZERO, 0.0));
        let (fov_kick_deg, fov_kick_time) = cues.fov_kick.unwrap_or((0.0, 0.0));
        Self {
            has_velocity: cues.velocity.is_some(),
            velocity: to_vector3(cues.velocity.unwrap_or(Vec3::ZERO)),
            has_turn: cues.turn.is_some(),
            turn_direction: to_vector3(turn_direction),
            turn_duration,
            reset_lean: cues.reset_lean,
            feel_event,
            feel_value,
            fov_kick_deg,
            fov_kick_time,
        }
    }
}

/// Итог шага игрока: как двигать тело и что показать.
#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct PlayerStepView {
    /// `WorldHost.MOTION_*`.
    #[var(no_set)]
    motion: i64,
    /// Скорость для `MOTION_WALK` и `MOTION_DRIFT`.
    #[var(no_set)]
    motion_velocity: Vector3,
    /// Тело было на полу до шага (`MOTION_WALK`: ступени).
    #[var(no_set)]
    was_on_floor: bool,
    /// Ступни для `MOTION_PLACE`.
    #[var(no_set)]
    feet: Vector3,
    /// Стойка после шага: форма тела меняется после движения.
    #[var(no_set)]
    crouching: bool,
    /// Режим после шага (`WorldHost.PLAYER_*`).
    #[var(no_set)]
    mode: i64,
    /// Задать телу скорость после движения (`velocity`): вход в путь и вис, прибытие.
    #[var(no_set)]
    has_velocity: bool,
    #[var(no_set)]
    velocity: Vector3,
    /// Плавный поворот тела к `turn_direction` за `turn_duration` секунд.
    #[var(no_set)]
    has_turn: bool,
    #[var(no_set)]
    turn_direction: Vector3,
    #[var(no_set)]
    turn_duration: f32,
    #[var(no_set)]
    reset_lean: bool,
    /// Событие ощущений камеры (`ViewFeel.EVENT_*`) и его значение.
    #[var(no_set)]
    feel_event: i64,
    #[var(no_set)]
    feel_value: f32,
    /// Последствия приземления: `WorldHost.FALL_*` и тяжесть несмертельного падения.
    #[var(no_set)]
    fall_damage: i64,
    #[var(no_set)]
    fall_severity: f32,
    /// Шаг модели этого кадра (тело двигала модель передвижения).
    #[var(no_set)]
    motor_stepped: bool,
    /// Походка шага модели (`PlayerMotor` прежде: `WorldHost.GAIT_*`); без шага — стоит.
    #[var(no_set)]
    gait: i64,
    /// Радиусы шумов шага модели (отладка, тесты); 0 — шума не было.
    #[var(no_set)]
    footstep_radius: f32,
    #[var(no_set)]
    landing_radius: f32,
    locomotion: Option<LocomotionStep>,
}

#[godot_api]
impl PlayerStepView {}

impl PlayerStepView {
    pub(crate) fn from_core(step: &PlayerStep, mode: i64) -> Gd<Self> {
        let (motion, motion_velocity, was_on_floor, feet) = match step.motion {
            PlayerMotion::Walk {
                velocity,
                was_on_floor,
            } => (motion::WALK, velocity, was_on_floor, Vec3::ZERO),
            PlayerMotion::Place { feet } => (motion::PLACE, Vec3::ZERO, false, feet),
            PlayerMotion::Drift { velocity } => (motion::DRIFT, velocity, false, Vec3::ZERO),
            PlayerMotion::Still => (motion::STILL, Vec3::ZERO, false, Vec3::ZERO),
        };
        let cues = CueFields::of(&step.cues);
        let fall_severity = match step.fall {
            Some(FallDamage::Hurt { severity }) => severity,
            Some(FallDamage::Lethal) | None => 0.0,
        };
        let last = step.locomotion;
        Gd::from_object(Self {
            motion,
            motion_velocity: to_vector3(motion_velocity),
            was_on_floor,
            feet: to_vector3(feet),
            crouching: step.crouching,
            mode,
            has_velocity: cues.has_velocity,
            velocity: cues.velocity,
            has_turn: cues.has_turn,
            turn_direction: cues.turn_direction,
            turn_duration: cues.turn_duration,
            reset_lean: cues.reset_lean,
            feel_event: cues.feel_event,
            feel_value: cues.feel_value,
            fall_damage: step.fall.map_or(FallDamage::NONE_CODE, FallDamage::code),
            fall_severity,
            motor_stepped: last.is_some(),
            gait: last.map_or(Gait::Idle, |s| s.gait).code(),
            footstep_radius: last.and_then(|s| s.footstep_radius).unwrap_or(0.0),
            landing_radius: last.and_then(|s| s.landing_radius).unwrap_or(0.0),
            locomotion: last,
        })
    }

    /// Стойка после шага.
    pub(crate) fn crouching(&self) -> bool {
        self.crouching
    }

    /// Шаг модели этого кадра для слоя ощущений камеры.
    pub(crate) fn locomotion(&self) -> Option<LocomotionStep> {
        self.locomotion
    }

    /// Итог «ничего не сделано» (ошибка входа уже в журнале): тело стоит.
    pub(crate) fn still(mode: i64, crouching: bool) -> Gd<Self> {
        let step = PlayerStep {
            motion: PlayerMotion::Still,
            locomotion: None,
            fall: None,
            crouching,
            cues: PlayerCues::default(),
        };
        Self::from_core(&step, mode)
    }
}

/// Итог отчёта тела: заметность, метка телепорта, подсказка устранения, перемены тела.
#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct PlayerReportView {
    /// Заметность занятия: в цель восприятия игрока.
    #[var(no_set)]
    exposure: f32,
    /// Режим после отчёта (`WorldHost.PLAYER_*`): телепорт и устранение могли начать путь.
    #[var(no_set)]
    mode: i64,
    /// Метка прибытия телепорта: показать в `marker` с цветом исхода `marker_outcome`
    /// (`TraversalSolver.OUTCOME_*`); иначе скрыть.
    #[var(no_set)]
    marker_visible: bool,
    #[var(no_set)]
    marker: Vector3,
    #[var(no_set)]
    marker_outcome: i64,
    /// Подсказка устранения: `TakedownSolver.HINT_*`, агент (−1 — нет), причина `BLOCK_*`,
    /// жертва ниже героя (для `BLOCK_HEIGHT_GAP` — удар сверху).
    #[var(no_set)]
    takedown_hint: i64,
    #[var(no_set)]
    takedown_agent: i64,
    #[var(no_set)]
    takedown_block: i64,
    #[var(no_set)]
    takedown_below: bool,
    #[var(no_set)]
    has_velocity: bool,
    #[var(no_set)]
    velocity: Vector3,
    #[var(no_set)]
    has_turn: bool,
    #[var(no_set)]
    turn_direction: Vector3,
    #[var(no_set)]
    turn_duration: f32,
    #[var(no_set)]
    reset_lean: bool,
    /// Толчок поля зрения рывка: градусы и время, с.
    #[var(no_set)]
    has_fov_kick: bool,
    #[var(no_set)]
    fov_kick_deg: f32,
    #[var(no_set)]
    fov_kick_time: f32,
}

#[godot_api]
impl PlayerReportView {}

impl PlayerReportView {
    pub(crate) fn from_core(report: &PlayerReport, mode: i64) -> Gd<Self> {
        let cues = CueFields::of(&report.cues);
        let (hint, agent, block, below) = match report.takedown {
            TakedownView::None => (TakedownHint::NONE_CODE, -1, 0, false),
            TakedownView::Ready(agent) => {
                (TakedownHint::READY_CODE, i64::from(agent.get()), 0, false)
            }
            TakedownView::Blocked {
                victim,
                reason,
                below,
            } => (
                TakedownHint::BLOCKED_CODE,
                i64::from(victim.get()),
                reason.code(),
                below,
            ),
        };
        let marker = report.blink_marker;
        Gd::from_object(Self {
            exposure: report.exposure,
            mode,
            marker_visible: marker.is_some(),
            marker: to_vector3(marker.map_or(Vec3::ZERO, |p| p.marker)),
            marker_outcome: marker.map_or(0, |p| p.outcome.code()),
            takedown_hint: hint,
            takedown_agent: agent,
            takedown_block: block,
            takedown_below: below,
            has_velocity: cues.has_velocity,
            velocity: cues.velocity,
            has_turn: cues.has_turn,
            turn_direction: cues.turn_direction,
            turn_duration: cues.turn_duration,
            reset_lean: cues.reset_lean,
            has_fov_kick: report.cues.fov_kick.is_some(),
            fov_kick_deg: cues.fov_kick_deg,
            fov_kick_time: cues.fov_kick_time,
        })
    }

    /// Итог «ничего не сделано» (ошибка входа уже в журнале): заметность прежняя.
    pub(crate) fn unchanged(exposure: f32, mode: i64) -> Gd<Self> {
        let report = PlayerReport {
            exposure,
            blink_marker: None,
            blink_cooldown: None,
            takedown: TakedownView::None,
            cues: PlayerCues::default(),
        };
        Self::from_core(&report, mode)
    }
}

#[cfg(test)]
mod tests {
    use godot::prelude::{Vector2, Vector3};
    use stealth_core::glam::Vec3;

    use super::PlayerStepInput;

    #[test]
    fn to_core_maps_every_field() {
        let input = PlayerStepInput {
            wish_dir: Vector3::new(0.1, 0.2, 0.3),
            move_input: Vector2::new(0.0, -1.0),
            facing: Vector3::new(0.4, 0.5, 0.6),
            run: true,
            slow: false,
            crouch: true,
            jump_pressed: false,
            jump_held: true,
            forward_pressed: true,
            blink_held: false,
            attack_pressed: true,
            knockout_pressed: false,
            feet: Vector3::new(7.0, 7.5, 8.0),
            velocity: Vector3::new(1.0, 2.0, 3.0),
            on_floor: true,
            floor_normal: Vector3::new(0.0, 0.8, 0.6),
        };
        let (intent, body) = input.to_core();
        let l = intent.locomotion;
        assert_eq!(l.wish_dir, Vec3::new(0.1, 0.2, 0.3));
        assert_eq!(l.facing, Vec3::new(0.4, 0.5, 0.6));
        assert!(l.run && !l.slow && l.crouch && !l.jump);
        assert!(intent.moving && intent.jump_held && intent.forward_pressed);
        assert!(!intent.blink_held && intent.attack_pressed && !intent.knockout_pressed);
        assert_eq!(body.feet, Vec3::new(7.0, 7.5, 8.0));
        assert_eq!(body.velocity, Vec3::new(1.0, 2.0, 3.0));
        assert!(body.on_floor);
        assert_eq!(body.floor_normal, Vec3::new(0.0, 0.8, 0.6));

        let idle = PlayerStepInput {
            move_input: Vector2::ZERO,
            jump_pressed: true,
            blink_held: true,
            ..input
        };
        let (intent, _) = idle.to_core();
        assert!(!intent.moving && intent.locomotion.jump && intent.blink_held);
    }
}
