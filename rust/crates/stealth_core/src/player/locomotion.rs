//! Передвижение игрока: скорость, стойка, прыжок, подкат, шаги, заметность и урон от падения.
//!
//! Модель не двигает тело: она считает желаемую скорость, а коллизии и скольжение остаются движку
//! (`CharacterBody3D::move_and_slide`). Так логика «как ощущается бег» тестируется без сцены.
//!
//! На земле работает модель Source (`gamemovement.cpp`, Friction/Accelerate): трение отнимает долю
//! скорости, ускорение прибавляет долю целевой скорости. Разгон до любой скорости около 0,2 с, а
//! остановка идёт с коротким экспоненциальным «хвостом» — так у тела появляется масса. Прыжок
//! прощает неточность ввода: время койота после схода с края и буфер нажатия до касания земли
//! (Maddy Thorson, «Celeste and Forgiveness»).
//!
//! Режимы скорости: медленный шаг, обычный ход (по умолчанию), рывок и присед. Предел скорости
//! режима умножается на штраф за направление (вбок и назад медленнее) и при снижении сходится к новому
//! значению экспоненциально, а не обрывается. Гравитация у игрока своя (`locomotion.gravity`).
//!
//! Подкат (Dishonored 2: присед на бегу) — сцепка «бег → подкат → прыжок». Начинается по нажатию
//! приседа на земле на скорости бега или при приземлении с зажатым приседом. Тело в приседе, скорость
//! равномерно гаснет, направление можно лишь слегка довернуть (и всего не больше `max_steer_deg`), а
//! на склоне `slope_min_deg..=slope_max_deg` подкат катится вниз. Подкат кончается, когда скорость
//! упала ниже порога (в том числе об препятствие), по времени, при отпускании приседа или в полёте
//! дольше времени койота. Прыжок из подката сохраняет скорость. Встать после подката можно, только
//! если есть место (`can_stand`), иначе тело остаётся в приседе.
//!
//! Шум приземления и урон от падения считаются по высоте падения от вершины полёта, а не по скорости
//! удара: обычный прыжок на тот же уровень бесшумен при любой гравитации.

use glam::{Quat, Vec3};
use serde::Serialize;

use crate::activity::Load;
use crate::config::{
    DirectionTuning, FallDamageTuning, LocomotionTuning, NoiseTuning, PlayerTuning, SlideTuning,
};
use crate::noise::landing_radius;

/// Намерение игрока за кадр, уже переведённое в мировые координаты.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LocomotionInput {
    /// Желаемое направление по горизонтали, длина ≤ 1 (стик геймпада может дать меньше 1).
    pub wish_dir: Vec3,
    /// Куда смотрит игрок по горизонтали. Нулевой вектор — штрафа за направление нет.
    pub facing: Vec3,
    /// Рывок зажат.
    pub run: bool,
    /// Медленный шаг зажат. Важнее рывка: случайно зажатый рывок не выдаёт осторожного игрока.
    pub slow: bool,
    /// Присед зажат (нажатие для подката модель определяет сама по смене состояния).
    pub crouch: bool,
    /// Прыжок нажат на этом кадре (буфер нажатия живёт внутри модели).
    pub jump: bool,
    /// Герой несёт тело: все походки медленнее на `carry.speed_factor`, рывка и
    /// подката нет, шаг громче. Прыжок обычный. Признак включает перенос.
    pub load: Load,
}

/// Что движок знает о теле после прошлого кадра.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyContext {
    pub velocity: Vec3,
    pub on_floor: bool,
    /// Хватает ли места встать во весь рост (движок проверяет капсулой).
    pub can_stand: bool,
    /// Высота ступней, м: по ней считается высота падения.
    pub feet_height: f32,
    /// Нормаль пола под телом (если тело не на полу — `Vec3::Y`).
    pub floor_normal: Vec3,
}

impl BodyContext {
    /// Тело на ровном полу на высоте 0.
    pub fn grounded(velocity: Vec3) -> Self {
        Self {
            velocity,
            on_floor: true,
            can_stand: true,
            feet_height: 0.0,
            floor_normal: Vec3::Y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Gait {
    Idle,
    /// Обычный ход (режим по умолчанию).
    Walk,
    /// Рывок.
    Run,
    Sneak,
    Slide,
    /// Медленный шаг.
    SlowWalk,
}

impl Gait {
    /// Числовой код для Godot. Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Idle => 0,
            Self::Walk => 1,
            Self::Run => 2,
            Self::Sneak => 3,
            Self::Slide => 4,
            Self::SlowWalk => 5,
        }
    }
}

/// Режим скорости: от него зависят предел скорости и штраф за направление.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedMode {
    SlowWalk,
    Walk,
    Run,
    Crouch,
}

impl SpeedMode {
    /// Предел скорости режима вперёд, м/с.
    pub fn speed(self, l: &LocomotionTuning) -> f32 {
        match self {
            Self::SlowWalk => l.slow_walk_speed,
            Self::Walk => l.walk_speed,
            Self::Run => l.run_speed,
            Self::Crouch => l.crouch_speed,
        }
    }

    /// Множители «вбок» и «назад».
    fn penalties(self, d: &DirectionTuning) -> (f32, f32) {
        match self {
            Self::SlowWalk => (d.slow_walk_side, d.slow_walk_back),
            Self::Walk => (d.walk_side, d.walk_back),
            Self::Run => (d.run_side, d.run_back),
            Self::Crouch => (d.crouch_side, d.crouch_back),
        }
    }
}

/// Множитель к пределу скорости по углу `angle_deg` (0 — вперёд, 180 — назад) между вводом и
/// взглядом. Вперёд и наискось вперёд — 1; в зоне «вбок» — множитель вбок, в зоне «назад» — назад.
/// На границах зон множитель меняется линейно на ширине `blend_deg`: без ступенек для стика.
pub fn direction_factor(d: &DirectionTuning, mode: SpeedMode, angle_deg: f32) -> f32 {
    let (side, back) = mode.penalties(d);
    let half = d.blend_deg * 0.5;
    let ramp = |edge: f32| ((angle_deg - (edge - half)) / d.blend_deg).clamp(0.0, 1.0);
    let to_side = lerp(1.0, side, ramp(d.side_from_deg));
    lerp(to_side, back, ramp(d.back_from_deg))
}

/// Урон от падения.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum FallDamage {
    /// Ранен: `severity` в (0, 1) — доля пути от порога урона до смертельной высоты.
    Hurt {
        severity: f32,
    },
    Lethal,
}

impl FallDamage {
    pub const NONE_CODE: i64 = 0;
    pub const HURT_CODE: i64 = 1;
    pub const LETHAL_CODE: i64 = 2;

    /// Числовой код для Godot. Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Hurt { .. } => Self::HURT_CODE,
            Self::Lethal => Self::LETHAL_CODE,
        }
    }
}

/// Урон от падения с высоты `fall_height` (от вершины свободного падения до приземления), м.
/// Высоту обнуляет любое внешнее перемещение (телепорт, подъём, вис), поэтому рывок — не падение.
/// `onto_target` — приземление на жертву (удар сверху): гасит урон ниже смертельной высоты,
/// но смертельное падение остаётся смертельным.
pub fn fall_damage(
    t: &FallDamageTuning,
    fall_height: f32,
    onto_target: bool,
) -> Option<FallDamage> {
    if fall_height >= t.lethal_height {
        Some(FallDamage::Lethal)
    } else if fall_height >= t.min_height && !onto_target {
        let severity = (fall_height - t.min_height) / (t.lethal_height - t.min_height);
        Some(FallDamage::Hurt { severity })
    } else {
        None
    }
}

/// Результат шага передвижения.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LocomotionStep {
    pub velocity: Vec3,
    pub crouching: bool,
    pub gait: Gait,
    pub jumped: bool,
    /// Идёт подкат.
    pub sliding: bool,
    /// На этом кадре сделан шаг (нога коснулась земли), даже бесшумный.
    pub stepped: bool,
    /// Радиус шума шага, если на этом кадре случился шаг и он слышен.
    pub footstep_radius: Option<f32>,
    /// Радиус шума подката, если на этом кадре подкат шумит.
    pub slide_noise_radius: Option<f32>,
    /// Радиус шума приземления, если игрок приземлился на этом кадре.
    pub landing_radius: Option<f32>,
    /// Скорость удара о землю, если игрок приземлился на этом кадре (м/с, ≥ 0).
    pub landing_impact: Option<f32>,
    /// Высота падения от вершины полёта, если игрок приземлился на этом кадре (м, ≥ 0).
    pub fall_height: Option<f32>,
    /// Урон от падения, если приземление на этом кадре ранит.
    pub fall_damage: Option<FallDamage>,
    /// Фаза шага в [0, 1): 0 — момент шага (и шума). Для покачивания камеры.
    pub stride_phase: f32,
    /// Какая нога: меняется на каждом шаге.
    pub stride_parity: bool,
    /// Желаемая горизонтальная скорость по вводу (длина ввода × предел скорости), м/с.
    pub wish_speed: f32,
    /// Насколько игрока легко заметить сейчас.
    pub exposure: f32,
}

/// Идущий подкат.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct Slide {
    /// Сколько секунд длится подкат.
    elapsed: f32,
    /// Путь с последнего шума подката, м.
    noise_progress: f32,
    /// Направление в начале подката: доворот считается от него.
    start_dir: Vec3,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LocomotionModel {
    crouching: bool,
    stride_progress: f32,
    /// Длина шага походки, по которой копился `stride_progress`; 0 — ещё не шли.
    stride_length: f32,
    stride_parity: bool,
    was_on_floor: bool,
    air_vertical_speed: f32,
    /// Самая высокая точка ступней в текущем полёте; `None` — на земле.
    air_apex: Option<f32>,
    /// Сколько секунд тело не на земле (для времени койота).
    time_since_floor: f32,
    /// После схода с края уже прыгнули: второй прыжок в воздухе запрещён.
    coyote_spent: bool,
    /// Сколько ещё секунд помнится нажатие прыжка.
    jump_buffer_left: f32,
    slide: Option<Slide>,
    /// Сколько ещё секунд новый подкат недоступен.
    slide_cooldown_left: f32,
    /// Присед был зажат на прошлом кадре (нажатие — смена «не зажат → зажат»).
    crouch_held: bool,
    /// Присед зажат с подката, из которого прыгнули: не действует до отпускания.
    crouch_latched: bool,
    /// Скорость прыжка из подката: в воздухе управление её не гасит, м/с (0 — обычный прыжок).
    air_carry_speed: f32,
    /// Текущий предел скорости, м/с: растёт сразу, снижается плавно.
    speed_limit: f32,
}

