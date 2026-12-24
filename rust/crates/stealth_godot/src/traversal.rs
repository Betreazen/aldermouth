//! `TraversalSolver` — телепорт, уступы и проверки места для тела на физике Godot.

use godot::classes::{
    CylinderShape3D, Node3D, PhysicsDirectSpaceState3D, PhysicsRayQueryParameters3D,
    PhysicsShapeQueryParameters3D,
};
use godot::prelude::*;
use stealth_core::glam::Vec3;
use stealth_core::moves::{self, MantleAttempt, MantleInput};
use stealth_core::traversal::{
    self, BlinkOutcome, BodyShape, Ledge, LineChannel, MantleKind, MantlePlan, MantleQuery,
    MantleTrigger, RayHit, SpatialQuery, TraversalRules,
};
use stealth_core::world::agent_steps;

use crate::config::GameConfig;
use crate::convert::{to_vec3, to_vector3};

/// План телепорта для GDScript.
#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct BlinkPlanView {
    /// 0 — встать, 1 — повиснуть, 2 — упасть.
    #[var(no_set)]
    outcome: i64,
    #[var(no_set)]
    feet: Vector3,
    #[var(no_set)]
    marker: Vector3,
    /// Для падения — высота падения до точки под ступнями; иначе 0.
    #[var(no_set)]
    fall_height: f32,
    /// Скорость после прибытия: рывок переходит в движение.
    #[var(no_set)]
    exit_velocity: Vector3,
    /// Уступ, если исход — вис; иначе null.
    #[var(no_set)]
    ledge: Option<Gd<LedgeView>>,
    /// В точке прибытия место только для присевшего тела: прибыть в приседе.
    #[var(no_set)]
    crouched: bool,
}

/// Уступ для GDScript и как на него забраться.
#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct LedgeView {
    #[var(no_set)]
    edge: Vector3,
    #[var(no_set)]
    top_feet: Vector3,
    #[var(no_set)]
    wall_normal: Vector3,
    /// Над краем место только для присевшего тела: забирание кончается в приседе.
    #[var(no_set)]
    crouch_only: bool,
    /// Тип подъёма (`TraversalSolver.MANTLE_*`).
    #[var(no_set)]
    kind: i64,
    /// Длительность подъёма, с (для уступа виса — подъём из виса).
    #[var(no_set)]
    duration: f32,
}

impl LedgeView {
    fn new(l: &Ledge, kind: MantleKind, duration: f32) -> Gd<Self> {
        Gd::from_object(Self {
            edge: to_vector3(l.edge),
            top_feet: to_vector3(l.top_feet),
            wall_normal: to_vector3(l.wall_normal),
            crouch_only: l.crouch_only,
            kind: kind.code(),
            duration,
        })
    }

    fn from_plan(p: &MantlePlan) -> Gd<Self> {
        Self::new(&p.ledge, p.kind, p.duration)
    }
}

#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct TraversalSolver {
    config: Gd<GameConfig>,
    /// Что считается геометрией для лучей телепорта и поиска уступов (стены, полы).
    #[var]
    geometry_mask: u32,
    /// Что мешает телу встать (геометрия и другие персонажи).
    #[var]
    body_mask: u32,
}

#[godot_api]
impl TraversalSolver {
    #[constant]
    const OUTCOME_STAND: i64 = BlinkOutcome::Stand.code();
    #[constant]
    const OUTCOME_HANG: i64 = BlinkOutcome::Hang.code();
    #[constant]
    const OUTCOME_FALL: i64 = BlinkOutcome::Fall.code();
    #[constant]
    const MANTLE_LOW: i64 = MantleKind::Low.code();
    #[constant]
    const MANTLE_MID: i64 = MantleKind::Mid.code();
    #[constant]
    const MANTLE_HIGH: i64 = MantleKind::High.code();
    #[constant]
    const ATTEMPT_NONE: i64 = MantleAttempt::NONE_CODE;
    #[constant]
    const ATTEMPT_MANTLE: i64 = MantleAttempt::Deliberate.code();
    #[constant]
    const ATTEMPT_VAULT: i64 = MantleAttempt::Vault.code();

