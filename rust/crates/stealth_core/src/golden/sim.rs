//! Прогон сценария: лента ввода → модели ядра → упрощённое тело → строки трассы.
//!
//! Повторяет порядок слоя Godot в одном такте (`player.gd::_physics_process`): состояние игрока
//! (земля — `ground_state.gd`, путь — `traverse_state.gd`, вис — `hang_state.gd`), затем телепорт
//! (`blink_ability.gd`, разрешение — по состоянию **после** такта), затем ощущения камеры
//! (`ViewFeel::step`) и выглядывание (`first_person_camera.gd::update_view`).
//!
//! **Тело упрощено.** Вместо `move_and_slide` — интегратор: позиция += скорость × dt; пол — самый
//! высокий верх коробки под дном тела (центр и точки по окружности радиуса, как плоское дно
//! цилиндра). Стен и скольжения нет. Прилипание к полу — только в пределах `surface_skin` (остаток
//! подъёма на ступень): длинное прилипание Godot на кромках ступеней срывается, и спуск решает
//! `plan_step_down` — как в игре. Чтобы упрощение не врало молча, тело на земле после каждого такта
//! проверяется на пересечение с коробками: сценарий, который ведёт тело в стену, падает.
//!
//! **Время — как в игре.** Такт — `1/60` в `f64` ([`DT`]), как `delta` у Godot. В `f32` он
//! приводится там же, где в игре ([`DT_F32`]): шаг модели передвижения, ощущения камеры,
//! выглядывание, сдвиг тела. Часы пути (`moves::TraverseClock`) получают `f64` без приведения, как
//! `traverse_state.gd`, поэтому подъём 0,2 и 0,3 с длится 13 и 19 кадров — как в игре (тест
//! `mantle_frames_match_game_clock`). Перезарядки в прогоне нет: в сценариях один рывок.
//!
//! **Что не воспроизводится без Godot** (в трассу не пишется):
//! - столкновения `move_and_slide` со стенами (сценарии к стенам не подходят, см. проверку выше);
//! - склон задан только нормалью пола: высота тела на склоне не меняется;
//! - взгляд постоянный (−Z), поворотов тела и камеры нет, поэтому оси тела совпадают с мировыми;
//! - камера показа: интерполяция между физическими кадрами, `head_bob_scale`, твин расширения поля
//!   зрения при рывке (`kick_fov`) — это GDScript, в трассе только поза ядра (`ViewPose`);
//! - ограничение выглядывания лучами к стенам: стен рядом нет, смещение не ограничивается;
//! - перезарядка телепорта: в сценариях один рывок;
//! - шумы, события скрытности и сигналы урона: в трассе — решения модели (радиусы, коды урона).

use glam::Vec3;

use super::TraceRow;
use crate::activity::Load;
use crate::config::GameTuning;
use crate::locomotion::{
    BodyContext, FallDamage, Gait, LocomotionInput, LocomotionModel, LocomotionStep,
};
use crate::moves::{MantleAttempt, MantleInput, TraverseClock, catch_fall_speed, mantle_attempt};
use crate::test_support::BoxWorld;
use crate::traversal::{
    self, BlinkOutcome, BlinkPlan, BodyShape, Ledge, MantleKind, MantleQuery, MantleTrigger,
    SpatialQuery, TraversalRules,
};
use crate::view_feel::{LeanSpring, ViewEvent, ViewFeel, ViewFeelInput, ViewPose};

/// Физический такт, с, как его отдаёт Godot: `delta` в `_physics_process` — `1/60` в `f64`.
/// Без приведения идёт только в часы пути (`traverse_state.gd`) и в `vertical_snap` (GDScript).
const DT: f64 = 1.0 / 60.0;

/// Такт, приведённый к `f32`, — там, где его приводит игра: `delta as f32` в фасадах
/// `stealth_godot` (`WorldHost.player_step`, `ViewFeel.step`, `step_lean`), `Vector3 * delta`
/// в GDScript и `velocity * delta` в `move_and_slide` (считают в `real_t`, то есть `f32`).
const DT_F32: f32 = DT as f32;

