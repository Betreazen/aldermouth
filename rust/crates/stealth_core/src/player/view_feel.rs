//! Ощущения камеры от первого лица: покачивание головы, проседание при приземлении, поле зрения,
//! крен, плавная высота глаз и поза подката (глаза ниже, лёгкий крен, шире обзор).
//!
//! Модель отвечает на вопрос «как сместить камеру относительно глаз», без Godot. Работает с шагом
//! физического кадра, а камера в Godot интерполирует две последние позы. На правила игры (прицел,
//! телепорт, тихое убийство) поза не влияет: они берут глаза без покачивания.
//!
//! Источники приёмов: покачивание по пройденному пути (expressobits/character-controller, MIT),
//! пружина проседания и экспоненциальное сглаживание, независимые от FPS (Squirrel Eiserloh, «Juicing
//! Your Cameras With Math», GDC 2016), сглаживание рывка камеры на ступени (majikayogames, CC0).

use std::f32::consts::{PI, TAU};

use glam::Vec3;

use crate::config::{CameraTuning, MantleTuning, PlayerTuning, ViewTuning};
use crate::locomotion::Gait;

/// Разовое событие для камеры, которое не следует из передвижения.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ViewEvent {
    /// Игрок повис на уступе: короткий провал «на руках».
    HangCatch,
    /// Идёт подъём на уступ, `progress` в [0, 1]: кивок вниз на вершине.
    MantleNod { progress: f32 },
    /// Прибыл телепортом: сбросить сглаживание ступеней, чтобы рывок не «догонялся» камерой
    /// (`HangCatch` тоже сбрасывает: вис после рывка приходит в том же кадре).
    BlinkArrive,
}

impl ViewEvent {
    pub const NONE_CODE: i64 = 0;
    pub const HANG_CATCH_CODE: i64 = 1;
    pub const MANTLE_CODE: i64 = 2;
    pub const BLINK_ARRIVE_CODE: i64 = 3;

    /// Код события для Godot (`ViewFeel.EVENT_*`).
    pub const fn code(self) -> i64 {
        match self {
            Self::HangCatch => Self::HANG_CATCH_CODE,
            Self::MantleNod { .. } => Self::MANTLE_CODE,
            Self::BlinkArrive => Self::BLINK_ARRIVE_CODE,
        }
    }

    /// Параметр события для Godot: прогресс подъёма, у остальных 0.
    pub const fn value(self) -> f32 {
        match self {
            Self::MantleNod { progress } => progress,
            Self::HangCatch | Self::BlinkArrive => 0.0,
        }
    }

    /// Событие по коду из Godot. `value` — параметр события (прогресс подъёма).
    pub fn from_code(code: i64, value: f32) -> Option<Self> {
        match code {
            Self::HANG_CATCH_CODE => Some(Self::HangCatch),
            Self::MANTLE_CODE => Some(Self::MantleNod { progress: value }),
            Self::BLINK_ARRIVE_CODE => Some(Self::BlinkArrive),
            _ => None,
        }
    }
}

/// Что модель знает о теле на этом кадре.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewFeelInput {
    pub gait: Gait,
    pub on_floor: bool,
    pub crouching: bool,
    pub horizontal_speed: f32,
    /// Скорость в осях тела: x — вправо, y — вверх, z — назад.
    pub local_velocity: Vec3,
    pub stride_phase: f32,
    pub stride_parity: bool,
    pub landing_impact: Option<f32>,
    pub jumped: bool,
    /// Скачок тела по высоте от ступени или прилипания к полу (не от скорости), м.
    pub vertical_snap: f32,
    pub event: Option<ViewEvent>,
}

impl Default for ViewFeelInput {
    fn default() -> Self {
        Self {
            gait: Gait::Idle,
            on_floor: true,
            crouching: false,
            horizontal_speed: 0.0,
            local_velocity: Vec3::ZERO,
            stride_phase: 0.0,
            stride_parity: false,
            landing_impact: None,
            jumped: false,
            vertical_snap: 0.0,
            event: None,
        }
    }
}

/// Поза камеры относительно тела. Углы — в радианах, поле зрения — в градусах.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ViewPose {
    /// Смещение от точки глаз в осях тела (x — вправо, y — вверх).
    pub offset: Vec3,
    /// Тангаж: отрицательный — взгляд ниже.
    pub pitch: f32,
    /// Крен: положительный — против часовой (как `rotation.z` в Godot).
    pub roll: f32,
    pub fov_add: f32,
    /// Высота глаз над ступнями без покачивания.
    pub eye_height: f32,
}