    #[func]
    fn create(config: Gd<GameConfig>, geometry_mask: u32, body_mask: u32) -> Gd<Self> {
        Gd::from_object(Self {
            config,
            geometry_mask,
            body_mask,
        })
    }

    /// План телепорта. `world` — любой узел в нужном мире; вызывать в физическом кадре.
    /// `exclude` — RID тел, которые не мешают (сам игрок). null, если телепорт невозможен.
    #[func]
    fn plan_blink(
        &self,
        world: Gd<Node3D>,
        feet: Vector3,
        eye: Vector3,
        aim: Vector3,
        exclude: Array<Rid>,
    ) -> Option<Gd<BlinkPlanView>> {
        let tuning = self.config.bind().tuning();
        let space = GodotSpace::new(&world, self.geometry_mask, self.body_mask, exclude)?;
        let rules = rules(&tuning, false);
        let plan =
            traversal::plan_blink(&space, &rules, to_vec3(feet), to_vec3(eye), to_vec3(aim))?;
        Some(Gd::from_object(BlinkPlanView {
            outcome: plan.outcome.code(),
            feet: to_vector3(plan.feet),
            marker: to_vector3(plan.marker),
            fall_height: plan.fall_height,
            exit_velocity: to_vector3(plan.exit_velocity),
            ledge: plan.ledge.map(|l| {
                LedgeView::from_plan(&traversal::hang_mantle_plan(&tuning.abilities.mantle, l))
            }),
            crouched: plan.crouched,
        }))
    }

    /// Какой уступ искать на этом кадре (`ATTEMPT_*`): нажатие прыжка или удержание в полёте —
    /// нарочное забирание (`find_mantle`), бег стоя без нажатия — перемахивание (`find_vault`).
    /// `move_input` — ввод движения.
    #[func]
    fn mantle_attempt(
        jump_pressed: bool,
        jump_held: bool,
        on_floor: bool,
        crouching: bool,
        move_input: Vector2,
    ) -> i64 {
        moves::mantle_attempt(MantleInput {
            jump_pressed,
            jump_held,
            on_floor,
            crouching,
            moving: move_input != Vector2::ZERO,
        })
        .map_or(MantleAttempt::NONE_CODE, MantleAttempt::code)
    }

    /// Скорость падения для `find_mantle`, м/с: на земле и в полёте вверх — 0, в падении — модуль
    /// вертикальной скорости `vertical_velocity`.
    #[func]
    fn catch_fall_speed(on_floor: bool, vertical_velocity: f32) -> f32 {
        moves::catch_fall_speed(on_floor, vertical_velocity)
    }

    /// Уступ для нарочного забирания перед игроком (прыжок у края или удержание прыжка в полёте).
    /// `fall_speed` — скорость падения, м/с (0 — на земле): быстро падая, ловятся только высокие края.
    /// null, если забраться некуда.
    #[func]
    fn find_mantle(
        &self,
        world: Gd<Node3D>,
        feet: Vector3,
        facing: Vector3,
        fall_speed: f32,
        exclude: Array<Rid>,
    ) -> Option<Gd<LedgeView>> {
        self.mantle_query(
            world,
            exclude,
            MantleQuery {
                feet: to_vec3(feet),
                eye: stand_eye(&self.config.bind().tuning(), feet),
                // Обёртка — для стендов GUT стоя; живая игра берёт стойку мотора в ядре.
                crouched: false,
                facing: to_vec3(facing),
                fall_speed: fall_speed.max(0.0),
                carrying_body: false,
                trigger: MantleTrigger::Deliberate,
            },
        )
    }