/// Точек опоры по окружности дна тела (плюс центр).
const SUPPORT_SAMPLES: usize = 8;

/// Как глубоко искать пол под телом, м.
const SUPPORT_DEPTH: f32 = 1000.0;

/// Допуск посадки на пол, м: метка `air` не зависит от последнего разряда числа.
const FLOOR_EPSILON: f32 = 1e-4;

/// Покомпонентный ноль смещения, как `Vector3.is_zero_approx()` в Godot (`CMP_EPSILON`).
const GODOT_CMP_EPSILON: f32 = 1e-5;

/// Ввод одного такта, уже в мировых координатах (как после `Player.wish_direction`).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Controls {
    pub(super) wish_dir: Vec3,
    pub(super) run: bool,
    pub(super) slow: bool,
    pub(super) crouch: bool,
    /// Прыжок нажат на этом такте.
    pub(super) jump_pressed: bool,
    /// Прыжок удерживается (зацеп за край в полёте).
    pub(super) jump_held: bool,
    /// Вперёд нажато на этом такте (подтянуться из виса).
    pub(super) forward_pressed: bool,
    /// Выглядывание: −1 — влево, +1 — вправо.
    pub(super) lean: f32,
    /// Телепорт отпущен на этом такте с прицелом в этом направлении.
    pub(super) blink_aim: Option<Vec3>,
}

impl Controls {
    pub(super) fn toward(wish_dir: Vec3) -> Self {
        Self {
            wish_dir,
            ..Self::default()
        }
    }

    pub(super) fn run(self) -> Self {
        Self { run: true, ..self }
    }

    pub(super) fn slow(self) -> Self {
        Self { slow: true, ..self }
    }

    pub(super) fn crouch(self) -> Self {
        Self {
            crouch: true,
            ..self
        }
    }

    /// Нажатие прыжка на этом такте (удержание — только в этом же такте).
    pub(super) fn jump(self) -> Self {
        Self {
            jump_pressed: true,
            jump_held: true,
            ..self
        }
    }
}

/// Сценарий трассы: мир, старт, длительность и лента ввода по номеру такта.
pub(super) struct Scenario {
    tuning: GameTuning,
    world: BoxWorld,
    /// Ступни в начале; тело стоит на полу.
    start: Vec3,
    /// Взгляд по горизонтали (постоянный: поворотов в сценариях нет).
    facing: Vec3,
    /// Нормаль пола для стендов-склонов; геометрия при этом ровная (см. шапку модуля).
    floor_normal: Vec3,
    ticks: u32,
    input: Box<dyn Fn(u32) -> Controls>,
}

impl Scenario {
    pub(super) fn new(
        tuning: GameTuning,
        world: BoxWorld,
        start: Vec3,
        seconds: f32,
        input: impl Fn(u32) -> Controls + 'static,
    ) -> Self {
        Self {
            tuning,
            world,
            start,
            facing: Vec3::NEG_Z,
            floor_normal: Vec3::Y,
            ticks: (f64::from(seconds) / DT).round() as u32,
            input: Box::new(input),
        }
    }

    pub(super) fn with_floor_normal(self, floor_normal: Vec3) -> Self {
        Self {
            floor_normal,
            ..self
        }
    }
}

/// Прогоняет сценарий и возвращает строку на каждый такт. `name` — для сообщений об ошибке.
pub(super) fn run_trace(name: &str, scenario: &Scenario) -> Vec<TraceRow> {
    let mut sim = Sim::new(name, scenario);
    (0..scenario.ticks)
        .map(|tick| sim.tick(tick, (scenario.input)(tick)))
        .collect()
}

/// Чем кончается перемещение по пути.
#[derive(Debug, Clone, Copy)]
enum Finish {
    Mantle {
        start: Vec3,
        top: Vec3,
        entry_speed: f32,
        kind: MantleKind,
    },
    Blink(BlinkPlan),
}

/// Перемещение по рассчитанному ядром пути (`traverse_state.gd`).
#[derive(Debug, Clone, Copy)]
struct Traverse {
    from: Vec3,
    to: Vec3,
    clock: TraverseClock,
    finish: Finish,
}