impl Default for LocomotionModel {
    fn default() -> Self {
        Self::new()
    }
}

impl LocomotionModel {
    pub fn new() -> Self {
        Self {
            crouching: false,
            stride_progress: 0.0,
            stride_length: 0.0,
            stride_parity: false,
            was_on_floor: true,
            air_vertical_speed: 0.0,
            air_apex: None,
            time_since_floor: 0.0,
            coyote_spent: false,
            jump_buffer_left: 0.0,
            slide: None,
            slide_cooldown_left: 0.0,
            crouch_held: false,
            crouch_latched: false,
            air_carry_speed: 0.0,
            speed_limit: 0.0,
        }
    }

    pub fn crouching(&self) -> bool {
        self.crouching
    }

    pub fn sliding(&self) -> bool {
        self.slide.is_some()
    }

    /// Тело оказалось в приседе извне: забрался в низкий проём или телепортировался в низкую точку
    /// Встаёт по обычным правилам — когда присед отпущен и есть место (`can_stand`).
    pub fn enter_crouch(&mut self) {
        self.crouching = true;
    }

    /// Тело выпрямилось извне: повисло на руках после спуска с края. Встать — по месту
    /// проверил тот, кто повесил (место тела в висе).
    pub fn leave_crouch(&mut self) {
        self.crouching = false;
    }

    /// Сбрасывает накопленное состояние после телепорта, виса и других внешних перемещений.
    /// Время койота после внешнего перемещения не действует: прыгнуть из воздуха после рывка нельзя.
    /// Подкат обрывается (перезарядка подката продолжает идти). Высота падения считается заново —
    /// от точки, где тело оставило внешнее перемещение.
    pub fn reset_motion(&mut self, on_floor: bool) {
        self.stride_progress = 0.0;
        self.stride_length = 0.0;
        self.was_on_floor = on_floor;
        self.air_vertical_speed = 0.0;
        self.air_apex = None;
        self.time_since_floor = if on_floor { 0.0 } else { f32::INFINITY };
        self.coyote_spent = !on_floor;
        self.jump_buffer_left = 0.0;
        self.slide = None;
        self.air_carry_speed = 0.0;
    }

    pub fn step(
        &mut self,
        player: &PlayerTuning,
        noise: &NoiseTuning,
        input: LocomotionInput,
        body: BodyContext,
        dt: f32,
    ) -> LocomotionStep {
        let l = &player.locomotion;
        let carrying = input.load == Load::Body;

        let crouch_pressed = input.crouch && !self.crouch_held;
        self.crouch_held = input.crouch;
        if !input.crouch {
            self.crouch_latched = false;
        }
        let wants_crouch = input.crouch && !self.crouch_latched;
        self.slide_cooldown_left = (self.slide_cooldown_left - dt).max(0.0);

        let landing = self.detect_landing(body);
        self.update_floor_time(body.on_floor, dt);
        if body.on_floor {
            self.air_carry_speed = 0.0;
        }

        let mut horizontal = Vec3::new(body.velocity.x, 0.0, body.velocity.z);
        if landing.is_some_and(|(_, height)| height >= l.landing_brake_min_height) {
            // Жёсткое приземление гасит разгон: падение с крыши не продолжается бегом.
            horizontal *= 1.0 - l.landing_brake;
        }
        let slide_started = self.update_slide(
            player,
            SlideTrigger {
                wants_crouch,
                pressed: crouch_pressed,
                landed: landing.is_some(),
                on_floor: body.on_floor,
                carrying,
            },
            &mut horizontal,
            dt,
        );
        self.update_stance(wants_crouch || self.slide.is_some(), body.can_stand);

        let wish = clamp_length(Vec3::new(input.wish_dir.x, 0.0, input.wish_dir.z), 1.0);
        let moving = wish.length_squared() > 0.0;
        let mode = self.speed_mode(input, moving);
        let load_factor = if carrying {
            player.carry.speed_factor
        } else {
            1.0
        };
        let target_limit = mode.speed(l)
            * load_factor
            * direction_factor(&player.direction, mode, wish_angle(wish, input.facing));
        self.update_speed_limit(l, target_limit, dt);
        let wish_speed = wish.length() * self.speed_limit;
        let wish_dir = wish.normalize_or_zero();

        let was_sliding = self.slide.is_some();
        let jumped = self.try_jump(player, input, wants_crouch, body, dt);
        if jumped && was_sliding {
            // Прыжок из подката: встаёт, сохраняет скорость; зажатый присед ждёт отпускания.
            self.end_slide(&player.slide);
            self.crouch_latched = input.crouch;
            self.air_carry_speed = horizontal.length();
        }
        let vertical = if jumped {
            l.jump_velocity
        } else {
            fall_velocity(l, body.velocity.y, body.on_floor, dt)
        }
        .max(-l.max_fall_speed);

        if let Some(slide) = self.slide {
            // В воздухе (кочка, время койота) скорость подката сохраняется.
            if body.on_floor && !slide_started {
                horizontal = slide_velocity(
                    &player.slide,
                    l.gravity,
                    SlideMotion {
                        velocity: horizontal,
                        wish_dir,
                        start_dir: slide.start_dir,
                        floor_normal: body.floor_normal,
                    },
                    dt,
                );
            }
        } else if body.on_floor {
            // В кадре приземления скорость ещё «воздушная», а в кадре прыжка трения нет.
            if landing.is_none() && !jumped {
                horizontal = apply_friction(horizontal, l.stop_speed, l.ground_friction, dt);
            }
            horizontal = accelerate(horizontal, wish_dir, wish_speed, l.ground_accel_rate, dt);
        } else {
            // После прыжка из подката управление в воздухе не гасит его скорость.
            let air_speed = wish_speed.max(self.air_carry_speed * wish.length());
            horizontal = move_toward(horizontal, wish_dir * air_speed, l.air_acceleration * dt);
        }

        let speed = horizontal.length();
        let gait = self.classify_gait(player, noise, speed, mode, body.on_floor);
        let (stepped, footstep_radius) =
            self.advance_stride(player, noise, gait, speed, carrying, dt);
        let slide_noise_radius = self.advance_slide_noise(noise, slide_started, speed, dt);
        let fall_height = landing.map(|(_, height)| height);

        LocomotionStep {
            velocity: Vec3::new(horizontal.x, vertical, horizontal.z),
            crouching: self.crouching,
            gait,
            jumped,
            sliding: self.slide.is_some(),
            stepped,
            footstep_radius,
            slide_noise_radius,
            landing_radius: fall_height.and_then(|h| landing_radius(&noise.landing, h)),
            landing_impact: landing.map(|(impact, _)| impact),
            fall_height,
            fall_damage: fall_height.and_then(|h| fall_damage(&player.fall_damage, h, false)),
            stride_phase: self.stride_phase(),
            stride_parity: self.stride_parity,
            wish_speed,
            exposure: exposure(player, self.crouching, gait),
        }
    }

    /// Режим скорости: присед важнее всего, затем медленный шаг, затем рывок (только при вводе и не
    /// с телом).
    fn speed_mode(&self, input: LocomotionInput, moving: bool) -> SpeedMode {
        if self.crouching {
            SpeedMode::Crouch
        } else if input.slow {
            SpeedMode::SlowWalk
        } else if input.run && moving && input.load == Load::Free {
            SpeedMode::Run
        } else {
            SpeedMode::Walk
        }
    }

    /// Предел скорости растёт сразу (разгон и так занимает ≈ 0,2 с), а снижается экспонентой
    /// `speed_limit_blend_rate`: конец рывка, присед или поворот вбок не обрывают скорость.
    fn update_speed_limit(&mut self, l: &LocomotionTuning, target: f32, dt: f32) {
        self.speed_limit = if target >= self.speed_limit {
            target
        } else {
            target + (self.speed_limit - target) * (-l.speed_limit_blend_rate * dt).exp()
        };
    }

    fn update_stance(&mut self, wants_crouch: bool, can_stand: bool) {
        if wants_crouch {
            self.crouching = true;
        } else if self.crouching && can_stand {
            self.crouching = false;
        }
    }

    /// Приземлился ли игрок на этом кадре: `Some((скорость удара, высота падения))`.
    fn detect_landing(&mut self, body: BodyContext) -> Option<(f32, f32)> {
        let landed = body.on_floor && !self.was_on_floor;
        let impact = self.air_vertical_speed;
        let apex = self.air_apex;
        if body.on_floor {
            self.air_vertical_speed = 0.0;
            self.air_apex = None;
        } else {
            self.air_vertical_speed = (-body.velocity.y).max(0.0);
            self.air_apex = Some(apex.map_or(body.feet_height, |a| a.max(body.feet_height)));
        }
        self.was_on_floor = body.on_floor;
        landed.then(|| {
            let height = apex.map_or(0.0, |a| (a - body.feet_height).max(0.0));
            (impact, height)
        })
    }

    /// Время в воздухе для койота (и для подката, который переживает короткий отрыв от пола).
    fn update_floor_time(&mut self, on_floor: bool, dt: f32) {
        if on_floor {
            self.time_since_floor = 0.0;
            self.coyote_spent = false;
        } else {
            self.time_since_floor += dt;
        }
    }

    /// Начинает, продолжает или заканчивает подкат. `horizontal` — горизонтальная скорость тела;
    /// в начале подката к ней прибавляется рывок. Возвращает, начался ли подкат на этом кадре.
    fn update_slide(
        &mut self,
        player: &PlayerTuning,
        trigger: SlideTrigger,
        horizontal: &mut Vec3,
        dt: f32,
    ) -> bool {
        let s = &player.slide;
        let speed = horizontal.length();
        if let Some(slide) = self.slide.as_mut() {
            slide.elapsed += dt;
            let airborne = self.time_since_floor > player.locomotion.coyote_time;
            let ends = !trigger.wants_crouch
                || speed < s.exit_speed
                || slide.elapsed >= s.max_duration
                || airborne;
            if ends {
                self.end_slide(s);
            }
            return false;
        }
        let starts = trigger.on_floor
            && !trigger.carrying
            && trigger.wants_crouch
            && (trigger.pressed || trigger.landed)
            && speed >= s.min_entry_speed
            && self.slide_cooldown_left <= 0.0;
        if !starts {
            return false;
        }
        if !trigger.landed {
            // Рывок только с земли: цепочка «прыжок — приземление в подкат» не разгоняет бесконечно.
            let boosted = speed.max((speed + s.boost).min(s.max_entry_speed));
            *horizontal *= boosted / speed;
        }
        self.slide = Some(Slide {
            elapsed: 0.0,
            noise_progress: 0.0,
            start_dir: horizontal.normalize_or_zero(),
        });
        true
    }