    /// Перемахивание на бегу: низкий уступ по ходу движения `velocity` (без нажатия). null — нет.
    #[func]
    fn find_vault(
        &self,
        world: Gd<Node3D>,
        feet: Vector3,
        velocity: Vector3,
        exclude: Array<Rid>,
    ) -> Option<Gd<LedgeView>> {
        let flat = Vec3::new(velocity.x, 0.0, velocity.z);
        // Медленнее порога лучи не нужны: перемахивания всё равно не будет.
        if !traversal::vault_speed_reached(
            &self.config.bind().tuning().abilities.mantle,
            flat.length(),
        ) {
            return None;
        }
        self.mantle_query(
            world,
            exclude,
            MantleQuery {
                feet: to_vec3(feet),
                eye: stand_eye(&self.config.bind().tuning(), feet),
                // Стойка стоя, как и у `find_mantle` выше: живая игра идёт через ядро.
                crouched: false,
                facing: flat,
                fall_speed: 0.0,
                carrying_body: false,
                trigger: MantleTrigger::Vault {
                    speed: flat.length(),
                },
            },
        )
    }

    /// Помещается ли тело игрока в стойке `crouching` со ступнями в `feet`.
    #[func]
    fn body_fits(
        &self,
        world: Gd<Node3D>,
        feet: Vector3,
        crouching: bool,
        exclude: Array<Rid>,
    ) -> bool {
        let tuning = self.config.bind().tuning();
        let Some(space) = GodotSpace::new(&world, self.geometry_mask, self.body_mask, exclude)
        else {
            return false;
        };
        let rules = rules(&tuning, crouching);
        let lifted = to_vec3(feet) + Vec3::Y * tuning.abilities.ledge.surface_skin;
        space.body_fits(lifted, rules.body)
    }

    /// Есть ли у ступней `feet` край для спуска в вис — за спиной или впереди по взгляду
    /// `facing`: для надписи обучения. Сам спуск решает ядро в шаге игрока.
    #[func]
    fn can_lower_to_hang(
        &self,
        world: Gd<Node3D>,
        feet: Vector3,
        facing: Vector3,
        exclude: Array<Rid>,
    ) -> bool {
        let tuning = self.config.bind().tuning();
        let Some(space) = GodotSpace::new(&world, self.geometry_mask, self.body_mask, exclude)
        else {
            return false;
        };
        let rules = rules(&tuning, false);
        traversal::lower_edge_near(&space, &rules, to_vec3(feet), to_vec3(facing))
    }

    /// Ступень перед игроком при движении `motion` (смещение за кадр). Возвращает, на сколько
    /// поднять тело перед `move_and_slide()`; 0 — ступени нет.
    #[func]
    fn plan_step_up(
        &self,
        world: Gd<Node3D>,
        feet: Vector3,
        motion: Vector3,
        crouching: bool,
        exclude: Array<Rid>,
    ) -> f32 {
        let tuning = self.config.bind().tuning();
        let Some(space) = GodotSpace::new(&world, self.geometry_mask, self.body_mask, exclude)
        else {
            return 0.0;
        };
        let rules = rules(&tuning, crouching);
        traversal::plan_step_up(
            &space,
            &rules,
            &tuning.player.steps,
            to_vec3(feet),
            to_vec3(motion),
        )
        .map_or(0.0, |step| step.lift)
    }

    /// Ступень перед охранником при движении `motion` (смещение за кадр): на сколько поднять тело
    /// перед `move_and_slide()`; 0 — ступени нет. `radius` и `height` — капсула тела охранника.
    /// Высота — любой перепад, который связывает навмеш охраны (`world::agent_steps`).
    #[func]
    fn plan_agent_step_up(
        &self,
        world: Gd<Node3D>,
        feet: Vector3,
        motion: Vector3,
        radius: f32,
        height: f32,
        exclude: Array<Rid>,
    ) -> f32 {
        let tuning = self.config.bind().tuning();
        let Some(space) = GodotSpace::new(&world, self.geometry_mask, self.body_mask, exclude)
        else {
            return 0.0;
        };
        agent_steps::plan_agent_step_up(
            &space,
            &tuning,
            BodyShape { radius, height },
            to_vec3(feet),
            to_vec3(motion),
        )
        .map_or(0.0, |step| step.lift)
    }