#[derive(Debug, Clone, Copy)]
enum Mode {
    Ground,
    Traverse(Traverse),
    /// Уступ, на который можно подтянуться из виса.
    Hang(Ledge),
}

struct Sim<'a> {
    name: &'a str,
    s: &'a Scenario,
    model: LocomotionModel,
    feel: ViewFeel,
    lean: LeanSpring,
    mode: Mode,
    pos: Vec3,
    vel: Vec3,
    /// Как `is_on_floor()` в Godot: меняется только интегратором, после перемещений остаётся прежним.
    on_floor: bool,
    /// Последний шаг модели (`PlayerState.last` мира), `None` после сброса.
    motor_last: Option<LocomotionStep>,
    /// Что состояния сообщили слою ощущений за такт (`Player.report_*`).
    motor_stepped: bool,
    vertical_snap: f32,
    feel_event: Option<ViewEvent>,
    /// Глаза относительно ступней с прошлого такта: выглядывание (x) и высота глаз (y).
    eye_local: Vec3,
}

impl<'a> Sim<'a> {
    fn new(name: &'a str, s: &'a Scenario) -> Self {
        Self {
            name,
            s,
            model: LocomotionModel::new(),
            feel: ViewFeel::new(),
            lean: LeanSpring::new(),
            mode: Mode::Ground,
            pos: s.start,
            vel: Vec3::ZERO,
            on_floor: true,
            motor_last: None,
            motor_stepped: false,
            vertical_snap: 0.0,
            feel_event: None,
            eye_local: Vec3::Y * s.tuning.player.body.stand_eye_height,
        }
    }

