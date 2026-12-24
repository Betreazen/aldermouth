//! Фасад ощущений камеры игрока. Передвижение игрока живёт в мире ядра (`WorldHost.player_step`).

use godot::prelude::*;
use stealth_core::glam::Vec3;
use stealth_core::locomotion::Gait;
use stealth_core::view_feel::{
    LeanSpring, ViewEvent, ViewFeel as CoreViewFeel, ViewFeelInput, ViewPose,
};

use crate::config::GameConfig;
use crate::convert::{to_vec3, to_vector3};
use crate::player_frame::PlayerStepView;

// ---------------------------------------------------------------------------------------------
// Ощущения камеры
// ---------------------------------------------------------------------------------------------

/// Слой ощущений камеры: покачивание, проседание, поле зрения, крен, высота глаз. Вызывается раз в
/// физический кадр; камера интерполирует две последние позы.
#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct ViewFeel {
    config: Gd<GameConfig>,
    feel: CoreViewFeel,
    pose: ViewPose,
    lean: LeanSpring,
}

#[godot_api]
impl ViewFeel {
    #[constant]
    const EVENT_NONE: i64 = ViewEvent::NONE_CODE;
    #[constant]
    const EVENT_HANG_CATCH: i64 = ViewEvent::HANG_CATCH_CODE;
    /// Подъём на уступ; `event_value` — прогресс 0..1.
    #[constant]
    const EVENT_MANTLE: i64 = ViewEvent::MANTLE_CODE;
    #[constant]
    const EVENT_BLINK_ARRIVE: i64 = ViewEvent::BLINK_ARRIVE_CODE;

    #[func]
    fn create(config: Gd<GameConfig>) -> Gd<Self> {
        Gd::from_object(Self {
            config,
            feel: CoreViewFeel::new(),
            pose: ViewPose::default(),
            lean: LeanSpring::new(),
        })
    }

    /// Шаг ощущений по итогу шага игрока `step` (`WorldHost.player_step`): если тело двигала не модель
    /// передвижения, походка считается «стоит» и шаги, приземление и прыжок не учитываются.
    /// `local_velocity` — скорость тела в его осях (x — вправо), `vertical_snap` — скачок по высоте
    /// от ступени или прилипания к полу, м.
    #[func]
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        step: Gd<PlayerStepView>,
        on_floor: bool,
        local_velocity: Vector3,
        vertical_snap: f32,
        event_code: i64,
        event_value: f32,
        delta: f64,
    ) {
        let tuning = self.config.bind().tuning();
        let step = step.bind();
        let last = step.locomotion();
        let velocity = to_vec3(local_velocity);
        let input = ViewFeelInput {
            gait: last.map_or(Gait::Idle, |s| s.gait),
            on_floor,
            crouching: step.crouching(),
            horizontal_speed: Vec3::new(velocity.x, 0.0, velocity.z).length(),
            local_velocity: velocity,
            stride_phase: last.map_or(0.0, |s| s.stride_phase),
            stride_parity: last.is_some_and(|s| s.stride_parity),
            landing_impact: last.and_then(|s| s.landing_impact),
            jumped: last.is_some_and(|s| s.jumped),
            vertical_snap,
            event: ViewEvent::from_code(event_code, event_value),
        };
        self.pose = self.feel.step(
            &tuning.player,
            &tuning.abilities.mantle,
            &input,
            delta as f32,
        );
    }

    /// Смещение камеры от глаз в осях тела (x — вправо, y — вверх), м.
    #[func]
    fn offset(&self) -> Vector3 {
        to_vector3(self.pose.offset)
    }

    /// Тангаж, радианы (отрицательный — взгляд ниже).
    #[func]
    fn pitch(&self) -> f32 {
        self.pose.pitch
    }

    /// Крен, радианы.
    #[func]
    fn roll(&self) -> f32 {
        self.pose.roll
    }

    /// Прибавка к полю зрения, градусы.
    #[func]
    fn fov_add(&self) -> f32 {
        self.pose.fov_add
    }

    /// Высота глаз над ступнями без покачивания, м (до первого шага — стоя).
    #[func]
    fn eye_height(&self) -> f32 {
        if self.pose.eye_height > 0.0 {
            self.pose.eye_height
        } else {
            self.config.bind().tuning().player.body.stand_eye_height
        }
    }

    /// Шаг пружины выглядывания к цели `target` (−1 — влево, +1 — вправо). Возвращает долю наклона.
    #[func]
    fn step_lean(&mut self, target: f32, delta: f64) -> f32 {
        let tuning = self.config.bind().tuning();
        self.lean.step(&tuning.player.camera, target, delta as f32)
    }

    /// Сразу выпрямиться (вис, подъём, тихое убийство).
    #[func]
    fn reset_lean(&mut self) {
        self.lean.reset();
    }
}