    /// Спуск со ступени после `move_and_slide()` при движении `motion` (смещение за кадр): на сколько
    /// опустить тело; 0 — это обрыв или
    /// тело и так на полу.
    #[func]
    fn plan_step_down(
        &self,
        world: Gd<Node3D>,
        feet: Vector3,
        motion: Vector3,
        crouching: bool,
        exclude: Array<Rid>,
    ) -> f32 {
        let tuning = self.config.bind().tuning();
        let Some(space) = GodotSpace::new(&world, self.geometry_mask, self.body_mask, exclude)
        else {
            return 0.0;
        };
        let rules = rules(&tuning, crouching);
        traversal::plan_step_down(
            &space,
            &rules,
            &tuning.player.steps,
            to_vec3(feet),
            to_vec3(motion),
        )
        .unwrap_or(0.0)
    }

    /// Точка пути подъёма на уступ при прогрессе `progress` (0..1): вверх, затем вперёд.
    #[func]
    fn mantle_point(&self, start: Vector3, top_feet: Vector3, progress: f32) -> Vector3 {
        let tuning = self.config.bind().tuning();
        to_vector3(traversal::mantle_point(
            to_vec3(start),
            to_vec3(top_feet),
            &tuning.abilities.mantle,
            progress,
        ))
    }

    /// Скорость после подъёма на уступ: часть скорости `entry_speed`, с которой игрок шёл к уступу.
    /// `kind` — тип подъёма (`MANTLE_*`): после низкого скорость сохраняется целиком.
    #[func]
    fn mantle_exit_velocity(
        &self,
        start: Vector3,
        top_feet: Vector3,
        entry_speed: f32,
        kind: i64,
    ) -> Vector3 {
        let tuning = self.config.bind().tuning();
        let Some(kind) = MantleKind::from_code(kind) else {
            godot_error!("mantle_exit_velocity: неизвестный тип подъёма {kind}");
            return Vector3::ZERO;
        };
        to_vector3(traversal::mantle_exit_velocity(
            to_vec3(start),
            to_vec3(top_feet),
            &tuning.abilities.mantle,
            entry_speed,
            kind,
        ))
    }

    /// Точка пути телепорта при прогрессе `progress` (0..1): рывок с мягким прибытием.
    #[func]
    fn blink_point(&self, from: Vector3, to: Vector3, progress: f32) -> Vector3 {
        let tuning = self.config.bind().tuning();
        to_vector3(traversal::blink_point(
            to_vec3(from),
            to_vec3(to),
            &tuning.abilities.blink,
            progress,
        ))
    }
}

impl TraversalSolver {
    fn mantle_query(
        &self,
        world: Gd<Node3D>,
        exclude: Array<Rid>,
        query: MantleQuery,
    ) -> Option<Gd<LedgeView>> {
        let tuning = self.config.bind().tuning();
        let space = GodotSpace::new(&world, self.geometry_mask, self.body_mask, exclude)?;
        let rules = rules(&tuning, false);
        traversal::find_mantle(&space, &rules, &query).map(|p| LedgeView::from_plan(&p))
    }
}

pub(crate) fn rules(tuning: &stealth_core::GameTuning, crouching: bool) -> TraversalRules<'_> {
    traversal::player_rules(tuning, crouching)
}

/// Глаза стоя над ступнями `feet`: забирание из GDScript (тесты стендов) идёт из стойки; в шаге игрока
/// глаза в текущей стойке берёт ядро.
fn stand_eye(tuning: &stealth_core::GameTuning, feet: Vector3) -> Vec3 {
    to_vec3(feet) + Vec3::Y * tuning.player.body.stand_eye_height
}