    /// Правила перемещений для тела в стойке `crouching` (`stealth_godot::traversal::rules`).
    fn rules(&self, crouching: bool) -> TraversalRules<'a> {
        let t = &self.s.tuning;
        TraversalRules {
            blink: &t.abilities.blink,
            ledge: &t.abilities.ledge,
            mantle: &t.abilities.mantle,
            body: self.body_shape(crouching),
            crouch_height: t.player.body.crouch_height,
            crouch_eye_height: t.player.body.crouch_eye_height,
        }
    }

    fn body_shape(&self, crouching: bool) -> BodyShape {
        let body = &self.s.tuning.player.body;
        BodyShape {
            radius: body.radius,
            height: body.height(crouching),
        }
    }

    fn skin(&self) -> f32 {
        self.s.tuning.abilities.ledge.surface_skin
    }

    /// Помещается ли тело в стойке `crouching` здесь (`TraversalSolver.body_fits`).
    fn fits(&self, crouching: bool) -> bool {
        let lifted = self.pos + Vec3::Y * self.skin();
        self.s.world.body_fits(lifted, self.body_shape(crouching))
    }

    fn tick(&mut self, tick: u32, c: Controls) -> TraceRow {
        let mut state = Vec::new();
        self.motor_stepped = false;
        self.vertical_snap = 0.0;
        self.feel_event = None;
        match self.mode {
            Mode::Ground => self.ground(tick, c, &mut state),
            Mode::Traverse(t) => self.traverse(t, &mut state),
            Mode::Hang(ledge) => self.hang(ledge, c, &mut state),
        }
        // Разрешение телепорта — по состоянию после такта: рывок возможен и в такте, где кончился
        // подъём или игрок отпустил уступ.
        if let Some(aim) = c.blink_aim
            && !matches!(self.mode, Mode::Traverse(_))
        {
            self.blink(aim, &mut state);
        }
        self.update_view(c, &mut state);
        TraceRow {
            tick,
            pos: self.pos,
            vel: self.vel,
            state: state.join(","),
        }
    }

    /// `ground_state.gd`: забирание, иначе шаг модели, подъём на ступень, сдвиг, спуск со ступени.
    fn ground(&mut self, tick: u32, c: Controls, state: &mut Vec<String>) {
        if let Some((ledge, kind, duration)) = self.find_mantle(c) {
            state.push("mantle_start".into());
            self.start_mantle(ledge, kind, duration, state);
            return;
        }
        let step = self.motor_step(c);
        let was_on_floor = self.on_floor;
        let start_y = self.pos.y;
        let grounded_move = was_on_floor && self.vel.y <= 0.0;
        if grounded_move {
            self.step_up();
        }
        self.integrate(grounded_move);
        if was_on_floor && !self.on_floor && self.vel.y <= 0.0 {
            self.step_down();
        }
        if was_on_floor && self.on_floor {
            // `ground_state.gd`: счёт во `float` GDScript (f64), в фасад ощущений — `f32`.
            let snap = (f64::from(self.pos.y) - f64::from(start_y)) - f64::from(self.vel.y) * DT;
            self.vertical_snap = snap as f32;
        }
        self.motor_stepped = true;
        assert!(
            self.fits(self.model.crouching()),
            "{}: такт {tick}: тело в {} пересекло коробку — упрощённое тело не знает стен, \
             поправьте сценарий",
            self.name,
            self.pos
        );
        state.extend(step_tokens(&step, self.on_floor));
        if self.vertical_snap.abs() > FLOOR_EPSILON {
            state.push(num("snap", self.vertical_snap));
        }
    }

    /// Шаг модели передвижения (как в `World::player_step` на земле), скорость — в тело.
    fn motor_step(&mut self, c: Controls) -> LocomotionStep {
        let t = &self.s.tuning;
        let crouching = self.model.crouching();
        let body = BodyContext {
            velocity: self.vel,
            on_floor: self.on_floor,
            can_stand: !crouching || self.fits(false),
            feet_height: self.pos.y,
            floor_normal: if self.on_floor {
                self.s.floor_normal
            } else {
                Vec3::Y
            },
        };
        let input = LocomotionInput {
            wish_dir: c.wish_dir,
            facing: self.s.facing,
            run: c.run,
            slow: c.slow,
            crouch: c.crouch,
            jump: c.jump_pressed,
            load: Load::Free,
        };
        let step = self.model.step(&t.player, &t.noise, input, body, DT_F32);
        self.motor_last = Some(step);
        self.vel = step.velocity;
        step
    }

    /// Смещение за такт по горизонтали.
    fn motion(&self) -> Vec3 {
        Vec3::new(self.vel.x, 0.0, self.vel.z) * DT_F32
    }

    /// `ground_state.gd::_step_up`: ядро решает, на сколько поднять тело перед сдвигом.
    fn step_up(&mut self) {
        let motion = self.motion();
        if motion.abs().max_element() < GODOT_CMP_EPSILON {
            return;
        }
        let rules = self.rules(self.model.crouching());
        let steps = &self.s.tuning.player.steps;
        if let Some(step) = traversal::plan_step_up(&self.s.world, &rules, steps, self.pos, motion)
        {
            self.pos.y += step.lift;
        }
    }

    /// `ground_state.gd::_step_down`: тело сошло с кромки — ступень (опуститься) или обрыв.
    /// После спуска `apply_floor_snap()` ставит тело на пол.
    fn step_down(&mut self) {
        let rules = self.rules(self.model.crouching());
        let steps = &self.s.tuning.player.steps;
        let drop = traversal::plan_step_down(&self.s.world, &rules, steps, self.pos, self.motion());
        if let Some(drop) = drop.filter(|d| *d > 0.0) {
            self.pos.y -= drop;
            self.vel.y = 0.0;
            self.on_floor = true;
        }
    }

    /// Нарочное забирание (нажатие прыжка, удержание в полёте) или перемахивание на бегу.
    fn find_mantle(&self, c: Controls) -> Option<(Ledge, MantleKind, f32)> {
        let rules = self.rules(false);
        let flat = Vec3::new(self.vel.x, 0.0, self.vel.z);
        let attempt = mantle_attempt(MantleInput {
            jump_pressed: c.jump_pressed,
            jump_held: c.jump_held,
            on_floor: self.on_floor,
            crouching: self.model.crouching(),
            moving: c.wish_dir != Vec3::ZERO,
        })?;
        let eye = self.pos + self.eye_local;
        let query = match attempt {
            MantleAttempt::Deliberate => MantleQuery {
                feet: self.pos,
                eye,
                crouched: self.model.crouching(),
                facing: self.s.facing,
                fall_speed: catch_fall_speed(self.on_floor, self.vel.y),
                carrying_body: false,
                trigger: MantleTrigger::Deliberate,
            },
            MantleAttempt::Vault => {
                if !traversal::vault_speed_reached(rules.mantle, flat.length()) {
                    return None;
                }
                MantleQuery {
                    feet: self.pos,
                    eye,
                    crouched: self.model.crouching(),
                    facing: flat,
                    fall_speed: 0.0,
                    carrying_body: false,
                    trigger: MantleTrigger::Vault {
                        speed: flat.length(),
                    },
                }
            }
        };
        traversal::find_mantle(&self.s.world, &rules, &query).map(|p| (p.ledge, p.kind, p.duration))
    }

    /// `Player.start_mantle`: в низкий проём тело приседает сразу.
    fn start_mantle(
        &mut self,
        ledge: Ledge,
        kind: MantleKind,
        duration: f32,
        state: &mut Vec<String>,
    ) {
        state.push(code("mantle_kind", kind.code()));
        state.push(num("duration", duration));
        if ledge.crouch_only {
            state.push("crouch_only".into());
            self.model.enter_crouch();
        }
        let finish = Finish::Mantle {
            start: self.pos,
            top: ledge.top_feet,
            entry_speed: self.motor_last.map_or(0.0, |s| s.wish_speed),
            kind,
        };
        self.enter_traverse(ledge.top_feet, duration, finish);
    }

    fn enter_traverse(&mut self, to: Vec3, duration: f32, finish: Finish) {
        self.vel = Vec3::ZERO;
        self.lean.reset();
        self.mode = Mode::Traverse(Traverse {
            from: self.pos,
            to,
            clock: TraverseClock::new(duration),
            finish,
        });
    }

    /// `traverse_state.gd`: точка пути по прогрессу (подъём сообщает его камере), по прибытии —
    /// завершение.
    fn traverse(&mut self, mut t: Traverse, state: &mut Vec<String>) {
        // Как `traverse_state.gd`: `_clock.advance(delta)` — шаг Godot без приведения к f32.
        let progress = t.clock.advance(DT);
        let a = &self.s.tuning.abilities;
        match t.finish {
            Finish::Mantle { kind, .. } => {
                self.pos = traversal::mantle_point(t.from, t.to, &a.mantle, progress);
                self.feel_event = Some(ViewEvent::MantleNod { progress });
                state.push(code("mantle", kind.code()));
            }
            Finish::Blink(plan) => {
                self.pos = traversal::blink_point(t.from, t.to, &a.blink, progress);
                state.push(code("blink", plan.outcome.code()));
            }
        }
        state.push(num("progress", progress));
        self.mode = Mode::Traverse(t);
        if t.clock.finished() {
            self.finish(t.finish, state);
        }
    }

    fn finish(&mut self, finish: Finish, state: &mut Vec<String>) {
        match finish {
            Finish::Mantle {
                start,
                top,
                entry_speed,
                kind,
            } => {
                let mantle = &self.s.tuning.abilities.mantle;
                let exit = traversal::mantle_exit_velocity(start, top, mantle, entry_speed, kind);
                self.land(exit);
            }
            Finish::Blink(plan) => {
                state.push("blink_arrive".into());
                self.feel_event = Some(ViewEvent::BlinkArrive);
                if plan.crouched {
                    self.model.enter_crouch();
                }
                match plan.ledge.filter(|_| plan.outcome == BlinkOutcome::Hang) {
                    Some(ledge) => self.enter_hang(ledge),
                    None => self.land(plan.exit_velocity),
                }
            }
        }
    }

    /// `Player._land`: на землю со скоростью `exit_velocity`.
    fn land(&mut self, exit_velocity: Vec3) {
        self.vel = exit_velocity;
        self.model.reset_motion(false);
        self.motor_last = None;
        self.mode = Mode::Ground;
    }

    /// `hang_state.gd::enter` (поворот тела к стене не моделируется: взгляд уже на стену).
    fn enter_hang(&mut self, ledge: Ledge) {
        self.vel = Vec3::ZERO;
        self.lean.reset();
        self.model.reset_motion(false);
        self.motor_last = None;
        self.feel_event = Some(ViewEvent::HangCatch);
        self.mode = Mode::Hang(ledge);
    }

    /// `hang_state.gd`: вперёд или прыжок — подтянуться, присед — отпустить.
    fn hang(&mut self, ledge: Ledge, c: Controls, state: &mut Vec<String>) {
        self.vel = Vec3::ZERO;
        state.push("hang".into());
        let pull_up = c.jump_pressed || c.forward_pressed;
        // Под закрытой кромкой герой висит и не поднимается.
        if pull_up
            && traversal::hang_climb_is_clear(&self.s.world, &self.rules(false), self.pos, &ledge)
        {
            let plan = traversal::hang_mantle_plan(&self.s.tuning.abilities.mantle, ledge);
            state.push("mantle_start".into());
            self.start_mantle(plan.ledge, plan.kind, plan.duration, state);
        } else if c.crouch {
            state.push("release".into());
            self.mode = Mode::Ground;
        }
    }

    /// `blink_ability.gd`: план ядра по прицелу от глаз (`camera.eye_position()` — поза прошлого
    /// такта) и рывок по пути.
    fn blink(&mut self, aim: Vec3, state: &mut Vec<String>) {
        let eye = self.pos + self.eye_local;
        let plan = traversal::plan_blink(&self.s.world, &self.rules(false), self.pos, eye, aim);
        let Some(plan) = plan else {
            state.push("blink_none".into());
            return;
        };
        state.push(code("blink_start", plan.outcome.code()));
        if plan.crouched {
            state.push("crouched".into());
        }
        let duration = self.s.tuning.abilities.blink.travel_time;
        self.enter_traverse(plan.feet, duration, Finish::Blink(plan));
    }

    /// `player.gd::_update_view`: шаг ощущений камеры по тому, что сообщили состояния, затем
    /// пружина выглядывания (только на земле), смещение и крен камеры.
    fn update_view(&mut self, c: Controls, state: &mut Vec<String>) {
        let t = &self.s.tuning;
        let last = self.motor_last.filter(|_| self.motor_stepped);
        // Взгляд по −Z без поворотов: оси тела совпадают с мировыми.
        let local_velocity = if self.motor_stepped {
            self.vel
        } else {
            Vec3::ZERO
        };
        let input = ViewFeelInput {
            gait: last.map_or(Gait::Idle, |s| s.gait),
            on_floor: self.on_floor,
            crouching: self.model.crouching(),
            horizontal_speed: Vec3::new(local_velocity.x, 0.0, local_velocity.z).length(),
            local_velocity,
            stride_phase: last.map_or(0.0, |s| s.stride_phase),
            stride_parity: last.is_some_and(|s| s.stride_parity),
            landing_impact: last.and_then(|s| s.landing_impact),
            jumped: last.is_some_and(|s| s.jumped),
            vertical_snap: self.vertical_snap,
            event: self.feel_event,
        };
        let pose = self
            .feel
            .step(&t.player, &t.abilities.mantle, &input, DT_F32);
        state.extend(pose_tokens(&pose, self.feel_event));

        let camera = &t.player.camera;
        let target = if matches!(self.mode, Mode::Ground) {
            c.lean
        } else {
            0.0
        };
        let amount = self.lean.step(camera, target, DT_F32);
        let lean_offset = amount * camera.lean_distance;
        if amount != 0.0 {
            state.push(num("lean", amount));
            state.push(num("lean_offset", lean_offset));
            state.push(num(
                "lean_roll",
                -amount * camera.lean_roll_deg.to_radians(),
            ));
        }
        let eye_height = if pose.eye_height > 0.0 {
            pose.eye_height
        } else {
            t.player.body.stand_eye_height
        };
        self.eye_local = Vec3::new(lean_offset, eye_height, 0.0);
    }

    /// Упрощённый `move_and_slide`: сдвиг по скорости и посадка на пол под дном тела. `snap` —
    /// тело шло по полу и не взлетает: прилипает к полу в пределах `surface_skin`.
    fn integrate(&mut self, snap: bool) {
        let mut next = self.pos + self.vel * DT_F32;
        let skin = self.skin();
        let reach = if snap { skin } else { 0.0 } + FLOOR_EPSILON;
        match self.support(next, self.pos.y.max(next.y) + skin) {
            Some(floor) if next.y <= floor + reach => {
                next.y = floor;
                self.vel.y = 0.0;
                self.on_floor = true;
            }
            _ => self.on_floor = false,
        }
        self.pos = next;
    }

    /// Самый высокий пол под дном тела не выше `probe_top`: центр и точки по окружности радиуса.
    fn support(&self, feet: Vec3, probe_top: f32) -> Option<f32> {
        let radius = self.s.tuning.player.body.radius;
        let floor_y = self.s.tuning.abilities.ledge.floor_min_normal_y;
        let ring = (0..SUPPORT_SAMPLES).map(|i| {
            let angle = std::f32::consts::TAU * i as f32 / SUPPORT_SAMPLES as f32;
            Vec3::new(angle.cos(), 0.0, angle.sin()) * radius
        });
        std::iter::once(Vec3::ZERO)
            .chain(ring)
            .filter_map(|offset| {
                let from = Vec3::new(feet.x + offset.x, probe_top, feet.z + offset.z);
                self.s
                    .world
                    .cast_ray(from, from - Vec3::Y * SUPPORT_DEPTH)
                    .filter(|hit| hit.normal.y >= floor_y)
                    .map(|hit| hit.point.y)
            })
            .reduce(f32::max)
    }
}