    fn end_slide(&mut self, s: &SlideTuning) {
        self.slide = None;
        self.slide_cooldown_left = s.cooldown;
    }

    /// Шум подката: в момент начала и дальше через каждые `interval` метров.
    fn advance_slide_noise(
        &mut self,
        noise: &NoiseTuning,
        started: bool,
        speed: f32,
        dt: f32,
    ) -> Option<f32> {
        let n = &noise.slide;
        let slide = self.slide.as_mut()?;
        let pulse = if started {
            true
        } else {
            slide.noise_progress += speed * dt;
            if slide.noise_progress >= n.interval {
                slide.noise_progress = (slide.noise_progress - n.interval).min(n.interval);
                true
            } else {
                false
            }
        };
        (pulse && n.radius > 0.0).then_some(n.radius)
    }

    /// Время койота и буфер прыжка. Возвращает, прыгнул ли игрок на этом кадре.
    fn try_jump(
        &mut self,
        player: &PlayerTuning,
        input: LocomotionInput,
        wants_crouch: bool,
        body: BodyContext,
        dt: f32,
    ) -> bool {
        let l = &player.locomotion;
        if input.jump {
            self.jump_buffer_left = l.jump_buffer_time;
        } else {
            self.jump_buffer_left = (self.jump_buffer_left - dt).max(0.0);
        }

        let grounded =
            body.on_floor || (!self.coyote_spent && self.time_since_floor <= l.coyote_time);
        // Прыжок с зажатым приседом не делается: иначе капсула мигнёт «встал — присел» за кадр.
        // Исключение — прыжок из подката: после него зажатый присед не действует до отпускания.
        let can_rise =
            (!wants_crouch || self.slide.is_some()) && (!self.crouching || body.can_stand);
        let fires = self.jump_buffer_left > 0.0 && grounded && can_rise;
        if fires {
            self.crouching = false;
            self.jump_buffer_left = 0.0;
            self.coyote_spent = true;
        }
        fires
    }

    fn classify_gait(
        &self,
        player: &PlayerTuning,
        noise: &NoiseTuning,
        speed: f32,
        mode: SpeedMode,
        on_floor: bool,
    ) -> Gait {
        let moving_threshold = noise.footsteps.min_speed_ratio * player.locomotion.walk_speed;
        if self.slide.is_some() {
            Gait::Slide
        } else if !on_floor || speed < moving_threshold {
            Gait::Idle
        } else {
            match mode {
                SpeedMode::Crouch => Gait::Sneak,
                SpeedMode::SlowWalk => Gait::SlowWalk,
                SpeedMode::Run => Gait::Run,
                SpeedMode::Walk => Gait::Walk,
            }
        }
    }

    /// Копит пройденный путь. Возвращает (шаг сделан, радиус шума шага).
    ///
    /// С телом радиус шага любой походки умножается на `carry_radius_factor`, а у приседа — своя
    /// база `carry_crouch_radius`: бесшумный присед × множитель остался бы бесшумным.
    ///
    /// Фаза шага не сбрасывается при остановке и сохраняется при смене походки (путь пересчитывается
    /// на новую длину шага): покачивание камеры, построенное на фазе, не прыгает.
    ///
    /// Быстрее скорости походки (присел на бегу, ещё не затормозив) шаг удлиняется, а не учащается:
    /// темп шагов не выше естественного для походки, и камера не трясётся мелкой дрожью.
    fn advance_stride(
        &mut self,
        player: &PlayerTuning,
        noise: &NoiseTuning,
        gait: Gait,
        speed: f32,
        carrying: bool,
        dt: f32,
    ) -> (bool, Option<f32>) {
        let (f, l) = (&noise.footsteps, &player.locomotion);
        let (base_stride, gait_speed, radius) = match gait {
            Gait::Idle => return (false, None),
            Gait::Slide => {
                self.advance_slide_phase(speed, dt);
                return (false, None);
            }
            Gait::SlowWalk => (f.slow_walk_stride, l.slow_walk_speed, f.slow_walk_radius),
            Gait::Walk => (f.walk_stride, l.walk_speed, f.walk_radius),
            Gait::Run => (f.run_stride, l.run_speed, f.run_radius),
            Gait::Sneak => (f.crouch_stride, l.crouch_speed, f.crouch_radius),
        };
        let radius = match (carrying, gait) {
            (false, _) => radius,
            (true, Gait::Sneak) => f.carry_crouch_radius,
            (true, _) => radius * f.carry_radius_factor,
        };
        let stride = base_stride * (speed / gait_speed).max(1.0);
        if self.stride_length > 0.0 && self.stride_length != stride {
            self.stride_progress *= stride / self.stride_length;
        }
        self.stride_length = stride;
        self.stride_progress += speed * dt;
        if self.stride_progress < stride {
            return (false, None);
        }
        self.stride_progress = (self.stride_progress - stride).min(stride);
        self.stride_parity = !self.stride_parity;
        (true, (radius > 0.0).then_some(radius))
    }

    /// В подкате шагов нет (его шум считает `advance_slide_noise`), но фаза идёт дальше с прежней
    /// длиной шага: покачивание камеры гаснет плавно, а не замирает на полпути.
    fn advance_slide_phase(&mut self, speed: f32, dt: f32) {
        if self.stride_length <= 0.0 {
            return;
        }
        self.stride_progress += speed * dt;
        if self.stride_progress >= self.stride_length {
            self.stride_progress =
                (self.stride_progress - self.stride_length).min(self.stride_length);
            self.stride_parity = !self.stride_parity;
        }
    }

    fn stride_phase(&self) -> f32 {
        if self.stride_length > 0.0 {
            (self.stride_progress / self.stride_length).clamp(0.0, 1.0 - f32::EPSILON)
        } else {
            0.0
        }
    }
}

/// Вертикальная скорость за кадр от своей гравитации игрока (`locomotion.gravity`): на полу не
/// меняется, в воздухе растёт вниз, но не быстрее `max_fall_speed`. Одна гравитация для шага модели
/// и для тела без управления.
pub fn fall_velocity(l: &LocomotionTuning, vertical: f32, on_floor: bool, dt: f32) -> f32 {
    if on_floor {
        vertical
    } else {
        (vertical - l.gravity * dt).max(-l.max_fall_speed)
    }
}

/// Скорость тела без управления (тихое убийство, конец миссии): горизонталь гаснет сразу,
/// вертикаль — по [`fall_velocity`].
pub fn uncontrolled_velocity(
    l: &LocomotionTuning,
    velocity: Vec3,
    on_floor: bool,
    dt: f32,
) -> Vec3 {
    Vec3::new(0.0, fall_velocity(l, velocity.y, on_floor, dt), 0.0)
}

/// Заметность игрока для зрения охранников.
pub fn exposure(player: &PlayerTuning, crouching: bool, gait: Gait) -> f32 {
    let e = &player.exposure;
    if gait == Gait::Slide {
        return e.sliding;
    }
    let base = if crouching { e.crouching } else { e.standing };
    let bonus = match gait {
        Gait::Walk => e.walking_bonus,
        Gait::Run => e.running_bonus,
        Gait::Idle | Gait::SlowWalk | Gait::Sneak | Gait::Slide => 0.0,
    };
    base + bonus
}

/// Угол между вводом и взглядом по горизонтали, градусы (0 — вперёд). Без ввода или без взгляда — 0.
fn wish_angle(wish: Vec3, facing: Vec3) -> f32 {
    let facing = Vec3::new(facing.x, 0.0, facing.z);
    match (wish.try_normalize(), facing.try_normalize()) {
        (Some(w), Some(f)) => w.dot(f).clamp(-1.0, 1.0).acos().to_degrees(),
        _ => 0.0,
    }
}

/// Трение Source: скорость теряет `max(|h|, stop_speed) · friction · dt`, но не меняет знак.
fn apply_friction(h: Vec3, stop_speed: f32, friction: f32, dt: f32) -> Vec3 {
    let speed = h.length();
    if speed <= f32::EPSILON {
        return Vec3::ZERO;
    }
    let drop = speed.max(stop_speed) * friction * dt;
    h * ((speed - drop).max(0.0) / speed)
}

/// Ускорение Source: прибавка вдоль `wish_dir` не больше `rate · wish_speed · dt` и не выше
/// целевой скорости по этому направлению.
fn accelerate(h: Vec3, wish_dir: Vec3, wish_speed: f32, rate: f32, dt: f32) -> Vec3 {
    let current = h.dot(wish_dir);
    let add = wish_speed - current;
    if add <= 0.0 {
        return h;
    }
    h + wish_dir * (rate * wish_speed * dt).min(add)
}

fn clamp_length(v: Vec3, max: f32) -> Vec3 {
    let len = v.length();
    if len > max { v * (max / len) } else { v }
}