/// Реализация запросов ядра через `PhysicsDirectSpaceState3D`. Тело игрока проверяется цилиндром —
/// той же формой, что у него в сцене.
pub(crate) struct GodotSpace {
    space: Gd<PhysicsDirectSpaceState3D>,
    ray: Gd<PhysicsRayQueryParameters3D>,
    shape_query: Gd<PhysicsShapeQueryParameters3D>,
    /// Тело игрока — цилиндр, как его форма столкновений в сцене.
    body_shape: Gd<CylinderShape3D>,
    geometry_mask: u32,
    body_mask: u32,
    /// Слои, перекрывающие зрение (`LineChannel::Vision`).
    vision_mask: u32,
    /// Слои, глушащие звук (`LineChannel::Hearing`).
    hearing_mask: u32,
}

impl GodotSpace {
    /// Пространство для перемещений: каналы прямой видимости перекрывает та же геометрия.
    pub(crate) fn new(
        world: &Gd<Node3D>,
        geometry_mask: u32,
        body_mask: u32,
        exclude: Array<Rid>,
    ) -> Option<Self> {
        let space = world.get_world_3d()?.get_direct_space_state()?;
        Some(Self::from_space(space, geometry_mask, body_mask, exclude))
    }

    /// Пространство для восприятия: только `line_blocked`, по маскам каналов, без исключений —
    /// те же лучи, что пускал `StealthDirector`. Перемещения через него не считают.
    pub(crate) fn for_lines(
        space: Gd<PhysicsDirectSpaceState3D>,
        vision_mask: u32,
        hearing_mask: u32,
    ) -> Self {
        Self {
            vision_mask,
            hearing_mask,
            ..Self::from_space(space, 0, 0, Array::new())
        }
    }

    fn from_space(
        space: Gd<PhysicsDirectSpaceState3D>,
        geometry_mask: u32,
        body_mask: u32,
        exclude: Array<Rid>,
    ) -> Self {
        let mut ray = PhysicsRayQueryParameters3D::new_gd();
        ray.set_exclude(&exclude);
        let mut shape_query = PhysicsShapeQueryParameters3D::new_gd();
        shape_query.set_exclude(&exclude);
        let body_shape = CylinderShape3D::new_gd();
        shape_query.set_shape(&body_shape);
        Self {
            space,
            ray,
            shape_query,
            body_shape,
            geometry_mask,
            body_mask,
            vision_mask: geometry_mask,
            hearing_mask: geometry_mask,
        }
    }

    fn intersect(&self, from: Vec3, to: Vec3, mask: u32) -> VarDictionary {
        let mut ray = self.ray.clone();
        ray.set_from(to_vector3(from));
        ray.set_to(to_vector3(to));
        ray.set_collision_mask(mask);
        self.space.clone().intersect_ray(&ray)
    }
}

impl SpatialQuery for GodotSpace {
    fn cast_ray(&self, from: Vec3, to: Vec3) -> Option<RayHit> {
        let hit = self.intersect(from, to, self.geometry_mask);
        let point = hit.get("position")?.try_to::<Vector3>().ok()?;
        let normal = hit.get("normal")?.try_to::<Vector3>().ok()?;
        Some(RayHit {
            point: to_vec3(point),
            normal: to_vec3(normal),
        })
    }

    fn body_fits(&self, feet: Vec3, body: BodyShape) -> bool {
        let mut shape = self.body_shape.clone();
        shape.set_radius(body.radius);
        shape.set_height(body.height);
        let mut query = self.shape_query.clone();
        let center = feet + Vec3::Y * (body.height * 0.5);
        query.set_transform(Transform3D::new(Basis::IDENTITY, to_vector3(center)));
        query.set_collision_mask(self.body_mask);
        self.space
            .clone()
            .intersect_shape_ex(&query)
            .max_results(1)
            .done()
            .is_empty()
    }

    fn line_blocked(&self, from: Vec3, to: Vec3, channel: LineChannel) -> bool {
        let mask = match channel {
            LineChannel::Vision => self.vision_mask,
            LineChannel::Hearing => self.hearing_mask,
        };
        !self.intersect(from, to, mask).is_empty()
    }
}