fn num(key: &str, value: f32) -> String {
    format!("{key}={value:.6}")
}

fn code(key: &str, value: i64) -> String {
    format!("{key}={value}")
}

/// Стабильный код события ощущений (`ViewEvent::*_CODE`).
fn event_code(event: ViewEvent) -> i64 {
    match event {
        ViewEvent::HangCatch => ViewEvent::HANG_CATCH_CODE,
        ViewEvent::MantleNod { .. } => ViewEvent::MANTLE_CODE,
        ViewEvent::BlinkArrive => ViewEvent::BLINK_ARRIVE_CODE,
    }
}

/// Метки шага модели передвижения: походка, фаза шага и события такта.
fn step_tokens(step: &LocomotionStep, on_floor: bool) -> Vec<String> {
    let mut tokens = vec![code("gait", step.gait.code())];
    let flags = [
        (step.crouching, "crouch"),
        (!on_floor, "air"),
        (step.jumped, "jump"),
        (step.stepped, "step"),
    ];
    tokens.extend(
        flags
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, f)| (*f).to_owned()),
    );
    tokens.push(num("phase", step.stride_phase));
    tokens.push(code("parity", i64::from(step.stride_parity)));
    tokens.push(num("wish", step.wish_speed));
    let events = [
        ("footstep", step.footstep_radius),
        ("slide_noise", step.slide_noise_radius),
        ("impact", step.landing_impact),
        ("land", step.fall_height),
        ("landing_noise", step.landing_radius),
    ];
    tokens.extend(events.iter().filter_map(|(k, v)| v.map(|v| num(k, v))));
    if let Some(damage) = step.fall_damage {
        tokens.push(code("fall_damage", damage.code()));
        if let FallDamage::Hurt { severity } = damage {
            tokens.push(num("severity", severity));
        }
    }
    tokens.push(num("exposure", step.exposure));
    tokens
}

/// Метки позы камеры ядра и события ощущений такта.
fn pose_tokens(pose: &ViewPose, event: Option<ViewEvent>) -> Vec<String> {
    let mut tokens = vec![
        num("cam_x", pose.offset.x),
        num("cam_y", pose.offset.y),
        num("pitch", pose.pitch),
        num("roll", pose.roll),
        num("fov", pose.fov_add),
        num("eye", pose.eye_height),
    ];
    tokens.extend(event.map(|e| code("feel_event", event_code(e))));
    tokens
}