fn move_toward(from: Vec3, to: Vec3, max_delta: f32) -> Vec3 {
    let delta = to - from;
    let len = delta.length();
    if len <= max_delta || len <= f32::EPSILON {
        to
    } else {
        from + delta / len * max_delta
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Что решает начало и конец подката на этом кадре.
#[derive(Debug, Clone, Copy)]
struct SlideTrigger {
    /// Присед зажат и действует (не «защёлкнут» прыжком из подката).
    wants_crouch: bool,
    /// Присед нажат на этом кадре.
    pressed: bool,
    landed: bool,
    on_floor: bool,
    /// Герой несёт тело: подкат не начинается.
    carrying: bool,
}

/// Подкат по полу за кадр: что есть и куда хочет игрок.
#[derive(Debug, Clone, Copy)]
struct SlideMotion {
    velocity: Vec3,
    wish_dir: Vec3,
    start_dir: Vec3,
    floor_normal: Vec3,
}

/// Подкат по полу: скорость гаснет равномерно, на склоне меняется на скатывающую составляющую
/// гравитации; направление доворачивается не быстрее `steer_rate_deg` и всего не дальше
/// `max_steer_deg` от начального.
fn slide_velocity(s: &SlideTuning, gravity: f32, m: SlideMotion, dt: f32) -> Vec3 {
    let speed = m.velocity.length();
    let dir = steer(
        m.velocity.normalize_or_zero(),
        m.wish_dir,
        s.steer_rate_deg.to_radians() * dt,
    );
    let dir = clamp_turn(m.start_dir, dir, s.max_steer_deg.to_radians());
    let accel = slope_acceleration(s, gravity, m.floor_normal, dir) - s.deceleration;
    let mut next = (speed + accel * dt).max(0.0);
    if accel > 0.0 {
        // Склон разгоняет подкат не быстрее входа.
        next = next.min(speed.max(s.max_entry_speed));
    }
    dir * next
}

/// Горизонтальное ускорение подката от склона по направлению `dir`: g·sinθ·cosθ вдоль ската, если
/// уклон θ в `slope_min_deg..=slope_max_deg`; вверх по склону — отрицательное.
fn slope_acceleration(s: &SlideTuning, gravity: f32, floor_normal: Vec3, dir: Vec3) -> f32 {
    let Some(normal) = floor_normal.try_normalize() else {
        return 0.0;
    };
    let slope = normal.y.clamp(-1.0, 1.0).acos();
    if !(s.slope_min_deg.to_radians()..=s.slope_max_deg.to_radians()).contains(&slope) {
        return 0.0;
    }
    let downhill = Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero();
    gravity * slope.sin() * slope.cos() * downhill.dot(dir)
}

/// Поворачивает горизонтальное направление `dir` к `wish` не больше чем на `max_angle` радиан.
fn steer(dir: Vec3, wish: Vec3, max_angle: f32) -> Vec3 {
    if dir == Vec3::ZERO || wish == Vec3::ZERO {
        return dir;
    }
    let angle = dir.angle_between(wish);
    if angle <= max_angle {
        return wish;
    }
    let sign = dir.cross(wish).y.signum();
    Quat::from_rotation_y(sign * max_angle) * dir
}

/// Ограничивает отклонение направления `dir` от `start` углом `max_angle` радиан.
fn clamp_turn(start: Vec3, dir: Vec3, max_angle: f32) -> Vec3 {
    if start == Vec3::ZERO || dir == Vec3::ZERO || start.angle_between(dir) <= max_angle {
        return dir;
    }
    let sign = start.cross(dir).y.signum();
    Quat::from_rotation_y(sign * max_angle) * start
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::tuning;

    const DT: f32 = 1.0 / 60.0;

    fn grounded(velocity: Vec3) -> BodyContext {
        BodyContext::grounded(velocity)
    }

    fn airborne(velocity: Vec3) -> BodyContext {
        BodyContext {
            on_floor: false,
            ..grounded(velocity)
        }
    }

    /// Вперёд (−Z), взгляд тоже вперёд.
    fn forward(run: bool, crouch: bool) -> LocomotionInput {
        LocomotionInput {
            wish_dir: Vec3::NEG_Z,
            facing: Vec3::NEG_Z,
            run,
            crouch,
            ..LocomotionInput::default()
        }
    }

    /// Ввод в направлении `wish`, взгляд вперёд (−Z).
    fn heading(wish: Vec3, run: bool, slow: bool, crouch: bool) -> LocomotionInput {
        LocomotionInput {
            wish_dir: wish,
            facing: Vec3::NEG_Z,
            run,
            slow,
            crouch,
            jump: false,
            load: Load::Free,
        }
    }

    /// Установившаяся горизонтальная скорость после `seconds` секунд ввода.
    fn steady_speed(input: LocomotionInput, seconds: f32) -> f32 {
        let (v, _) = simulate(&mut LocomotionModel::new(), input, seconds);
        Vec3::new(v.x, 0.0, v.z).length()
    }

    /// Полёт с ровного пола: тело движется по скорости модели, пока не вернётся на высоту 0.
    /// Возвращает (вершина, время полёта, последний шаг — кадр приземления).
    fn fly_from(
        m: &mut LocomotionModel,
        start_height: f32,
        first: LocomotionInput,
        start_velocity: Vec3,
    ) -> (f32, f32, LocomotionStep) {
        let t = tuning();
        let mut body = BodyContext {
            feet_height: start_height,
            on_floor: start_height <= 0.0,
            ..grounded(start_velocity)
        };
        let mut input = first;
        let mut apex = start_height;
        let mut time = 0.0;
        for _ in 0..(20.0 / DT) as usize {
            let s = m.step(&t.player, &t.noise, input, body, DT);
            input = LocomotionInput::default();
            if body.on_floor && time > 0.0 {
                return (apex, time, s);
            }
            // «Движок»: двигает тело по скорости, пол — на высоте 0.
            let next = body.feet_height + s.velocity.y * DT;
            let landed = next <= 0.0;
            body = BodyContext {
                velocity: if landed {
                    Vec3::new(s.velocity.x, 0.0, s.velocity.z)
                } else {
                    s.velocity
                },
                feet_height: next.max(0.0),
                on_floor: landed,
                ..body
            };
            apex = apex.max(body.feet_height);
            time += DT;
        }
        panic!("не приземлился за 20 с");
    }

    fn jump() -> LocomotionInput {
        LocomotionInput {
            jump: true,
            ..LocomotionInput::default()
        }
    }

    /// Прогоняет модель `seconds` секунд по ровному полу и возвращает число шагов с шумом.
    fn simulate(
        model: &mut LocomotionModel,
        input: LocomotionInput,
        seconds: f32,
    ) -> (Vec3, usize) {
        let t = tuning();
        let mut velocity = Vec3::ZERO;
        let mut noisy_steps = 0;
        for _ in 0..(seconds / DT) as usize {
            let step = model.step(&t.player, &t.noise, input, grounded(velocity), DT);
            velocity = step.velocity;
            noisy_steps += usize::from(step.footstep_radius.is_some());
        }
        (velocity, noisy_steps)
    }

    /// Время (с), за которое скорость с места достигает доли `fraction` от `target`.
    fn time_to_fraction(input: LocomotionInput, target: f32, fraction: f32) -> f32 {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let mut velocity = Vec3::ZERO;
        for frame in 1..=120 {
            velocity = m
                .step(&t.player, &t.noise, input, grounded(velocity), DT)
                .velocity;
            if velocity.length() >= fraction * target {
                return frame as f32 * DT;
            }
        }
        panic!("скорость {target} не набрана за 2 с");
    }

    /// Время остановки с установившейся скорости; проверяет монотонность торможения.
    fn time_to_stop(run: bool) -> f32 {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let (mut velocity, _) = simulate(&mut m, forward(run, false), 2.0);
        let mut previous = velocity.length();
        for frame in 1..=120 {
            velocity = m
                .step(
                    &t.player,
                    &t.noise,
                    LocomotionInput::default(),
                    grounded(velocity),
                    DT,
                )
                .velocity;
            let speed = velocity.length();
            assert!(speed <= previous + 1e-6, "торможение не монотонно");
            previous = speed;
            if speed < 0.01 {
                return frame as f32 * DT;
            }
        }
        panic!("не остановился за 2 с");
    }

    #[test]
    fn walking_reaches_walk_speed() {
        let t = tuning();
        let (v, _) = simulate(&mut LocomotionModel::new(), forward(false, false), 1.0);
        assert!((v.length() - t.player.locomotion.walk_speed).abs() < 1e-3);
    }

    #[test]
    fn running_reaches_run_speed() {
        let t = tuning();
        let (v, _) = simulate(&mut LocomotionModel::new(), forward(true, false), 1.0);
        assert!((v.length() - t.player.locomotion.run_speed).abs() < 1e-3);
    }

    /// разгон с места до скорости режима ≈ 0,2 с (в среднем 5 × целевая скорость в секунду).
    #[test]
    fn acceleration_reaches_mode_speed_in_about_a_fifth_of_a_second() {
        let t = tuning();
        let l = &t.player.locomotion;
        for (input, target) in [
            (heading(Vec3::NEG_Z, false, true, false), l.slow_walk_speed),
            (forward(false, false), l.walk_speed),
            (forward(true, false), l.run_speed),
        ] {
            let time = time_to_fraction(input, target, 0.98);
            assert!((0.16..=0.25).contains(&time), "98 % от {target}: {time} с");
            let half = time_to_fraction(input, target, 0.5);
            assert!(
                half >= 2.0 * DT,
                "не мгновенно: половина {target} за {half} с"
            );
        }
    }

    /// три режима стоя и присед.
    #[test]
    fn speed_modes_reach_their_speeds() {
        let t = tuning();
        let l = &t.player.locomotion;
        for (input, expected) in [
            (heading(Vec3::NEG_Z, false, true, false), l.slow_walk_speed),
            (forward(false, false), l.walk_speed),
            (forward(true, false), l.run_speed),
            (forward(false, true), l.crouch_speed),
            // Медленный шаг важнее рывка: случайно зажатый Shift не выдаёт осторожного игрока.
            (heading(Vec3::NEG_Z, true, true, false), l.slow_walk_speed),
        ] {
            let speed = steady_speed(input, 1.5);
            assert!(
                (speed - expected).abs() < 1e-3,
                "{input:?}: {speed} вместо {expected}"
            );
        }
        assert!((l.slow_walk_speed, l.walk_speed, l.run_speed) == (2.0, 4.0, 6.6));
    }

    /// конец рывка гасит скорость экспонентой `speed_limit_blend_rate`, а не обрывом.
    #[test]
    fn leaving_sprint_lowers_speed_smoothly() {
        let t = tuning();
        let l = &t.player.locomotion;
        let mut m = LocomotionModel::new();
        let (mut velocity, _) = simulate(&mut m, forward(true, false), 1.5);
        let mut previous = velocity.length();
        for frame in 1..=60 {
            velocity = step_on_floor(&mut m, forward(false, false), velocity).velocity;
            let speed = velocity.length();
            let elapsed = frame as f32 * DT;
            let expected = l.walk_speed
                + (l.run_speed - l.walk_speed) * (-l.speed_limit_blend_rate * elapsed).exp();
            assert!(
                (speed - expected).abs() < 0.05,
                "через {elapsed} с: {speed} вместо {expected}"
            );
            assert!(
                previous - speed < 0.4,
                "скачок скорости за кадр: {previous} → {speed}"
            );
            previous = speed;
        }
    }

    /// вбок ×0,7 и назад ×0,8 на ходу, свои множители в рывке и в приседе; наискось вперёд —
    /// без штрафа.
    #[test]
    fn direction_penalty_slows_sideways_and_backwards() {
        let t = tuning();
        let (l, d) = (&t.player.locomotion, &t.player.direction);
        let diagonal = Vec3::new(1.0, 0.0, -1.0).normalize();
        for (wish, run, crouch, expected) in [
            (Vec3::X, false, false, l.walk_speed * d.walk_side),
            (Vec3::Z, false, false, l.walk_speed * d.walk_back),
            (Vec3::X, true, false, l.run_speed * d.run_side),
            (Vec3::Z, true, false, l.run_speed * d.run_back),
            (Vec3::X, false, true, l.crouch_speed * d.crouch_side),
            (Vec3::Z, false, true, l.crouch_speed * d.crouch_back),
            (diagonal, false, false, l.walk_speed),
            (diagonal, true, false, l.run_speed),
        ] {
            let speed = steady_speed(heading(wish, run, false, crouch), 1.5);
            assert!(
                (speed - expected).abs() < 1e-3,
                "{wish} рывок={run} присед={crouch}: {speed} вместо {expected}"
            );
        }
        assert_eq!(
            (d.walk_side, d.walk_back, d.run_side, d.run_back),
            (0.7, 0.8, 0.6, 0.55)
        );
    }

    #[test]
    fn direction_factor_is_continuous_by_angle() {
        let t = tuning();
        let d = &t.player.direction;
        for mode in [
            SpeedMode::SlowWalk,
            SpeedMode::Walk,
            SpeedMode::Run,
            SpeedMode::Crouch,
        ] {
            let (side, back) = mode.penalties(d);
            assert_eq!(direction_factor(d, mode, 0.0), 1.0);
            assert_eq!(
                direction_factor(d, mode, 45.0),
                1.0,
                "наискось вперёд без штрафа"
            );
            assert!((direction_factor(d, mode, 90.0) - side).abs() < 1e-6);
            assert!((direction_factor(d, mode, 180.0) - back).abs() < 1e-6);
            let max_slope = (1.0 - side.min(back)).max((side - back).abs()) / d.blend_deg;
            let mut previous = direction_factor(d, mode, 0.0);
            for i in 1..=360 {
                let factor = direction_factor(d, mode, i as f32 * 0.5);
                assert!(
                    (factor - previous).abs() <= max_slope * 0.5 + 1e-5,
                    "{mode:?}: скачок у {}°",
                    i as f32 * 0.5
                );
                previous = factor;
            }
        }
    }

    /// На полу вертикаль не меняется, в воздухе тянет своя гравитация игрока, но не быстрее
    /// `max_fall_speed`.
    #[test]
    fn fall_velocity_applies_player_gravity_only_in_the_air() {
        let t = tuning();
        let l = &t.player.locomotion;
        assert_eq!(fall_velocity(l, -3.0, true, DT), -3.0);
        assert_eq!(fall_velocity(l, 2.0, false, DT), 2.0 - l.gravity * DT);
        assert_eq!(
            fall_velocity(l, -l.max_fall_speed, false, DT),
            -l.max_fall_speed
        );
    }

    /// Без управления (блокировка) горизонталь гаснет сразу, вертикаль падает как в шаге модели.
    #[test]
    fn uncontrolled_velocity_drops_horizontal_and_falls_like_a_step() {
        let t = tuning();
        let l = &t.player.locomotion;
        let v = uncontrolled_velocity(l, Vec3::new(4.0, -1.0, 2.0), false, DT);
        assert_eq!(v, Vec3::new(0.0, fall_velocity(l, -1.0, false, DT), 0.0));
        let step = LocomotionModel::new().step(
            &t.player,
            &t.noise,
            LocomotionInput::default(),
            airborne(Vec3::new(0.0, -1.0, 0.0)),
            DT,
        );
        assert_eq!(v.y, step.velocity.y, "та же гравитация, что в шаге модели");
    }

    /// прыжок ≈ 2 м при гравитации игрока 15 м/с², полёт ≈ 1 с.
    #[test]
    fn jump_apex_is_about_two_meters_with_player_gravity() {
        let t = tuning();
        let l = &t.player.locomotion;
        assert_eq!(l.gravity, 15.0);
        let (apex, time, _) = fly_from(&mut LocomotionModel::new(), 0.0, jump(), Vec3::ZERO);
        assert!((1.9..=2.05).contains(&apex), "вершина {apex} м");
        assert!((0.95..=1.1).contains(&time), "полёт {time} с");
        assert!((l.jump_apex() - apex).abs() < 0.1);
    }

    /// Обычный прыжок на тот же уровень бесшумен и не тормозит, спрыгивание с крыши — шумит.
    #[test]
    fn ordinary_jump_lands_silently_but_roof_drop_is_heard() {
        let (_, _, landing) = fly_from(&mut LocomotionModel::new(), 0.0, jump(), Vec3::ZERO);
        assert!(landing.fall_height.is_some(), "кадр приземления");
        assert_eq!(
            landing.landing_radius, None,
            "обычный прыжок бесшумен: {landing:?}"
        );
        assert_eq!(landing.fall_damage, None);

        let carried = Vec3::new(4.0, 0.0, 0.0);
        let (_, _, sprint_jump) = fly_from(&mut LocomotionModel::new(), 0.0, jump(), carried);
        assert_eq!(sprint_jump.landing_radius, None);
        assert!(
            sprint_jump.fall_height.unwrap() < tuning().player.locomotion.landing_brake_min_height,
            "обычный прыжок не тормозит при приземлении"
        );

        for roof in [3.0_f32, 4.5, 6.0] {
            let (_, _, landing) = fly_from(
                &mut LocomotionModel::new(),
                roof,
                LocomotionInput::default(),
                Vec3::ZERO,
            );
            assert!(
                landing.landing_radius.is_some(),
                "спрыгнул с {roof} м — слышно: {landing:?}"
            );
        }
    }

    /// урон с 8 м, смерть с 17 м; высота — от вершины полёта.
    #[test]
    fn fall_damage_thresholds() {
        let t = tuning();
        let f = &t.player.fall_damage;
        assert_eq!((f.min_height, f.lethal_height), (8.0, 17.0));
        assert_eq!(fall_damage(f, 7.9, false), None);
        let Some(FallDamage::Hurt { severity: low }) = fall_damage(f, 8.0, false) else {
            panic!("с 8 м — ранен");
        };
        let Some(FallDamage::Hurt { severity: high }) = fall_damage(f, 16.9, false) else {
            panic!("с 16,9 м — ранен");
        };
        assert!(low.abs() < 1e-6 && high > low && high < 1.0);
        assert_eq!(fall_damage(f, 17.0, false), Some(FallDamage::Lethal));
        assert_eq!(fall_damage(f, 100.0, false), Some(FallDamage::Lethal));
        assert_eq!(FallDamage::Lethal.code(), FallDamage::LETHAL_CODE);
        // Удар сверху: приземление на жертву гасит урон, но не смерть.
        assert_eq!(fall_damage(f, 12.0, true), None);
        assert_eq!(fall_damage(f, 17.0, true), Some(FallDamage::Lethal));
    }

    #[test]
    fn landing_reports_fall_damage_by_height() {
        for (height, expected) in [
            (5.0_f32, FallDamage::NONE_CODE),
            (10.0, FallDamage::HURT_CODE),
            (20.0, FallDamage::LETHAL_CODE),
        ] {
            let (_, _, landing) = fly_from(
                &mut LocomotionModel::new(),
                height,
                LocomotionInput::default(),
                Vec3::ZERO,
            );
            let code = landing
                .fall_damage
                .map_or(FallDamage::NONE_CODE, FallDamage::code);
            assert_eq!(code, expected, "падение с {height} м: {landing:?}");
            assert!((landing.fall_height.unwrap() - height).abs() < 0.01);
        }
    }

    /// Падение с 30 м прервано висом или подъёмом на уступ (оба зовут `reset_motion`): высота
    /// падения считается заново от места, где тело отпустило уступ.
    #[test]
    fn fall_from_height_resets_on_mantle_or_hang() {
        let t = tuning();
        // Контроль: без внешнего перемещения высота падения — от самой верхней точки (30 м).
        let mut control = LocomotionModel::new();
        let (_, _, uninterrupted) =
            fly_from(&mut control, 30.0, LocomotionInput::default(), Vec3::ZERO);
        assert!((uninterrupted.fall_height.unwrap() - 30.0).abs() < 0.01);
        assert_eq!(uninterrupted.fall_damage, Some(FallDamage::Lethal));

        let mut m = LocomotionModel::new();
        let high = BodyContext {
            feet_height: 30.0,
            on_floor: false,
            ..grounded(Vec3::NEG_Y * 5.0)
        };
        m.step(&t.player, &t.noise, LocomotionInput::default(), high, DT);
        m.reset_motion(false);
        let (_, _, landing) = fly_from(&mut m, 2.0, LocomotionInput::default(), Vec3::ZERO);
        assert!(
            (landing.fall_height.unwrap() - 2.0).abs() < 0.01,
            "{landing:?}"
        );
        assert_eq!(landing.fall_damage, None);
    }

    /// Рывок вниз с крыши — не падение: после прибытия (`reset_motion`) тело стоит на земле, урона
    /// и шума приземления нет, сколько бы метров ни было до крыши.
    #[test]
    fn blink_down_from_roof_no_fall_damage() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let on_roof = BodyContext {
            feet_height: 25.0,
            ..grounded(Vec3::ZERO)
        };
        m.step(&t.player, &t.noise, LocomotionInput::default(), on_roof, DT);
        // Рывок: тело перенесено на землю, игрок «приземляется» в первом кадре после рывка.
        m.reset_motion(false);
        let s = m.step(
            &t.player,
            &t.noise,
            LocomotionInput::default(),
            grounded(Vec3::ZERO),
            DT,
        );
        assert_eq!(s.fall_damage, None, "{s:?}");
        assert_eq!(s.landing_radius, None);
        assert_eq!(s.fall_height, Some(0.0));
    }

    #[test]
    fn slow_walk_is_quieter_and_less_visible_than_walk() {
        let t = tuning();
        let (n, p) = (&t.noise.footsteps, &t.player);
        assert!(n.slow_walk_radius < n.walk_radius && n.walk_radius < n.run_radius);
        assert!(
            exposure(p, false, Gait::SlowWalk) < exposure(p, false, Gait::Walk)
                && exposure(p, false, Gait::Walk) < exposure(p, false, Gait::Run)
        );
        let mut m = LocomotionModel::new();
        let mut velocity = Vec3::ZERO;
        let mut radii = Vec::new();
        for _ in 0..(3.0 / DT) as usize {
            let s = step_on_floor(&mut m, heading(Vec3::NEG_Z, false, true, false), velocity);
            velocity = s.velocity;
            assert!(matches!(s.gait, Gait::SlowWalk | Gait::Idle));
            radii.extend(s.footstep_radius);
        }
        assert!(!radii.is_empty() && radii.iter().all(|r| *r == n.slow_walk_radius));
    }

    #[test]
    fn entering_crouch_from_outside_holds_until_there_is_room() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        m.enter_crouch();
        let low = BodyContext {
            can_stand: false,
            ..grounded(Vec3::ZERO)
        };
        let s = m.step(&t.player, &t.noise, forward(false, false), low, DT);
        assert!(s.crouching, "в низком проёме остаётся в приседе");
        let s = step_on_floor(&mut m, forward(false, false), s.velocity);
        assert!(!s.crouching, "есть место — встал");
    }

    #[test]
    fn stopping_has_a_short_tail() {
        let walk = time_to_stop(false);
        let run = time_to_stop(true);
        assert!(
            (0.18..=0.28).contains(&walk),
            "остановка с ходьбы: {walk} с"
        );
        assert!((0.24..=0.36).contains(&run), "остановка с бега: {run} с");
    }

    #[test]
    fn running_is_faster_and_louder_than_walking() {
        let (walk_v, walk_steps) =
            simulate(&mut LocomotionModel::new(), forward(false, false), 3.0);
        let (run_v, run_steps) = simulate(&mut LocomotionModel::new(), forward(true, false), 3.0);
        assert!(run_v.length() > walk_v.length());
        assert!(run_steps > 0 && walk_steps > 0);
    }

    #[test]
    fn sneaking_is_silent_with_shipped_tuning() {
        let (_, steps) = simulate(&mut LocomotionModel::new(), forward(false, true), 3.0);
        assert_eq!(steps, 0, "в поставляемых настройках присед бесшумный");
    }

    #[test]
    fn crouch_cannot_run() {
        let t = tuning();
        let (v, _) = simulate(&mut LocomotionModel::new(), forward(true, true), 1.0);
        assert!((v.length() - t.player.locomotion.crouch_speed).abs() < 1e-3);
    }

    #[test]
    fn stays_crouched_under_low_ceiling() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        m.step(
            &t.player,
            &t.noise,
            forward(false, true),
            grounded(Vec3::ZERO),
            DT,
        );
        let low = BodyContext {
            can_stand: false,
            ..grounded(Vec3::ZERO)
        };
        let step = m.step(&t.player, &t.noise, forward(false, false), low, DT);
        assert!(step.crouching);
    }

    #[test]
    fn jump_only_from_floor() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let s = m.step(&t.player, &t.noise, jump(), grounded(Vec3::ZERO), DT);
        assert!(s.jumped && s.velocity.y > 0.0);
        let s2 = m.step(&t.player, &t.noise, jump(), airborne(s.velocity), DT);
        assert!(!s2.jumped && s2.velocity.y < s.velocity.y);
    }

    /// Сходит с края на первом кадре, ждёт `delay` секунд в воздухе и нажимает прыжок.
    fn jump_after_leaving_edge(delay: f32) -> (LocomotionModel, bool) {
        let t = tuning();
        let mut m = LocomotionModel::new();
        m.step(
            &t.player,
            &t.noise,
            forward(false, false),
            grounded(Vec3::ZERO),
            DT,
        );
        let mut velocity = Vec3::ZERO;
        let frames = (delay / DT).round() as usize;
        for _ in 0..frames {
            velocity = m
                .step(
                    &t.player,
                    &t.noise,
                    LocomotionInput::default(),
                    airborne(velocity),
                    DT,
                )
                .velocity;
        }
        let jumped = m
            .step(&t.player, &t.noise, jump(), airborne(velocity), DT)
            .jumped;
        (m, jumped)
    }

    #[test]
    fn coyote_time_forgives_late_jump() {
        assert!(
            jump_after_leaving_edge(0.10).1,
            "прыжок через 0,10 с после края"
        );
        assert!(!jump_after_leaving_edge(0.20).1, "через 0,20 с — уже нет");
    }

    #[test]
    fn coyote_jump_cannot_repeat_in_the_air() {
        let t = tuning();
        let (mut m, jumped) = jump_after_leaving_edge(0.05);
        assert!(jumped);
        let again = m.step(&t.player, &t.noise, jump(), airborne(Vec3::Y), DT);
        assert!(!again.jumped, "второй прыжок в воздухе");
    }

    /// Нажимает прыжок в воздухе за `lead` секунд до касания земли.
    fn jump_pressed_before_landing(lead: f32) -> bool {
        let t = tuning();
        let mut m = LocomotionModel::new();
        m.reset_motion(false);
        let falling = airborne(Vec3::new(0.0, -3.0, 0.0));
        m.step(&t.player, &t.noise, jump(), falling, DT);
        for _ in 1..(lead / DT).round() as usize {
            m.step(&t.player, &t.noise, LocomotionInput::default(), falling, DT);
        }
        m.step(
            &t.player,
            &t.noise,
            LocomotionInput::default(),
            grounded(Vec3::ZERO),
            DT,
        )
        .jumped
    }

    #[test]
    fn jump_buffer_fires_on_landing() {
        assert!(jump_pressed_before_landing(0.10), "нажатие за 0,10 с");
        assert!(!jump_pressed_before_landing(0.25), "нажатие за 0,25 с");
    }

    #[test]
    fn hard_landing_makes_noise() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let falling = BodyContext {
            feet_height: 6.0,
            ..airborne(Vec3::new(0.0, -12.0, 0.0))
        };
        m.step(&t.player, &t.noise, LocomotionInput::default(), falling, DT);
        let s = m.step(
            &t.player,
            &t.noise,
            LocomotionInput::default(),
            grounded(Vec3::ZERO),
            DT,
        );
        assert!(s.landing_radius.is_some());
        assert!((s.landing_impact.unwrap() - 12.0).abs() < 1e-4);
        assert!((s.fall_height.unwrap() - 6.0).abs() < 1e-4);
    }

    #[test]
    fn hard_landing_brakes_horizontal_speed() {
        let t = tuning();
        let l = &t.player.locomotion;
        let mut m = LocomotionModel::new();
        let carried = Vec3::new(4.0, 0.0, 0.0);
        m.step(
            &t.player,
            &t.noise,
            LocomotionInput::default(),
            BodyContext {
                feet_height: l.landing_brake_min_height + 1.0,
                ..airborne(carried - Vec3::Y * 8.0)
            },
            DT,
        );
        let s = m.step(
            &t.player,
            &t.noise,
            LocomotionInput::default(),
            grounded(carried),
            DT,
        );
        let expected = carried.length() * (1.0 - l.landing_brake);
        assert!((s.velocity.length() - expected).abs() < 1e-3, "{s:?}");
    }

    #[test]
    fn soft_landing_keeps_speed() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let carried = Vec3::new(4.0, 0.0, 0.0);
        m.step(
            &t.player,
            &t.noise,
            LocomotionInput::default(),
            airborne(carried - Vec3::Y),
            DT,
        );
        let s = m.step(
            &t.player,
            &t.noise,
            LocomotionInput::default(),
            grounded(carried),
            DT,
        );
        assert!((s.velocity.length() - carried.length()).abs() < 1e-3);
    }

    #[test]
    fn footstep_happens_exactly_when_stride_phase_wraps() {
        let t = tuning();
        for input in [
            forward(false, false),
            forward(true, false),
            forward(false, true),
        ] {
            let mut m = LocomotionModel::new();
            let mut velocity = Vec3::ZERO;
            let mut phase = 0.0;
            let mut steps = 0;
            for _ in 0..(10.0 / DT) as usize {
                let s = m.step(&t.player, &t.noise, input, grounded(velocity), DT);
                velocity = s.velocity;
                let wrapped = s.stride_phase < phase;
                assert_eq!(s.stepped, wrapped, "шаг ⇔ переход фазы через 1: {input:?}");
                if s.footstep_radius.is_some() {
                    assert!(s.stepped);
                }
                steps += usize::from(s.stepped);
                phase = s.stride_phase;
            }
            assert!(steps > 10, "{input:?}: {steps} шагов за 10 с");
        }
    }

    #[test]
    fn stride_phase_survives_gait_change_and_stops() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let (velocity, _) = simulate(&mut m, forward(false, false), 0.7);
        let before = m.stride_phase();
        let s = m.step(
            &t.player,
            &t.noise,
            forward(true, false),
            grounded(velocity),
            DT,
        );
        assert!((s.stride_phase - before).abs() < 0.05, "смена походки");
        let s = m.step(
            &t.player,
            &t.noise,
            LocomotionInput::default(),
            grounded(Vec3::ZERO),
            DT,
        );
        assert_eq!(s.gait, Gait::Idle);
        assert!((s.stride_phase - m.stride_phase()).abs() < 1e-6);
    }

    #[test]
    fn crouching_lowers_exposure() {
        let t = tuning();
        assert!(exposure(&t.player, true, Gait::Sneak) < exposure(&t.player, false, Gait::Walk));
        assert!(exposure(&t.player, false, Gait::Run) > exposure(&t.player, false, Gait::Walk));
    }

    // --- Ноша  --------------------------------------------------------------

    fn carrying(input: LocomotionInput) -> LocomotionInput {
        LocomotionInput {
            load: Load::Body,
            ..input
        }
    }

    /// Радиусы всех слышимых шагов за `seconds` секунд ввода по ровному полу.
    fn step_radii(input: LocomotionInput, seconds: f32) -> Vec<f32> {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let mut velocity = Vec3::ZERO;
        let mut radii = Vec::new();
        for _ in 0..(seconds / DT) as usize {
            let step = m.step(&t.player, &t.noise, input, grounded(velocity), DT);
            velocity = step.velocity;
            radii.extend(step.footstep_radius);
        }
        radii
    }

    /// п. 5: одна доля 0,875 ко всем походкам — ход 3,5, присед ≈ 2,54, медленный шаг 1,75.
    #[test]
    fn carry_slows_all_gaits() {
        let t = tuning();
        let (l, k) = (&t.player.locomotion, t.player.carry.speed_factor);
        let walk = forward(false, false);
        let slow = heading(Vec3::NEG_Z, false, true, false);
        let crouch = forward(false, true);
        for (input, free) in [
            (walk, l.walk_speed),
            (slow, l.slow_walk_speed),
            (crouch, l.crouch_speed),
        ] {
            let expected = free * k;
            let speed = steady_speed(carrying(input), 2.0);
            assert!(
                (speed - expected).abs() < 1e-3,
                "{input:?}: {speed} м/с, ждали {expected}"
            );
        }
    }

    /// с телом рывка нет — зажатый рывок даёт ход с ношей; подкат с рывка не начинается.
    #[test]
    fn carry_forbids_run_and_slide() {
        let t = tuning();
        let walk = t.player.locomotion.walk_speed * t.player.carry.speed_factor;
        let speed = steady_speed(carrying(forward(true, false)), 2.0);
        assert!((speed - walk).abs() < 1e-3, "рывок с телом — ход: {speed}");
        let mut m = LocomotionModel::new();
        let (v, _) = simulate(&mut m, carrying(forward(true, false)), 1.0);
        let s = step_on_floor(&mut m, carrying(forward(true, false)), v);
        assert_eq!(s.gait, Gait::Walk, "походка с телом — ход");

        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, carrying(run_crouch()), v);
        assert!(!s.sliding, "подкат с телом не начинается");
        assert_ne!(s.gait, Gait::Slide);
    }

    /// с телом радиус шага любой походки ×1,3 — ход 3,5 → 4,55, медленный 1,0 → 1,3.
    #[test]
    fn carry_steps_are_louder() {
        let t = tuning();
        let f = &t.noise.footsteps;
        for (input, free) in [
            (forward(false, false), f.walk_radius),
            (heading(Vec3::NEG_Z, false, true, false), f.slow_walk_radius),
        ] {
            let radii = step_radii(carrying(input), 3.0);
            assert!(!radii.is_empty(), "{input:?}: шаги есть");
            for r in radii {
                assert!(
                    (r - free * f.carry_radius_factor).abs() < 1e-5,
                    "{input:?}: {r}"
                );
            }
        }
    }

    /// присед с телом разрешён, но не бесшумен — шаг 1,5 м.
    #[test]
    fn crouch_carry_is_not_silent() {
        assert!(
            step_radii(forward(false, true), 3.0).is_empty(),
            "без ноши присед бесшумен"
        );
        let crouch_carry = tuning().noise.footsteps.carry_crouch_radius;
        assert!(crouch_carry > 0.0, "в данных присед с телом слышен");
        let radii = step_radii(carrying(forward(false, true)), 3.0);
        assert!(!radii.is_empty());
        assert!(
            radii.iter().all(|&r| (r - crouch_carry).abs() < 1e-6),
            "{radii:?}"
        );
    }

    /// прыжок с телом обычный.
    #[test]
    fn carry_jump_is_normal() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let s = m.step(
            &t.player,
            &t.noise,
            carrying(jump()),
            grounded(Vec3::ZERO),
            DT,
        );
        assert!(s.jumped);
        assert_eq!(s.velocity.y, t.player.locomotion.jump_velocity);
    }

    // --- Подкат ----------------------------------------------------------------------------------

    fn run_crouch() -> LocomotionInput {
        forward(true, true)
    }

    fn horizontal(v: Vec3) -> f32 {
        Vec3::new(v.x, 0.0, v.z).length()
    }

    /// Разгоняет модель бегом до установившейся скорости; возвращает скорость.
    fn run_up(m: &mut LocomotionModel) -> Vec3 {
        simulate(m, forward(true, false), 1.0).0
    }

    /// Шаг по ровному полу.
    fn step_on_floor(
        m: &mut LocomotionModel,
        input: LocomotionInput,
        velocity: Vec3,
    ) -> LocomotionStep {
        let t = tuning();
        m.step(&t.player, &t.noise, input, grounded(velocity), DT)
    }

    /// Ведёт подкат по ровному полу, пока он не кончится (или `max_frames`). Возвращает кадры.
    fn slide_until_end(
        m: &mut LocomotionModel,
        mut velocity: Vec3,
        max_frames: usize,
    ) -> Vec<LocomotionStep> {
        let mut frames = Vec::new();
        for _ in 0..max_frames {
            let s = step_on_floor(m, run_crouch(), velocity);
            velocity = s.velocity;
            frames.push(s);
            if !s.sliding {
                break;
            }
        }
        frames
    }

    #[test]
    fn slide_starts_when_crouch_pressed_at_run_speed() {
        let t = tuning();
        let sl = &t.player.slide;
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        assert!(s.sliding && m.sliding(), "присед на бегу — подкат");
        assert_eq!(s.gait, Gait::Slide);
        assert!(s.crouching, "в подкате тело в приседе");
        let expected = (t.player.locomotion.run_speed + sl.boost).min(sl.max_entry_speed);
        assert!(
            (horizontal(s.velocity) - expected).abs() < 1e-3,
            "скорость в начале подката {} вместо {expected}",
            horizontal(s.velocity)
        );
    }

    #[test]
    fn slide_needs_run_speed() {
        let mut m = LocomotionModel::new();
        let (v, _) = simulate(&mut m, forward(false, false), 1.0);
        let s = step_on_floor(&mut m, forward(false, true), v);
        assert!(!s.sliding, "присед на ходьбе — обычный присед");
        assert_eq!(s.gait, Gait::Sneak);
    }

    #[test]
    fn slide_needs_a_fresh_crouch_press() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        // Присед зажат заранее: игрок крадётся, а скорость бега ему сообщили извне (рывок и т. п.).
        step_on_floor(&mut m, forward(false, true), Vec3::ZERO);
        let fast = Vec3::NEG_Z * t.player.locomotion.run_speed;
        let s = step_on_floor(&mut m, run_crouch(), fast);
        assert!(!s.sliding, "удержание приседа не начинает подкат");
    }

    #[test]
    fn slide_cannot_start_in_the_air() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = m.step(&t.player, &t.noise, run_crouch(), airborne(v), DT);
        assert!(!s.sliding, "в воздухе подкат не начинается");
    }

    #[test]
    fn landing_with_crouch_held_slides_without_boost() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let carried = Vec3::NEG_Z * 7.0;
        m.reset_motion(false);
        // Присед зажат в воздухе, мягкое приземление на скорости выше порога.
        m.step(
            &t.player,
            &t.noise,
            run_crouch(),
            airborne(carried - Vec3::Y),
            DT,
        );
        let s = m.step(&t.player, &t.noise, run_crouch(), grounded(carried), DT);
        assert!(
            s.sliding,
            "приземление с зажатым приседом на скорости — подкат"
        );
        assert!(
            (horizontal(s.velocity) - 7.0).abs() < 1e-3,
            "без прибавки: {}",
            horizontal(s.velocity)
        );
    }

    #[test]
    fn slide_decays_evenly_and_ends_at_exit_speed() {
        let t = tuning();
        let sl = &t.player.slide;
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let frames = slide_until_end(&mut m, v, 200);
        let last = *frames.last().unwrap();
        assert!(!last.sliding, "подкат кончился");
        let sliding: Vec<f32> = frames
            .iter()
            .filter(|s| s.sliding)
            .map(|s| horizontal(s.velocity))
            .collect();
        for w in sliding.windows(2) {
            let drop = w[0] - w[1];
            assert!(
                (drop - sl.deceleration * DT).abs() < 1e-3,
                "торможение за кадр {drop}"
            );
        }
        assert!(*sliding.last().unwrap() >= sl.exit_speed - sl.deceleration * DT);
        let duration = sliding.len() as f32 * DT;
        // Кадр начала — без торможения.
        let expected = (sliding[0] - sl.exit_speed) / sl.deceleration + DT;
        assert!(
            (duration - expected).abs() <= 2.0 * DT,
            "подкат {duration} с, ожидалось {expected} с"
        );
        assert!(
            last.crouching && last.gait == Gait::Sneak,
            "с зажатым приседом после подката — присед"
        );
    }

    #[test]
    fn slide_covers_more_ground_than_sneaking() {
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let frames = slide_until_end(&mut m, v, 200);
        let slide_distance: f32 = frames.iter().map(|s| horizontal(s.velocity) * DT).sum();
        let mut sneak = LocomotionModel::new();
        let mut velocity = Vec3::ZERO;
        let mut sneak_distance = 0.0;
        for _ in 0..frames.len() {
            velocity = step_on_floor(&mut sneak, forward(false, true), velocity).velocity;
            sneak_distance += horizontal(velocity) * DT;
        }
        assert!(
            slide_distance > 1.5 * sneak_distance,
            "подкат {slide_distance} м против приседа {sneak_distance} м"
        );
    }

    #[test]
    fn slide_is_capped_by_max_duration() {
        let t = tuning();
        let sl = &t.player.slide;
        let mut m = LocomotionModel::new();
        run_up(&mut m);
        // Скорость не падает (например, по склону): подкат всё равно кончается по времени.
        let fast = Vec3::NEG_Z * sl.max_entry_speed;
        let mut frames = 0;
        while step_on_floor(&mut m, run_crouch(), fast).sliding {
            frames += 1;
            assert!(frames < 600, "подкат не кончается");
        }
        let duration = frames as f32 * DT;
        assert!(
            (duration - sl.max_duration).abs() <= 2.0 * DT,
            "подкат {duration} с"
        );
    }

    #[test]
    fn releasing_crouch_ends_slide_and_stands_up() {
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        assert!(s.sliding);
        let s = step_on_floor(&mut m, forward(true, false), s.velocity);
        assert!(!s.sliding && !s.crouching, "отпустил присед — встал");
    }

    #[test]
    fn slide_under_low_ceiling_stays_crouched() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        assert!(s.sliding);
        let low = |velocity| BodyContext {
            can_stand: false,
            ..grounded(velocity)
        };
        // Отпустил присед под низким потолком: подкат кончается, а тело остаётся в приседе.
        let s = m.step(
            &t.player,
            &t.noise,
            forward(true, false),
            low(s.velocity),
            DT,
        );
        assert!(!s.sliding && s.crouching, "под потолком не встаёт");
        // И после естественного конца подката под потолком — тоже присед.
        let mut m = LocomotionModel::new();
        let mut velocity = run_up(&mut m);
        let mut last = step_on_floor(&mut m, run_crouch(), velocity);
        velocity = last.velocity;
        while last.sliding {
            last = m.step(&t.player, &t.noise, run_crouch(), low(velocity), DT);
            velocity = last.velocity;
        }
        let s = m.step(
            &t.player,
            &t.noise,
            forward(false, false),
            low(velocity),
            DT,
        );
        assert!(s.crouching, "после подката под потолком тело в приседе");
    }

    #[test]
    fn slide_ends_when_blocked_by_obstacle() {
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        assert!(step_on_floor(&mut m, run_crouch(), v).sliding);
        // Движок упёр тело в стену: скорость после move_and_slide почти нулевая.
        let s = step_on_floor(&mut m, run_crouch(), Vec3::NEG_Z * 0.2);
        assert!(!s.sliding, "упёрся в препятствие — подкат кончился");
    }

    #[test]
    fn slide_jump_keeps_momentum() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        let slide_speed = horizontal(s.velocity);
        let jump_input = LocomotionInput {
            jump: true,
            ..run_crouch()
        };
        let s = step_on_floor(&mut m, jump_input, s.velocity);
        assert!(s.jumped, "из подката можно прыгнуть, не отпуская присед");
        assert!(!s.sliding && !s.crouching, "прыжок поднимает из подката");
        assert!(
            (horizontal(s.velocity) - slide_speed).abs() < 1e-3,
            "прыжок сохраняет скорость подката: {} против {slide_speed}",
            horizontal(s.velocity)
        );
        // Присед всё ещё зажат, но тело не приседает снова, а инерция в воздухе не гаснет.
        let mut velocity = s.velocity;
        for _ in 0..20 {
            let s = m.step(&t.player, &t.noise, run_crouch(), airborne(velocity), DT);
            assert!(
                !s.crouching,
                "зажатый присед после прыжка из подката не действует"
            );
            velocity = s.velocity;
        }
        assert!(
            horizontal(velocity) >= slide_speed - 1e-3,
            "инерция в воздухе: {} из {slide_speed}",
            horizontal(velocity)
        );
    }

    #[test]
    fn slide_jump_needs_headroom() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        let low = BodyContext {
            can_stand: false,
            ..grounded(s.velocity)
        };
        let jump_input = LocomotionInput {
            jump: true,
            ..run_crouch()
        };
        let s = m.step(&t.player, &t.noise, jump_input, low, DT);
        assert!(
            !s.jumped && s.sliding,
            "под низким потолком из подката не прыгнуть"
        );
    }

    #[test]
    fn slide_cooldown_prevents_spam() {
        let t = tuning();
        let sl = &t.player.slide;
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        assert!(s.sliding);
        // Отпустил присед — подкат кончился; сразу снова нажал на скорости бега.
        let s = step_on_floor(&mut m, forward(true, false), s.velocity);
        let s = step_on_floor(&mut m, run_crouch(), s.velocity);
        assert!(!s.sliding, "сразу после подката новый не начинается");
        // Отпустил, пробежал дольше перезарядки и нажал снова.
        let mut velocity = s.velocity;
        for _ in 0..((sl.cooldown / DT).ceil() as usize + 1) {
            velocity = step_on_floor(&mut m, forward(true, false), velocity).velocity;
        }
        let s = step_on_floor(&mut m, run_crouch(), velocity);
        assert!(s.sliding, "после перезарядки подкат снова доступен");
    }

    #[test]
    fn slide_steering_is_limited() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        let start_dir = Vec3::new(s.velocity.x, 0.0, s.velocity.z).normalize();
        let sideways = LocomotionInput {
            wish_dir: Vec3::X,
            ..run_crouch()
        };
        let mut velocity = s.velocity;
        let frames = 6;
        for _ in 0..frames {
            velocity = step_on_floor(&mut m, sideways, velocity).velocity;
        }
        let dir = Vec3::new(velocity.x, 0.0, velocity.z).normalize();
        let turned = start_dir.angle_between(dir).to_degrees();
        let limit = t.player.slide.steer_rate_deg * frames as f32 * DT;
        assert!(turned > 0.0, "подкат можно довернуть");
        assert!(
            turned <= limit + 1e-3,
            "довернул на {turned}° (предел {limit}°)"
        );
    }

    /// подкат с рывка — вход ≈ 7 м/с, выход ≈ 2,5 м/с, ≈ 9 м за ≈ 1,9 с.
    #[test]
    fn slide_from_sprint_is_long_like_the_reference() {
        let t = tuning();
        let sl = &t.player.slide;
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let frames = slide_until_end(&mut m, v, 300);
        let sliding: Vec<&LocomotionStep> = frames.iter().filter(|s| s.sliding).collect();
        let entry = horizontal(sliding[0].velocity);
        let distance: f32 = sliding.iter().map(|s| horizontal(s.velocity) * DT).sum();
        let duration = sliding.len() as f32 * DT;
        assert!((entry - 7.0).abs() < 0.05, "вход {entry} м/с");
        assert!((sl.exit_speed - 2.5).abs() < 1e-6);
        assert!((8.5..=9.5).contains(&distance), "подкат {distance} м");
        assert!((1.8..=2.0).contains(&duration), "подкат {duration} с");
    }

    /// за весь подкат доворот не больше `max_steer_deg` от начального направления.
    #[test]
    fn slide_total_steering_is_capped() {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        let start_dir = Vec3::new(s.velocity.x, 0.0, s.velocity.z).normalize();
        let sideways = LocomotionInput {
            wish_dir: Vec3::X,
            ..run_crouch()
        };
        let mut velocity = s.velocity;
        let mut turned: f32 = 0.0;
        while let s = step_on_floor(&mut m, sideways, velocity)
            && s.sliding
        {
            velocity = s.velocity;
            let dir = Vec3::new(velocity.x, 0.0, velocity.z).normalize();
            turned = turned.max(start_dir.angle_between(dir).to_degrees());
        }
        let cap = t.player.slide.max_steer_deg;
        assert!(turned > cap - 1.0, "довернул до предела: {turned}°");
        assert!(
            turned <= cap + 1e-3,
            "довернул на {turned}° (предел {cap}°)"
        );
    }

    /// Подкат по склону: проходит `frames` кадров по полу с нормалью `normal`, возвращает скорость.
    fn slide_on_floor(normal: Vec3, frames: usize) -> f32 {
        let t = tuning();
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        let mut velocity = s.velocity;
        for _ in 0..frames {
            let body = BodyContext {
                floor_normal: normal,
                ..grounded(velocity)
            };
            velocity = m.step(&t.player, &t.noise, run_crouch(), body, DT).velocity;
        }
        horizontal(velocity)
    }

    /// на склоне 10–40° подкат катится вниз; вверх по склону гаснет быстрее; пологий склон —
    /// как ровный пол.
    #[test]
    fn slide_rolls_down_slopes() {
        // Подкат идёт по −Z; нормаль, наклонённая к −Z, — это склон вниз по ходу.
        let slope = |deg: f32, downhill: bool| {
            let sign = if downhill { -1.0 } else { 1.0 };
            Vec3::new(0.0, deg.to_radians().cos(), sign * deg.to_radians().sin())
        };
        let frames = 30;
        let flat = slide_on_floor(Vec3::Y, frames);
        let down = slide_on_floor(slope(25.0, true), frames);
        let up = slide_on_floor(slope(25.0, false), frames);
        let gentle = slide_on_floor(slope(5.0, true), frames);
        let too_steep = slide_on_floor(slope(45.0, true), frames);
        assert!(
            down > flat + 1.0,
            "вниз по склону быстрее: {down} против {flat}"
        );
        assert!(
            down <= tuning().player.slide.max_entry_speed + 1e-3,
            "не быстрее входа"
        );
        assert!(up < flat - 1.0, "вверх медленнее: {up} против {flat}");
        assert!(
            (gentle - flat).abs() < 1e-3,
            "пологий склон — как ровный пол"
        );
        assert!(
            (too_steep - flat).abs() < 1e-3,
            "круче предела — без скатывания"
        );
        // Поперёк склона (скат вбок от хода) подкат не разгоняется и не тормозится.
        let (sin, cos) = 25.0_f32.to_radians().sin_cos();
        let across = slide_on_floor(Vec3::new(sin, cos, 0.0), frames);
        assert!(
            (across - flat).abs() < 1e-3,
            "поперёк склона — как ровный пол: {across}"
        );
    }

    #[test]
    fn brief_loss_of_floor_keeps_slide() {
        let t = tuning();
        let l = &t.player.locomotion;
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let s = step_on_floor(&mut m, run_crouch(), v);
        let speed = horizontal(s.velocity);
        // Кочка: тело на кадр оторвалось от пола (в пределах времени койота).
        let s = m.step(&t.player, &t.noise, run_crouch(), airborne(s.velocity), DT);
        assert!(s.sliding, "кадр без пола не обрывает подкат");
        assert!(
            (horizontal(s.velocity) - speed).abs() < 1e-3,
            "в воздухе скорость подката не гаснет"
        );
        // Сорвался с края: дольше времени койота — подкат кончается.
        let mut velocity = s.velocity;
        let mut sliding = true;
        for _ in 0..((l.coyote_time / DT).ceil() as usize + 1) {
            let s = m.step(&t.player, &t.noise, run_crouch(), airborne(velocity), DT);
            velocity = s.velocity;
            sliding = s.sliding;
        }
        assert!(!sliding, "в полёте подкат кончился");
    }

    #[test]
    fn slide_is_noisy_and_has_its_own_exposure() {
        let t = tuning();
        let n = &t.noise.slide;
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        let frames = slide_until_end(&mut m, v, 200);
        let sliding: Vec<&LocomotionStep> = frames.iter().filter(|s| s.sliding).collect();
        assert_eq!(
            sliding[0].slide_noise_radius,
            Some(n.radius),
            "шум в момент начала подката"
        );
        let distance: f32 = sliding.iter().map(|s| horizontal(s.velocity) * DT).sum();
        let pulses = sliding
            .iter()
            .filter(|s| s.slide_noise_radius.is_some())
            .count();
        let expected = 1 + (distance / n.interval).floor() as usize;
        assert!(
            pulses.abs_diff(expected) <= 1,
            "{pulses} шумов за {distance} м, ожидалось {expected}"
        );
        assert!(
            sliding
                .iter()
                .all(|s| s.footstep_radius.is_none() && !s.stepped),
            "в подкате нет шагов"
        );
        assert!(
            sliding
                .iter()
                .all(|s| s.exposure == t.player.exposure.sliding)
        );
        assert_eq!(
            exposure(&t.player, true, Gait::Slide),
            t.player.exposure.sliding
        );
    }

    #[test]
    fn reset_motion_ends_slide() {
        let mut m = LocomotionModel::new();
        let v = run_up(&mut m);
        assert!(step_on_floor(&mut m, run_crouch(), v).sliding);
        m.reset_motion(false);
        assert!(!m.sliding(), "телепорт и забирание обрывают подкат");
    }

    #[test]
    fn gait_codes_are_stable() {
        assert_eq!(Gait::Sneak.code(), 3);
        assert_eq!(Gait::Slide.code(), 4);
    }
}