/// Недодемпфированная пружина `x'' = −ω²x − 2ζωx'`, шаг считается точно (аналитически), поэтому
/// результат не зависит от частоты кадров.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Spring {
    x: f32,
    v: f32,
}

impl Spring {
    fn step(&mut self, hz: f32, damping: f32, dt: f32) {
        let omega = TAU * hz;
        let omega_d = omega * (1.0 - damping * damping).sqrt();
        let decay = (-damping * omega * dt).exp();
        let (sin, cos) = (omega_d * dt).sin_cos();
        let (x0, v0) = (self.x, self.v);
        self.x = decay * (x0 * cos + (v0 + damping * omega * x0) / omega_d * sin);
        self.v = decay * (v0 * cos - (omega * omega * x0 + damping * omega * v0) / omega_d * sin);
    }

    /// Толчок, после которого пружина из покоя доходит ровно до `-depth` (дно) и возвращается.
    fn kick(&mut self, depth: f32, hz: f32, damping: f32) {
        if depth <= 0.0 {
            return;
        }
        let omega = TAU * hz;
        let root = (1.0 - damping * damping).sqrt();
        let omega_d = omega * root;
        let time_to_peak = (root / damping).atan() / omega_d;
        self.v -= depth * omega * (damping * omega * time_to_peak).exp();
    }
}

/// Амплитуды покачивания одной походки.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct BobAmplitude {
    vertical: f32,
    lateral: f32,
    roll: f32,
}

impl BobAmplitude {
    fn of(view: &ViewTuning, gait: Gait) -> Option<Self> {
        let (vertical, lateral, roll_deg) = match gait {
            Gait::Idle => return None,
            // Подкат скользит, а не шагает: амплитуда гаснет до нуля тем же двухступенчатым
            // сглаживанием, что и при смене походки, поэтому вход в подкат без рывка камеры.
            Gait::Slide => return Some(Self::default()),
            // Медленный шаг качает как ход, но слабее: вес покачивания — доля скорости хода.
            Gait::Walk | Gait::SlowWalk => (
                view.walk_bob_vertical,
                view.walk_bob_lateral,
                view.walk_bob_roll_deg,
            ),
            Gait::Run => (
                view.run_bob_vertical,
                view.run_bob_lateral,
                view.run_bob_roll_deg,
            ),
            Gait::Sneak => (
                view.sneak_bob_vertical,
                view.sneak_bob_lateral,
                view.sneak_bob_roll_deg,
            ),
        };
        Some(Self {
            vertical,
            lateral,
            roll: roll_deg.to_radians(),
        })
    }

    fn approach(self, target: Self, weight: f32) -> Self {
        Self {
            vertical: lerp(self.vertical, target.vertical, weight),
            lateral: lerp(self.lateral, target.lateral, weight),
            roll: lerp(self.roll, target.roll, weight),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ViewFeel {
    time: f32,
    bob_weight: f32,
    /// Амплитуды сглаживаются двумя ступенями с одной скоростью: смена походки без излома движения.
    amplitude_lead: BobAmplitude,
    amplitude: BobAmplitude,
    /// Фаза и нога, на которых держится покачивание (замирает, пока игрок стоит).
    phase: f32,
    parity: bool,
    dip: Spring,
    dip_pitch: Spring,
    step_offset: f32,
    fov_add: f32,
    strafe_roll: f32,
    /// Положение между стойками: 0 — стоя, 1 — присев.
    stance: f32,
    /// Вес позы подката: 0 — нет, 1 — полностью в подкате.
    slide: f32,
}

impl ViewFeel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Крен от стрейфа без покачивания (для проверок и отладки), радианы.
    pub fn strafe_roll(&self) -> f32 {
        self.strafe_roll
    }

    pub fn step(
        &mut self,
        player: &PlayerTuning,
        mantle: &MantleTuning,
        input: &ViewFeelInput,
        dt: f32,
    ) -> ViewPose {
        let view = &player.view;
        self.time += dt;

        let (bob, bob_roll) = self.bob(player, input, dt);
        let breathing =
            view.idle_sway * (1.0 - self.bob_weight) * (TAU * view.idle_sway_hz * self.time).sin();

        self.landing(view, input, dt);
        self.smooth_steps(view, input, dt);
        self.update_fov(player, input, dt);
        self.update_strafe_roll(player, input, dt);
        self.update_stance(player, input.crouching, dt);
        self.update_slide(view, input.gait == Gait::Slide, dt);
        let slide = smoothstep(self.slide);

        let nod = match input.event {
            Some(ViewEvent::MantleNod { progress }) => {
                -mantle.pitch_nod_deg.to_radians() * (PI * progress.clamp(0.0, 1.0)).sin()
            }
            _ => 0.0,
        };

        ViewPose {
            offset: Vec3::new(
                bob.x,
                bob.y + breathing + self.dip.x + self.step_offset,
                0.0,
            ),
            pitch: self.dip_pitch.x + nod,
            roll: bob_roll + self.strafe_roll + view.slide_roll_deg.to_radians() * slide,
            fov_add: self.fov_add + view.slide_fov_add_deg * slide,
            eye_height: self.eye_height(player) - view.slide_eye_drop * slide,
        }
    }

    /// Покачивание в такт шагам: нижняя точка — в момент шага (фаза 0), то есть ровно тогда, когда
    /// шаг слышит охрана. Боковое раскачивание и крен — один цикл на два шага.
    fn bob(&mut self, player: &PlayerTuning, input: &ViewFeelInput, dt: f32) -> (Vec3, f32) {
        let view = &player.view;
        let blend = blend_weight(view.bob_blend_rate, dt);
        let target_amplitude = BobAmplitude::of(view, input.gait);
        let gait_speed = gait_speed(player, input.gait);
        let target_weight = match (input.on_floor, target_amplitude, gait_speed) {
            (true, Some(_), Some(speed)) => (input.horizontal_speed / speed).clamp(0.0, 1.0),
            _ => 0.0,
        };
        self.bob_weight = lerp(self.bob_weight, target_weight, blend);
        if let Some(amplitude) = target_amplitude {
            self.amplitude_lead = self.amplitude_lead.approach(amplitude, blend);
            self.amplitude = self.amplitude.approach(self.amplitude_lead, blend);
            self.phase = input.stride_phase;
            self.parity = input.stride_parity;
        }

        let w = self.bob_weight;
        let a = self.amplitude;
        let vertical = -a.vertical * w * (1.0 + (TAU * self.phase).cos()) * 0.5;
        let side = (PI * (self.phase + f32::from(u8::from(self.parity)))).sin();
        (
            Vec3::new(a.lateral * w * side, vertical, 0.0),
            a.roll * w * side,
        )
    }

    fn landing(&mut self, view: &ViewTuning, input: &ViewFeelInput, dt: f32) {
        let (hz, damping) = (view.landing_spring_hz, view.landing_damping);
        self.dip.step(hz, damping, dt);
        self.dip_pitch.step(hz, damping, dt);

        if let Some(impact) = input.landing_impact
            && impact >= view.landing_min_impact
        {
            let depth = (view.landing_dip_per_impact * impact).min(view.landing_dip_max);
            let pitch = (view.landing_pitch_per_impact_deg * impact)
                .min(view.landing_pitch_max_deg)
                .to_radians();
            self.dip.kick(depth, hz, damping);
            self.dip_pitch.kick(pitch, hz, damping);
        }
        if input.jumped {
            self.dip.kick(view.jump_dip, hz, damping);
        }
        if input.event == Some(ViewEvent::HangCatch) {
            self.dip.kick(view.hang_catch_dip, hz, damping);
        }
    }

    /// Тело уже на ступени, а камера догоняет его плавно.
    fn smooth_steps(&mut self, view: &ViewTuning, input: &ViewFeelInput, dt: f32) {
        // После рывка или виса тело переместилось не ступенью: догонять камерой нечего.
        if matches!(
            input.event,
            Some(ViewEvent::BlinkArrive | ViewEvent::HangCatch)
        ) {
            self.step_offset = 0.0;
            return;
        }
        self.step_offset *= (-view.step_smoothing_rate * dt).exp();
        if input.vertical_snap.abs() >= view.step_smoothing_min {
            self.step_offset -= input.vertical_snap;
        }
    }

    /// Поле зрения растёт с фактической скоростью, а не с кнопкой бега: упёрся в стену — не растёт.
    fn update_fov(&mut self, player: &PlayerTuning, input: &ViewFeelInput, dt: f32) {
        let (view, l) = (&player.view, &player.locomotion);
        let span = l.run_speed - l.walk_speed;
        let run_share = if span > 0.0 {
            ((input.horizontal_speed - l.walk_speed) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let crouch = if input.crouching {
            view.crouch_fov_add_deg
        } else {
            0.0
        };
        let target = view.run_fov_add_deg * run_share + crouch;
        self.fov_add = lerp(self.fov_add, target, blend_weight(view.fov_rate, dt));
    }

    fn update_strafe_roll(&mut self, player: &PlayerTuning, input: &ViewFeelInput, dt: f32) {
        let view = &player.view;
        let share = (input.local_velocity.x / player.locomotion.walk_speed).clamp(-1.0, 1.0);
        let target = -view.strafe_roll_deg.to_radians() * share;
        self.strafe_roll = lerp(self.strafe_roll, target, blend_weight(view.tilt_rate, dt));
    }

    fn update_stance(&mut self, player: &PlayerTuning, crouching: bool, dt: f32) {
        let target = if crouching { 1.0 } else { 0.0 };
        let step = dt / player.body.stance_transition_time;
        self.stance = if self.stance < target {
            (self.stance + step).min(target)
        } else {
            (self.stance - step).max(target)
        };
    }

    /// Поза подката набирается и уходит экспонентой: без излома при входе и выходе.
    fn update_slide(&mut self, view: &ViewTuning, sliding: bool, dt: f32) {
        let target = if sliding { 1.0 } else { 0.0 };
        self.slide = lerp(self.slide, target, blend_weight(view.slide_blend_rate, dt));
    }

    fn eye_height(&self, player: &PlayerTuning) -> f32 {
        let b = &player.body;
        lerp(
            b.stand_eye_height,
            b.crouch_eye_height,
            smoothstep(self.stance),
        )
    }
}

/// Выглядывание: доля наклона в [−1, 1] ведётся пружиной `x'' = k·(цель − x) − c·x'` с
/// жёсткостью `lean_stiffness` и затуханием `lean_damping` (`player.toml` → `[camera]`). Шаг точный,
/// поэтому от частоты кадров не зависит; лёгкий перелёт — часть ощущения «качнулся и замер».
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LeanSpring {
    spring: Spring,
    target: f32,
}

impl LeanSpring {
    pub fn new() -> Self {
        Self::default()
    }

    /// Шаг к цели `target` (−1 — влево, +1 — вправо). Возвращает текущую долю наклона.
    pub fn step(&mut self, camera: &CameraTuning, target: f32, dt: f32) -> f32 {
        let target = target.clamp(-1.0, 1.0);
        // Пружина считается относительно цели: смена цели не рвёт скорость наклона.
        self.spring.x += self.target - target;
        self.target = target;
        let omega = camera.lean_stiffness.sqrt();
        let damping = camera.lean_damping / (2.0 * omega);
        self.spring.step(omega / TAU, damping, dt);
        self.amount()
    }

    /// Текущая доля наклона.
    pub fn amount(&self) -> f32 {
        self.target + self.spring.x
    }

    /// Сразу выпрямиться (вис, подъём, тихое убийство).
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

fn gait_speed(player: &PlayerTuning, gait: Gait) -> Option<f32> {
    let l = &player.locomotion;
    match gait {
        Gait::Idle => None,
        Gait::Walk | Gait::SlowWalk => Some(l.walk_speed),
        // Вес покачивания в подкате — как на бегу; сама амплитуда подката нулевая.
        Gait::Slide => Some(l.run_speed),
        Gait::Run => Some(l.run_speed),
        Gait::Sneak => Some(l.crouch_speed),
    }
}

/// Доля пути к цели за кадр при экспоненциальном сглаживании со скоростью `rate` (1/с).
fn blend_weight(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Плавный переход 0 → 1 с нулевой скоростью на краях.
fn smoothstep(s: f32) -> f32 {
    s * s * (3.0 - 2.0 * s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GameTuning;
    use crate::locomotion::{BodyContext, LocomotionInput, LocomotionModel};
    use crate::test_support::tuning;

    const DT: f32 = 1.0 / 60.0;

    struct Rig {
        t: GameTuning,
        feel: ViewFeel,
        motor: LocomotionModel,
        velocity: Vec3,
    }

    /// Один кадр: модель передвижения на ровном полу и камера по её результату.
    #[derive(Debug, Clone, Copy)]
    struct Frame {
        pose: ViewPose,
        stepped: bool,
        gait: Gait,
    }

    impl Rig {
        fn new() -> Self {
            Self {
                t: tuning(),
                feel: ViewFeel::new(),
                motor: LocomotionModel::new(),
                velocity: Vec3::ZERO,
            }
        }

        fn walk(&mut self, input: LocomotionInput) -> Frame {
            let body = BodyContext {
                velocity: self.velocity,
                on_floor: true,
                can_stand: true,
                feet_height: 0.0,
                floor_normal: Vec3::Y,
            };
            let s = self
                .motor
                .step(&self.t.player, &self.t.noise, input, body, DT);
            self.velocity = s.velocity;
            let input = ViewFeelInput {
                gait: s.gait,
                on_floor: true,
                crouching: s.crouching,
                horizontal_speed: Vec3::new(s.velocity.x, 0.0, s.velocity.z).length(),
                local_velocity: Vec3::new(0.0, 0.0, s.velocity.z),
                stride_phase: s.stride_phase,
                stride_parity: s.stride_parity,
                landing_impact: s.landing_impact,
                jumped: s.jumped,
                ..ViewFeelInput::default()
            };
            Frame {
                pose: self.feel(&input),
                stepped: s.stepped,
                gait: s.gait,
            }
        }

        fn feel(&mut self, input: &ViewFeelInput) -> ViewPose {
            self.feel
                .step(&self.t.player, &self.t.abilities.mantle, input, DT)
        }
    }

    fn forward(run: bool, crouch: bool) -> LocomotionInput {
        LocomotionInput {
            wish_dir: Vec3::NEG_Z,
            facing: Vec3::NEG_Z,
            run,
            crouch,
            ..LocomotionInput::default()
        }
    }

    /// Покачивание без «дыхания»: дыхание при полном весе покачивания равно нулю.
    fn steady_frames(input: LocomotionInput) -> Vec<Frame> {
        let mut rig = Rig::new();
        for _ in 0..120 {
            rig.walk(input);
        }
        (0..300).map(|_| rig.walk(input)).collect()
    }

    fn max_abs(values: impl Iterator<Item = f32>) -> f32 {
        values.fold(0.0, |m, v| m.max(v.abs()))
    }

    #[test]
    fn steady_bob_matches_gait_amplitudes() {
        let t = tuning();
        let v = &t.player.view;
        for (input, vertical, lateral) in [
            (
                forward(false, false),
                v.walk_bob_vertical,
                v.walk_bob_lateral,
            ),
            (forward(true, false), v.run_bob_vertical, v.run_bob_lateral),
            (
                forward(false, true),
                v.sneak_bob_vertical,
                v.sneak_bob_lateral,
            ),
        ] {
            let frames = steady_frames(input);
            let y = max_abs(frames.iter().map(|f| f.pose.offset.y));
            let x = max_abs(frames.iter().map(|f| f.pose.offset.x));
            assert!((y - vertical).abs() <= vertical * 0.05, "{input:?}: y {y}");
            assert!((x - lateral).abs() <= lateral * 0.05, "{input:?}: x {x}");
        }
    }

    #[test]
    fn bob_bottoms_out_on_footstep() {
        let frames = steady_frames(forward(false, false));
        for i in 1..frames.len() - 1 {
            let y = frames[i].pose.offset.y;
            let is_minimum = y < frames[i - 1].pose.offset.y && y <= frames[i + 1].pose.offset.y;
            if is_minimum {
                let near_step = (i - 1..=i + 1).any(|j| frames[j].stepped);
                assert!(near_step, "дно покачивания на кадре {i} без шага рядом");
            }
        }
    }

    #[test]
    fn bob_fades_after_stopping_and_never_jumps() {
        let t = tuning();
        let mut rig = Rig::new();
        let mut frames = Vec::new();
        let script = [
            (forward(false, false), 90),
            (forward(true, false), 90),
            (forward(false, true), 90),
        ];
        for (input, count) in script {
            for _ in 0..count {
                frames.push(rig.walk(input).pose);
            }
        }
        // Остановка: тормозим до походки «стоит», затем ещё 0,4 с.
        let stop = LocomotionInput::default();
        loop {
            let frame = rig.walk(stop);
            frames.push(frame.pose);
            if frame.gait == Gait::Idle {
                break;
            }
        }
        for _ in 0..(0.4 / DT).round() as usize {
            frames.push(rig.walk(stop).pose);
        }
        // Скачок — отклонение от плавного продолжения движения (вторая разность), а не скорость:
        // на бегу голова честно движется быстрее 5 мм за кадр.
        for w in frames.windows(3) {
            let jump = ((w[2].offset - w[1].offset) - (w[1].offset - w[0].offset)).length();
            assert!(jump < 0.005, "скачок камеры {jump} м за кадр: {w:?}");
        }
        // Через 0,4 с после остановки остаётся только «дыхание».
        let last = frames.last().unwrap();
        let idle = t.player.view.idle_sway;
        assert!(last.offset.x.abs() < 0.002, "x {}", last.offset.x);
        assert!(last.offset.y.abs() < idle + 0.002, "y {}", last.offset.y);
    }

    /// Прогоняет приземление с ударом `impact` и возвращает вертикальные смещения по кадрам.
    fn landing_curve(impact: f32, dt: f32, seconds: f32) -> Vec<f32> {
        let t = tuning();
        let mut feel = ViewFeel::new();
        let rest = ViewFeelInput::default();
        // Дыхание исключено: смотрим только пружину.
        let mut out = Vec::new();
        let landing = ViewFeelInput {
            landing_impact: Some(impact),
            ..rest
        };
        feel.step(&t.player, &t.abilities.mantle, &landing, dt);
        out.push(feel.dip.x);
        for _ in 1..(seconds / dt).round() as usize {
            feel.step(&t.player, &t.abilities.mantle, &rest, dt);
            out.push(feel.dip.x);
        }
        out
    }

    #[test]
    fn landing_dip_has_designed_depth_and_settles() {
        let t = tuning();
        let v = &t.player.view;
        let curve = landing_curve(6.0, DT, 1.0);
        let (bottom_frame, bottom) = curve.iter().enumerate().fold(
            (0, 0.0_f32),
            |(bi, b), (i, y)| if *y < b { (i, *y) } else { (bi, b) },
        );
        let expected = (v.landing_dip_per_impact * 6.0).min(v.landing_dip_max);
        assert!(
            (-bottom - expected).abs() <= expected * 0.05,
            "дно {bottom}"
        );
        let time = bottom_frame as f32 * DT;
        assert!((0.06..=0.12).contains(&time), "дно через {time} с");
        let overshoot = curve.iter().fold(0.0_f32, |m, y| m.max(*y));
        assert!(overshoot <= expected * 0.15, "перелёт {overshoot}");
        assert!(curve[(0.6 / DT) as usize].abs() < 0.005);
    }

    #[test]
    fn landing_dip_respects_threshold_and_cap() {
        let t = tuning();
        let v = &t.player.view;
        let soft = landing_curve(1.5, DT, 0.5);
        assert!(
            soft.iter().all(|y| y.abs() < 1e-6),
            "мягкое приземление без проседания"
        );
        let hard = landing_curve(20.0, DT, 0.5);
        let bottom = hard.iter().fold(0.0_f32, |m, y| m.min(*y));
        assert!((-bottom - v.landing_dip_max).abs() <= v.landing_dip_max * 0.05);
    }

    #[test]
    fn landing_is_frame_rate_independent() {
        let fast = landing_curve(8.0, 1.0 / 60.0, 1.0);
        let slow = landing_curve(8.0, 1.0 / 30.0, 1.0);
        for (i, y) in slow.iter().enumerate() {
            let same_time = fast[i * 2];
            assert!(
                (y - same_time).abs() < 0.001,
                "кадр {i}: {y} против {same_time}"
            );
        }
    }

    fn settle(input: ViewFeelInput, seconds: f32) -> (ViewFeel, ViewPose) {
        let t = tuning();
        let mut feel = ViewFeel::new();
        let mut pose = ViewPose::default();
        for _ in 0..(seconds / DT) as usize {
            pose = feel.step(&t.player, &t.abilities.mantle, &input, DT);
        }
        (feel, pose)
    }

    #[test]
    fn fov_follows_actual_speed() {
        let t = tuning();
        let l = &t.player.locomotion;
        let moving = |gait, speed| ViewFeelInput {
            gait,
            horizontal_speed: speed,
            ..ViewFeelInput::default()
        };
        let (_, run) = settle(moving(Gait::Run, l.run_speed), 3.0);
        assert!((run.fov_add - t.player.view.run_fov_add_deg).abs() < 0.1);
        let (_, walk) = settle(moving(Gait::Walk, l.walk_speed), 3.0);
        assert!(walk.fov_add.abs() < 0.1);
        let (_, blocked) = settle(moving(Gait::Idle, 0.0), 3.0);
        assert!(
            blocked.fov_add.abs() < 0.1,
            "бег в стену не расширяет обзор"
        );
    }

    #[test]
    fn strafe_rolls_against_direction() {
        let t = tuning();
        let input = ViewFeelInput {
            local_velocity: Vec3::new(t.player.locomotion.walk_speed, 0.0, 0.0),
            ..ViewFeelInput::default()
        };
        let (feel, _) = settle(input, 2.0);
        let expected = -t.player.view.strafe_roll_deg.to_radians();
        assert!((feel.strafe_roll() - expected).abs() < 0.05_f32.to_radians());
    }

    #[test]
    fn step_jump_is_smoothed() {
        let t = tuning();
        let mut feel = ViewFeel::new();
        let rest = ViewFeelInput::default();
        let stepped = ViewFeelInput {
            vertical_snap: 0.3,
            ..rest
        };
        feel.step(&t.player, &t.abilities.mantle, &stepped, DT);
        assert!(
            (feel.step_offset + 0.3).abs() < 1e-6,
            "камера сразу на прежней высоте"
        );
        for _ in 0..(0.2 / DT).round() as usize {
            feel.step(&t.player, &t.abilities.mantle, &rest, DT);
        }
        assert!(feel.step_offset.abs() < 0.01, "через 0,2 с догнала тело");
    }

    #[test]
    fn eye_height_eases_between_stances() {
        let t = tuning();
        let b = &t.player.body;
        let crouch = ViewFeelInput {
            crouching: true,
            ..ViewFeelInput::default()
        };
        let mut feel = ViewFeel::new();
        let first = feel.step(&t.player, &t.abilities.mantle, &crouch, DT);
        let linear_drop =
            (b.stand_eye_height - b.crouch_eye_height) * DT / b.stance_transition_time;
        assert!(
            b.stand_eye_height - first.eye_height < linear_drop,
            "начало мягче линейного"
        );
        let (_, settled) = settle(crouch, 1.0);
        assert!((settled.eye_height - b.crouch_eye_height).abs() < 1e-5);
    }

    #[test]
    fn slide_lowers_eyes_tilts_and_widens_view_then_recovers() {
        let t = tuning();
        let (b, v) = (&t.player.body, &t.player.view);
        let slide_speed = t.player.locomotion.run_speed;
        let sliding = ViewFeelInput {
            gait: Gait::Slide,
            crouching: true,
            horizontal_speed: slide_speed,
            ..ViewFeelInput::default()
        };
        let crouched = ViewFeelInput {
            gait: Gait::Sneak,
            crouching: true,
            horizontal_speed: slide_speed,
            ..ViewFeelInput::default()
        };
        let (_, crouch_pose) = settle(crouched, 2.0);
        let (mut feel, slide_pose) = settle(sliding, 2.0);
        assert!(
            (slide_pose.eye_height - (b.crouch_eye_height - v.slide_eye_drop)).abs() < 1e-4,
            "глаза в подкате {}",
            slide_pose.eye_height
        );
        assert!((slide_pose.roll - v.slide_roll_deg.to_radians()).abs() < 1e-4);
        assert!((slide_pose.fov_add - crouch_pose.fov_add - v.slide_fov_add_deg).abs() < 0.05);
        assert!(
            slide_pose.offset.x.abs() < 1e-4,
            "в подкате нет покачивания"
        );

        // Выход из подката плавный: за кадр глаза поднимаются меньше, чем на 1/4 перепада.
        let first = feel.step(&t.player, &t.abilities.mantle, &crouched, DT);
        assert!(first.eye_height - slide_pose.eye_height < v.slide_eye_drop * 0.25);
        let mut pose = first;
        for _ in 0..(1.0 / DT) as usize {
            pose = feel.step(&t.player, &t.abilities.mantle, &crouched, DT);
        }
        assert!((pose.eye_height - b.crouch_eye_height).abs() < 1e-3);
        assert!(pose.roll.abs() < 1e-3);
    }

    #[test]
    fn mantle_nod_peaks_mid_climb() {
        let t = tuning();
        let mut feel = ViewFeel::new();
        let nod = ViewFeelInput {
            event: Some(ViewEvent::MantleNod { progress: 0.5 }),
            ..ViewFeelInput::default()
        };
        let pose = feel.step(&t.player, &t.abilities.mantle, &nod, DT);
        let expected = -t.abilities.mantle.pitch_nod_deg.to_radians();
        assert!((pose.pitch - expected).abs() < 1e-4);
    }

    #[test]
    fn event_codes_round_trip() {
        assert_eq!(ViewEvent::from_code(ViewEvent::NONE_CODE, 0.0), None);
        assert_eq!(
            ViewEvent::from_code(ViewEvent::HANG_CATCH_CODE, 0.0),
            Some(ViewEvent::HangCatch)
        );
        assert_eq!(
            ViewEvent::from_code(ViewEvent::MANTLE_CODE, 0.3),
            Some(ViewEvent::MantleNod { progress: 0.3 })
        );
        assert_eq!(
            ViewEvent::from_code(ViewEvent::BLINK_ARRIVE_CODE, 0.0),
            Some(ViewEvent::BlinkArrive)
        );
    }

    /// Наклон `seconds` секунд к цели `target` с шагом `dt`; возвращает кривую доли наклона.
    fn lean_curve(target: f32, dt: f32, seconds: f32) -> Vec<f32> {
        let t = tuning();
        let mut lean = LeanSpring::new();
        (0..(seconds / dt).round() as usize)
            .map(|_| lean.step(&t.player.camera, target, dt))
            .collect()
    }

    /// выглядывание — пружина: быстро доходит, чуть перелетает и успокаивается.
    #[test]
    fn lean_spring_reaches_target_with_small_overshoot() {
        let curve = lean_curve(1.0, DT, 1.5);
        let peak = curve.iter().copied().fold(0.0_f32, f32::max);
        let first_near = curve.iter().position(|&x| x >= 0.9).unwrap() as f32 * DT;
        assert!(first_near <= 0.3, "90 % наклона за {first_near} с");
        assert!(peak > 1.0 && peak < 1.1, "перелёт {peak}");
        assert!((curve.last().unwrap() - 1.0).abs() < 0.01, "успокоился");
    }

    #[test]
    fn lean_spring_is_frame_rate_independent_and_resets() {
        let at_60 = lean_curve(-1.0, 1.0 / 60.0, 0.5);
        let at_240 = lean_curve(-1.0, 1.0 / 240.0, 0.5);
        assert!((at_60.last().unwrap() - at_240.last().unwrap()).abs() < 1e-3);
        let t = tuning();
        let mut lean = LeanSpring::new();
        lean.step(&t.player.camera, 1.0, 0.1);
        lean.reset();
        assert_eq!(lean.amount(), 0.0);
        // Отпустил клавишу: наклон возвращается к нулю тем же движением.
        lean.step(&t.player.camera, 1.0, 1.5);
        let back: Vec<f32> = (0..90)
            .map(|_| lean.step(&t.player.camera, 0.0, DT))
            .collect();
        assert!(back.last().unwrap().abs() < 0.01);
    }

    #[test]
    fn lean_roll_is_about_seven_and_a_half_degrees() {
        let t = tuning();
        assert!((7.0..=8.0).contains(&t.player.camera.lean_roll_deg));
    }

    #[test]
    fn slow_walk_bobs_like_walk_but_weaker() {
        let walk = steady_frames(forward(false, false));
        let slow = steady_frames(LocomotionInput {
            slow: true,
            ..forward(false, false)
        });
        let y = |frames: &[Frame]| max_abs(frames.iter().map(|f| f.pose.offset.y));
        assert!(slow.iter().any(|f| f.gait == Gait::SlowWalk));
        assert!(y(&slow) > 0.0 && y(&slow) < y(&walk));
    }
}
