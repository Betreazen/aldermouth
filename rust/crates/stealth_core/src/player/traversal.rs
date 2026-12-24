//! Перемещение по геометрии: телепорт, уступы, вис, забирание и ступени.
//!
//! Ядро не знает о физическом движке: мир скрыт за трейтом [`SpatialQuery`]. В игре его реализует
//! слой Godot (лучи и проверки капсулой), в тестах — простая сцена из коробок.
//!
//! Правила телепорта:
//! - **Подъём есть только туда, где можно встать или повиснуть.** При попадании прицела в стену:
//!   если верх уступа не выше `climb_allowance` над точкой попадания и путь укладывается в дальность —
//!   игрок оказывается **на уступе**; иначе, если край досягаем руками (`hang_reach`), — **повисает**.
//! - **Прибытие в воздух не поднимает выше прыжка.** Промах в небо, потолок или стена без уступа дают
//!   «прибытие в воздух»: в точку прицела ставятся *глаза*, ступни не выше старта на `max_air_rise`.
//!   При прицеле вверх луч укорачивается так, чтобы подъём не превысил `max_air_rise`, поэтому почти
//!   вертикальный прицел даёт «телепорт невозможен».
//! - **Доводка к полу.** Под точкой прибытия в воздухе ищется пол на `air_ground_probe`: игрок встаёт
//!   на него. Иначе он падает, а метка рисуется в точке падения.
//! - **Магнит уступа.** Если основной прицел ушёл в воздух, лучи чуть ниже прицела
//!   (`ledge_magnet_angles_deg`) ищут край, на который можно встать или повиснуть.
//! - **Предел подъёма.** Ступни после рывка не выше старта на `max_rise`: если встать на уступ
//!   слишком высоко, игрок повисает на его краю (если вис укладывается в предел), иначе рывка нет.
//! - **Низкая точка.** Если в точке прибытия помещается только присевшее тело (проём не ниже
//!   роста в приседе + `mantle.clearance` и не уже тела + `mantle.opening_width_margin`), игрок
//!   прибывает в приседе.
//!
//! Забирание (`find_mantle`) — три типа по высоте края: низкий «шаг вверх» (он же
//! перемахивание на бегу), средний и высокий. В низкий проём забираются только нарочно и
//! медленнее; с телом на плечах забираться нельзя; в падении край ловится только при умеренной
//! скорости падения.
//!
//! Ступени (`plan_step_up`) — алгоритм majikayogames/SimpleFPSController (CC0) и mrezai/GodotStairs
//! (MIT) на примитивах [`SpatialQuery`], с требованием глубины площадки, как у `CharacterAutostep`
//! в rapier (Apache-2.0).

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::GameTuning;
use crate::config::{BlinkTuning, LedgeTuning, MantleTuning, StepTuning};

mod edge;

/// Попадание луча.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    pub point: Vec3,
    pub normal: Vec3,
}

/// Размеры капсулы тела.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyShape {
    pub radius: f32,
    pub height: f32,
}

/// Канал прямой видимости: у каждого свой набор слоёв, которые его перекрывают.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineChannel {
    /// Зрение охраны: от глаза к точке цели.
    Vision,
    /// Глушение звука: от шума к уху.
    Hearing,
}

/// Запросы к геометрии мира. Реализуются движком.
pub trait SpatialQuery {
    /// Первое попадание луча от `from` к `to`. Поверхности, внутри которых начинается луч, не считаются.
    fn cast_ray(&self, from: Vec3, to: Vec3) -> Option<RayHit>;

    /// Помещается ли капсула тела, стоящая ступнями в точке `feet`, не пересекая геометрию.
    fn body_fits(&self, feet: Vec3, body: BodyShape) -> bool;

    /// Перекрыт ли отрезок `from` → `to` для канала `channel`. Направление важно: поверхности,
    /// внутри которых начинается луч, не считаются.
    fn line_blocked(&self, from: Vec3, to: Vec3, channel: LineChannel) -> bool;
}

/// Найденный уступ.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ledge {
    /// Точка на краю уступа (верхняя кромка стены).
    pub edge: Vec3,
    /// Где встанет игрок, поднявшись на уступ.
    pub top_feet: Vec3,
    /// Горизонтальная нормаль стены, смотрит от стены к игроку.
    pub wall_normal: Vec3,
    /// Над краем место только для присевшего тела (низкий проём).
    pub crouch_only: bool,
}

/// Тип подъёма на уступ по высоте края над ступнями.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum MantleKind {
    /// «Шаг вверх»; он же перемахивание на бегу.
    Low,
    Mid,
    High,
}

impl MantleKind {
    /// Числовой код для Godot. Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Low => 0,
            Self::Mid => 1,
            Self::High => 2,
        }
    }

    /// Тип по коду из Godot; `None` — неизвестный код.
    pub const fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Low),
            1 => Some(Self::Mid),
            2 => Some(Self::High),
            _ => None,
        }
    }

    /// Подъём из виса — всегда высокий: тело поднимается на всю длину рук (и теряет скорость как
    /// высокий подъём).
    pub const FROM_HANG: Self = Self::High;

    /// Тип по высоте края `rise` над ступнями.
    pub fn of(mantle: &MantleTuning, rise: f32) -> Self {
        if rise <= mantle.low_max_height {
            Self::Low
        } else if rise <= mantle.mid_max_height {
            Self::Mid
        } else {
            Self::High
        }
    }

    /// Длительность подъёма этого типа; в низкий проём — в `low_opening_duration_scale` раз дольше.
    pub fn duration(self, mantle: &MantleTuning, crouch_only: bool) -> f32 {
        let base = match self {
            Self::Low => mantle.low_duration,
            Self::Mid => mantle.mid_duration,
            Self::High => mantle.high_duration,
        };
        base * opening_scale(mantle, crouch_only)
    }

    /// Доля скорости подхода, остающаяся после подъёма.
    pub fn carry_momentum(self, mantle: &MantleTuning) -> f32 {
        match self {
            Self::Low => mantle.low_carry_momentum,
            Self::Mid | Self::High => mantle.carry_momentum,
        }
    }
}

/// Длительность подъёма из виса; в низкий проём — дольше в `low_opening_duration_scale` раз.
pub fn hang_mantle_duration(mantle: &MantleTuning, crouch_only: bool) -> f32 {
    mantle.from_hang_duration * opening_scale(mantle, crouch_only)
}

fn opening_scale(mantle: &MantleTuning, crouch_only: bool) -> f32 {
    if crouch_only {
        mantle.low_opening_duration_scale
    } else {
        1.0
    }
}

/// Что запустило забирание.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MantleTrigger {
    /// Нажатие (прыжок у края или удержание прыжка в полёте).
    Deliberate,
    /// Перемахивание само, без нажатия, на горизонтальной скорости `speed`.
    Vault { speed: f32 },
}

/// Запрос забирания перед игроком.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MantleQuery {
    pub feet: Vec3,
    /// Глаза в момент зацепа — с прыжком и приседом: кромку должно быть видно отсюда.
    pub eye: Vec3,
    /// Тело присевшее (стойка мотора в момент зацепа): от неё рост, над которым руки.
    pub crouched: bool,
    /// Куда тянуться (взгляд или, для перемахивания, направление бега).
    pub facing: Vec3,
    /// Скорость падения, м/с (0 — на земле или летит вверх).
    pub fall_speed: f32,
    /// Несёт тело на плечах: забираться нельзя. Переноса тел пока нет — флаг ждёт его.
    pub carrying_body: bool,
    pub trigger: MantleTrigger,
}

impl MantleQuery {
    /// Высота рук в момент зацепа — над макушкой (уточнение): ступни плюс рост в стойке
    /// `crouched`.
    fn hands(&self, rules: &TraversalRules<'_>) -> f32 {
        let height = if self.crouched {
            rules.crouch_height
        } else {
            rules.body.height
        };
        self.feet.y + height
    }
}

/// Найденное забирание.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MantlePlan {
    pub ledge: Ledge,
    pub kind: MantleKind,
    /// Длительность подъёма, с.
    pub duration: f32,
}

/// Можно ли подтянуться из виса со ступнями `feet` на уступ `ledge`: путь тела от рук
/// (над макушкой тела в полный рост — в висе тело не присевшее) вверх и через кромку свободен. Вис и
/// подъём проверяются отдельно: под закрытой кромкой герой висит, но не поднимается.
pub fn hang_climb_is_clear(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    feet: Vec3,
    ledge: &Ledge,
) -> bool {
    edge::rise_is_clear(world, rules, feet, feet.y + rules.body.height, ledge)
}

/// Подъём на уступ, на котором игрок висит (после рывка): всегда [`MantleKind::FROM_HANG`] с
/// длительностью подъёма из виса ([`hang_mantle_duration`]).
pub fn hang_mantle_plan(mantle: &MantleTuning, ledge: Ledge) -> MantlePlan {
    MantlePlan {
        ledge,
        kind: MantleKind::FROM_HANG,
        duration: hang_mantle_duration(mantle, ledge.crouch_only),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlinkOutcome {
    /// Встаёт на поверхность.
    Stand,
    /// Повисает на краю уступа.
    Hang,
    /// Появляется в воздухе и падает.
    Fall,
}

impl BlinkOutcome {
    /// Числовой код для Godot. Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Stand => 0,
            Self::Hang => 1,
            Self::Fall => 2,
        }
    }
}

/// План телепорта: куда и в каком состоянии окажется игрок.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BlinkPlan {
    pub outcome: BlinkOutcome,
    /// Куда встанут ступни.
    pub feet: Vec3,
    /// Где рисовать метку прицела. Для падения — точка, куда игрок упадёт.
    pub marker: Vec3,
    /// Уступ, если исход — вис.
    pub ledge: Option<Ledge>,
    /// Для падения — высота падения до точки под ступнями (или `fall_preview_distance`, если пол не
    /// найден); иначе 0.
    pub fall_height: f32,
    /// Скорость после прибытия: рывок переходит в движение.
    pub exit_velocity: Vec3,
    /// В точке прибытия помещается только присевшее тело: прибытие в приседе.
    pub crouched: bool,
}

/// Настройки, нужные для перемещений, одним набором.
#[derive(Debug, Clone, Copy)]
pub struct TraversalRules<'a> {
    pub blink: &'a BlinkTuning,
    pub ledge: &'a LedgeTuning,
    pub mantle: &'a MantleTuning,
    /// Тело стоя (или в текущей стойке — для ступеней).
    pub body: BodyShape,
    /// Рост в приседе, м: из него выводится минимальный низкий проём.
    pub crouch_height: f32,
    /// Глаза над ступнями в приседе, м: спуск в вис начинается из приседа, кромку он видит отсюда
    pub crouch_eye_height: f32,
}

/// Правила перемещений для тела игрока в стойке `crouching` (телепорт и уступы — стоя, ступени —
/// в текущей стойке).
pub fn player_rules(tuning: &GameTuning, crouching: bool) -> TraversalRules<'_> {
    let body = &tuning.player.body;
    TraversalRules {
        blink: &tuning.abilities.blink,
        ledge: &tuning.abilities.ledge,
        mantle: &tuning.abilities.mantle,
        body: BodyShape {
            radius: body.radius,
            height: body.height(crouching),
        },
        crouch_height: body.crouch_height,
        crouch_eye_height: body.crouch_eye_height,
    }
}

impl TraversalRules<'_> {
    /// Наименьший проём для присевшего тела: высота — рост в приседе + `mantle.clearance`,
    /// ширина — диаметр тела + `mantle.opening_width_margin`.
    pub fn opening_body(&self) -> BodyShape {
        BodyShape {
            radius: self.body.radius + self.mantle.opening_width_margin * 0.5,
            height: self.crouch_height + self.mantle.clearance,
        }
    }
}

/// Как помещается тело со ступнями в `feet`: `Some(false)` — стоя, `Some(true)` — только в приседе
/// (в проёме не меньше [`TraversalRules::opening_body`]), `None` — никак.
fn stance_at(world: &impl SpatialQuery, rules: &TraversalRules<'_>, feet: Vec3) -> Option<bool> {
    let lifted = lift(feet, rules.ledge);
    // Проём ровно наименьшей ширины должен подходить: касание косяков — не пересечение, поэтому по
    // ширине допускается один зазор `surface_skin` (по высоте его даёт подъём ступней `lift`).
    let opening = rules.opening_body();
    let touching = BodyShape {
        radius: opening.radius - rules.ledge.surface_skin * 0.5,
        ..opening
    };
    if world.body_fits(lifted, rules.body) {
        Some(false)
    } else if world.body_fits(lifted, touching) {
        Some(true)
    } else {
        None
    }
}

/// Ищет уступ над точкой попадания в стену. `search_height` — как высоко над точкой искать верх.
///
/// Это единственное определение края для забирания, виса, спуска в вис и магнита телепорта:
/// сверху пол (`floor_min_normal_y`), над ним место хотя бы для приседа, под кромкой — торец
/// того же предмета (грань на `surface_skin` ниже верха). Высота торца не важна: плита балкона
/// 0,2 м — такой же край, как стена до земли. Остальные функции только находят торец, в который
/// упереть этот поиск.
pub fn find_ledge(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    wall_hit: &RayHit,
    search_height: f32,
) -> Option<Ledge> {
    let ledge = rules.ledge;
    let wall_normal = horizontal(wall_hit.normal).try_normalize()?;
    if wall_hit.normal.y.abs() >= ledge.floor_min_normal_y {
        return None; // это пол или потолок, а не стена
    }

    // Колонка сразу за лицевой гранью стены: луч сверху вниз находит верх уступа.
    let inside = wall_hit.point - wall_normal * ledge.inset;
    let from = inside + Vec3::Y * search_height;
    let to = inside - Vec3::Y * ledge.surface_skin;
    let top = world.cast_ray(from, to)?;
    if top.normal.y < ledge.floor_min_normal_y || top.point.y <= wall_hit.point.y {
        return None;
    }

    // Верх должен продолжать ту же стену. Иначе за тонким забором найдётся пол повыше, и игрок
    // «пройдёт» сквозь забор. Луч снаружи чуть ниже верха обязан упереться в стену до колонки.
    let below_top = top.point.y - ledge.surface_skin;
    let outside =
        Vec3::new(wall_hit.point.x, below_top, wall_hit.point.z) + wall_normal * ledge.surface_skin;
    let probe_end = outside - wall_normal * (ledge.inset + ledge.surface_skin);
    let continuous = world.cast_ray(outside, probe_end).is_some_and(|face| {
        face.normal.y.abs() < ledge.floor_min_normal_y
            && face.point.distance(outside) <= ledge.surface_skin + ledge.face_tolerance
    });
    if !continuous {
        return None;
    }

    let top_feet = Vec3::new(inside.x, top.point.y, inside.z);
    let crouch_only = stance_at(world, rules, top_feet)?;
    Some(Ledge {
        edge: Vec3::new(wall_hit.point.x, top.point.y, wall_hit.point.z),
        top_feet,
        wall_normal,
        crouch_only,
    })
}

/// Как найдено место прибытия. Магнит уступа подменяет только прибытие в воздух.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Via {
    Floor,
    Ledge,
    Air,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Arrival {
    plan: BlinkPlan,
    via: Via,
}

/// Откуда и куда целится игрок.
#[derive(Debug, Clone, Copy)]
struct Aim {
    feet: Vec3,
    eye: Vec3,
    dir: Vec3,
}

impl Aim {
    /// Глаза относительно ступней: учитывает присед.
    fn eye_offset(&self) -> Vec3 {
        self.eye - self.feet
    }
}

/// Планирует телепорт из положения `feet` по прицелу от глаз `eye` в направлении `aim`.
/// `None` — телепорт невозможен (слишком близко или некуда встать).
pub fn plan_blink(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    feet: Vec3,
    eye: Vec3,
    aim: Vec3,
) -> Option<BlinkPlan> {
    let aim = Aim {
        feet,
        eye,
        dir: aim.try_normalize()?,
    };
    let fits_rules = |a: &Arrival| {
        a.plan.feet.distance(feet) >= rules.blink.min_range
            && a.plan.feet.y - feet.y <= rules.blink.max_rise
    };
    let primary = cast_blink(world, rules, &aim, aim.dir).filter(fits_rules);
    let arrival = match primary {
        Some(a) if a.via != Via::Air => Some(a),
        _ => ledge_magnet(world, rules, &aim)
            .filter(fits_rules)
            .or(primary),
    };
    arrival.map(|a| with_exit_velocity(rules, feet, a.plan))
}

/// Луч прицела в направлении `dir` и исход в точке попадания.
fn cast_blink(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    aim: &Aim,
    dir: Vec3,
) -> Option<Arrival> {
    let floor_y = rules.ledge.floor_min_normal_y;
    let end = aim.eye + dir * rules.blink.max_range;
    match world.cast_ray(aim.eye, end) {
        None => air_arrival(world, rules, aim, dir, end),
        Some(hit) if hit.normal.y >= floor_y => settle_on_floor(world, rules, aim, dir, hit.point),
        // Потолок: глаза чуть отступают от поверхности, дальше — как прибытие в воздух.
        Some(hit) if hit.normal.y <= -floor_y => {
            let eye_point = hit.point - dir * rules.ledge.surface_skin;
            air_arrival(world, rules, aim, dir, eye_point)
        }
        Some(hit) => plan_wall(world, rules, aim, dir, &hit),
    }
}

/// Прицел ушёл в воздух: лучи чуть ниже прицела ищут уступ (встать или повиснуть). Если лучи прошли
/// под тонкой плитой, не задев торец, её край ищется сверху ([`edge::magnet_from_above`]).
fn ledge_magnet(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    aim: &Aim,
) -> Option<Arrival> {
    let right = aim.dir.cross(Vec3::Y).try_normalize()?;
    rules
        .blink
        .ledge_magnet_angles_deg
        .iter()
        .find_map(|angle| {
            let lowered = Quat::from_axis_angle(right, -angle.to_radians()) * aim.dir;
            cast_blink(world, rules, aim, lowered).filter(|a| a.via == Via::Ledge)
        })
        .or_else(|| edge::magnet_from_above(world, rules, aim, right))
}

fn plan_wall(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    aim: &Aim,
    dir: Vec3,
    hit: &RayHit,
) -> Option<Arrival> {
    let at_wall = in_front_of(rules, hit)?;
    // Кромка, заслонённая от глаз (из-под плиты, сквозь тонкую стенку за ней), не берётся.
    find_ledge(world, rules, hit, rules.ledge.search_height)
        .filter(|ledge| edge::edge_in_view(world, rules, aim.eye, ledge))
        .and_then(|ledge| ledge_arrival(world, rules, aim, hit, ledge))
        .or_else(|| air_arrival(world, rules, aim, dir, at_wall))
}

/// Точка перед гранью `hit`, где помещается тело: на радиус тела и `surface_skin` от неё.
fn in_front_of(rules: &TraversalRules<'_>, hit: &RayHit) -> Option<Vec3> {
    let normal = horizontal(hit.normal).try_normalize()?;
    Some(hit.point + normal * (rules.body.radius + rules.ledge.surface_skin))
}

/// Прибытие на уступ `ledge`, найденный по попаданию `hit` в его торец: встать, если верх не выше
/// попадания на `climb_allowance`, в дальности и в пределе подъёма; иначе повиснуть, если край
/// досягаем руками (`hang_reach`), в пределе подъёма и тело в висе помещается ([`edge::hang_feet`]).
/// Подъём из виса проверяется отдельно, при подтягивании. `None` — ни то, ни другое.
fn ledge_arrival(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    aim: &Aim,
    hit: &RayHit,
    ledge: Ledge,
) -> Option<Arrival> {
    let ledge_rules = rules.ledge;
    let at_wall = in_front_of(rules, hit)?;
    let within_rise = |feet: Vec3| feet.y - aim.feet.y <= rules.blink.max_rise;

    let rise = ledge.top_feet.y - hit.point.y;
    let travel = ledge.top_feet.distance(aim.feet);
    if rise <= rules.blink.climb_allowance
        && travel <= rules.blink.max_range
        && within_rise(ledge.top_feet)
    {
        return Some(Arrival {
            plan: stand(ledge.top_feet, ledge.crouch_only),
            via: Via::Ledge,
        });
    }
    // Встать не дотянулся (дальность, высота над прицелом или предел подъёма) — повиснуть.
    // Высота и предел подъёма от отступа виса не зависят — сначала дешёвые проверки.
    if ledge.edge.y - at_wall.y > ledge_rules.hang_reach
        || !within_rise(hang_position(rules, &ledge))
    {
        return None;
    }
    // Вис с подъёмом, если есть (отступ обходит выступ у рук); иначе — вис без подъёма.
    let hang_feet = edge::hang_feet(world, rules, &ledge, edge::HangNeed::PreferClimb)?;
    Some(Arrival {
        plan: BlinkPlan {
            outcome: BlinkOutcome::Hang,
            feet: hang_feet,
            marker: ledge.edge,
            ledge: Some(ledge),
            fall_height: 0.0,
            exit_velocity: Vec3::ZERO,
            crouched: false,
        },
        via: Via::Ledge,
    })
}

/// Где окажутся ступни игрока, висящего на уступе у самой стены (за выступом под кромкой — дальше).
pub fn hang_position(rules: &TraversalRules<'_>, ledge: &Ledge) -> Vec3 {
    let offset = ledge.wall_normal * (rules.body.radius + rules.ledge.surface_skin);
    Vec3::new(
        ledge.edge.x,
        ledge.edge.y - rules.ledge.hang_drop,
        ledge.edge.z,
    ) + offset
}

/// Вис, в который герой спускается с края: тот же уступ, что у зацепа.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HangPlan {
    pub ledge: Ledge,
    /// Ступни в висе (у стены или за выступом под кромкой, `edge::hang_feet`).
    pub feet: Vec3,
}

/// Спуск с края в вис: край за спиной (`back` — направление «назад» по горизонтали) не
/// дальше `ledge.lower_max_edge_distance` от ступней `feet`, под краем — грань для виса, в висе
/// помещается тело, и из виса можно подняться обратно (вис без возврата над высотой — ловушка).
/// Проверки — те же, что у зацепа ([`find_ledge`], вис `edge::hang_feet`), плюс подъём.
///
/// Торец ищется лучом снаружи к герою чуть ниже ступней (`2·surface_skin`: ступни физического тела
/// могут быть на `surface_skin` выше или ниже пола), поэтому тонкая плита и навес — тоже края.
/// Край впереди луч не находит — он начинается внутри крыши. Ступенька — не край: под кромкой
/// свободно меньше `hang_drop`, и тело в висе не помещается.
pub fn plan_lower_to_hang(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    feet: Vec3,
    back: Vec3,
) -> Option<HangPlan> {
    let ledge_rules = rules.ledge;
    let skin = ledge_rules.surface_skin;
    let back = horizontal(back).try_normalize()?;
    let probe = feet - Vec3::Y * (2.0 * skin);
    let outside = probe + back * (ledge_rules.lower_max_edge_distance + skin);
    // До задней кромки тела: герой может стоять, нависая над краем.
    let face = world.cast_ray(outside, probe - back * rules.body.radius)?;
    // Верх — пол под ступнями: над торцом не выше `4·surface_skin`.
    let ledge = find_ledge(world, rules, &face, 4.0 * skin)?;
    // Кромку видно из глаз присевшего героя.
    let eye = feet + Vec3::Y * rules.crouch_eye_height;
    if !edge::edge_in_view(world, rules, eye, &ledge) {
        return None;
    }
    // Путь — через край: на самом краю помещается хотя бы присевшее тело (перила, парапет и
    // низкий навес над краем не пускают), в висе — тело целиком и подъём обратно свободен
    // (`edge::hang_feet`).
    stance_at(world, rules, ledge.edge)?;
    let hang = edge::hang_feet(world, rules, &ledge, edge::HangNeed::Climb)?;
    Some(HangPlan { ledge, feet: hang })
}

/// Есть ли у ступней `feet` край для спуска в вис — за спиной или впереди по взгляду `facing`
/// (надпись обучения: стоя лицом к краю, герою остаётся развернуться).
pub fn lower_edge_near(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    feet: Vec3,
    facing: Vec3,
) -> bool {
    [-facing, facing]
        .into_iter()
        .any(|back| plan_lower_to_hang(world, rules, feet, back).is_some())
}

/// Ступни на пути спуска в вис: подъём на уступ ([`mantle_point`]) наоборот — шаг назад за край с
/// запасом `clearance`, затем вниз в вис.
pub fn lower_point(start: Vec3, hang: Vec3, mantle: &MantleTuning, progress: f32) -> Vec3 {
    mantle_point(hang, start, mantle, 1.0 - progress.clamp(0.0, 1.0))
}

/// Прицел попал в пол: встать на него (отступая к глазам, если тело не помещается).
fn settle_on_floor(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    aim: &Aim,
    dir: Vec3,
    point: Vec3,
) -> Option<Arrival> {
    let (spot, _) = fit_or_back_off(world, rules, point, aim.eye)?;
    match floor_below(world, rules, spot, rules.blink.ground_snap_distance) {
        Some((floor, crouched)) => Some(Arrival {
            plan: stand(floor, crouched),
            via: Via::Floor,
        }),
        None => air_arrival(world, rules, aim, dir, spot + aim.eye_offset()),
    }
}

/// Прибытие в воздух: глаза — в точке прицела `eye_point`, ступни не выше старта на `max_air_rise`.
/// Под точкой ищется пол на `air_ground_probe`; если его нет, игрок падает.
fn air_arrival(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    aim: &Aim,
    dir: Vec3,
    eye_point: Vec3,
) -> Option<Arrival> {
    let b = rules.blink;
    // При прицеле вверх луч укорачивается: глаза поднимаются не выше чем на max_air_rise.
    let distance = aim.eye.distance(eye_point);
    let eye_point = if dir.y > 0.0 && distance * dir.y > b.max_air_rise {
        aim.eye + dir * (b.max_air_rise / dir.y)
    } else {
        eye_point
    };
    let eye_offset = aim.eye_offset();
    let mut target = eye_point - eye_offset;
    target.y = target.y.min(aim.feet.y + b.max_air_rise);

    // Пол ищется лучом от глаз: глаза в свободном пространстве, а ступни прицела в пол могут
    // оказаться под ним.
    let eyes = target + eye_offset;
    let floor = world
        .cast_ray(eyes, target - Vec3::Y * b.air_ground_probe)
        .filter(|g| g.normal.y >= rules.ledge.floor_min_normal_y)
        .and_then(|g| stance_at(world, rules, g.point).map(|crouched| (g.point, crouched)));
    if let Some((floor, crouched)) = floor {
        return Some(Arrival {
            plan: stand(floor, crouched),
            via: Via::Air,
        });
    }

    // Отступ к стартовым ступням: обе точки не выше потолка подъёма, значит и любая между ними.
    let (spot, crouched) = fit_or_back_off(world, rules, target, aim.feet)?;
    let landing = world
        .cast_ray(
            lift(spot, rules.ledge),
            spot - Vec3::Y * b.fall_preview_distance,
        )
        .map(|g| g.point);
    let marker = landing.unwrap_or(spot);
    Some(Arrival {
        plan: BlinkPlan {
            outcome: BlinkOutcome::Fall,
            feet: spot,
            marker,
            ledge: None,
            fall_height: landing.map_or(b.fall_preview_distance, |g| spot.y - g.y),
            exit_velocity: Vec3::ZERO,
            crouched,
        },
        via: Via::Air,
    })
}

/// Пол под `spot` не дальше `depth`, на котором помещается тело: (пол, только в приседе).
fn floor_below(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    spot: Vec3,
    depth: f32,
) -> Option<(Vec3, bool)> {
    world
        .cast_ray(lift(spot, rules.ledge), spot - Vec3::Y * depth)
        .filter(|g| g.normal.y >= rules.ledge.floor_min_normal_y)
        .and_then(|g| stance_at(world, rules, g.point).map(|crouched| (g.point, crouched)))
}

/// Ближайшая к `target` точка на отрезке к `toward`, где помещается тело: (точка, только в приседе).
/// В самой точке прицела низкий проём лучше отступа: игрок прибывает туда, куда целился, в приседе.
fn fit_or_back_off(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    target: Vec3,
    toward: Vec3,
) -> Option<(Vec3, bool)> {
    let back = (toward - target).normalize_or_zero();
    // Отступ не дальше `toward`: иначе кандидат окажется за спиной, возможно за стеной.
    let max_back = toward.distance(target);
    (0..=rules.blink.max_backoff_steps)
        .map(|i| (rules.blink.backoff_step * i as f32).min(max_back))
        .map(|offset| target + back * offset)
        .find_map(|candidate| stance_at(world, rules, candidate).map(|c| (candidate, c)))
}

fn stand(feet: Vec3, crouched: bool) -> BlinkPlan {
    BlinkPlan {
        outcome: BlinkOutcome::Stand,
        feet,
        marker: feet,
        ledge: None,
        fall_height: 0.0,
        exit_velocity: Vec3::ZERO,
        crouched,
    }
}

/// После прибытия на ногах или в падении игрок сохраняет `exit_speed` по направлению рывка.
fn with_exit_velocity(rules: &TraversalRules<'_>, from: Vec3, plan: BlinkPlan) -> BlinkPlan {
    let exit_velocity = match plan.outcome {
        BlinkOutcome::Hang => Vec3::ZERO,
        BlinkOutcome::Stand | BlinkOutcome::Fall => {
            horizontal(plan.feet - from).normalize_or_zero() * rules.blink.exit_speed
        }
    };
    BlinkPlan {
        exit_velocity,
        ..plan
    }
}

/// Позиция ступней на пути телепорта: ease-out `1 − (1 − t)^p` — рывок в начале, мягкое прибытие.
pub fn blink_point(from: Vec3, to: Vec3, blink: &BlinkTuning, progress: f32) -> Vec3 {
    from.lerp(to, ease_out(progress, blink.travel_ease_power))
}

/// Позиция ступней при подъёме на уступ: сначала вверх до кромки с запасом `clearance` (ease-out),
/// затем вперёд на уступ с опусканием на запас (smoothstep). «Подтянулся и шагнул».
pub fn mantle_point(start: Vec3, top: Vec3, mantle: &MantleTuning, progress: f32) -> Vec3 {
    let p = progress.clamp(0.0, 1.0);
    let peak = (top.y + mantle.clearance).max(start.y);
    if p < mantle.rise_fraction {
        let s = ease_out(p / mantle.rise_fraction, mantle.rise_ease_power);
        return Vec3::new(start.x, lerp(start.y, peak, s), start.z);
    }
    let s = smoothstep((p - mantle.rise_fraction) / (1.0 - mantle.rise_fraction));
    Vec3::new(
        lerp(start.x, top.x, s),
        lerp(peak, top.y, s),
        lerp(start.z, top.z, s),
    )
}

/// Скорость после подъёма на уступ: доля скорости `entry_speed`, с которой игрок шёл (у низкого
/// подъёма — `low_carry_momentum`, у остальных — `carry_momentum`), по направлению на уступ.
pub fn mantle_exit_velocity(
    start: Vec3,
    top: Vec3,
    mantle: &MantleTuning,
    entry_speed: f32,
    kind: MantleKind,
) -> Vec3 {
    horizontal(top - start).normalize_or_zero() * entry_speed.max(0.0) * kind.carry_momentum(mantle)
}

/// Хватает ли горизонтальной скорости `speed` (м/с), чтобы перемахнуть без нажатия.
pub fn vault_speed_reached(mantle: &MantleTuning, speed: f32) -> bool {
    speed >= mantle.vault_min_speed
}

/// Ищет уступ для забирания перед игроком: ящик, подоконник, край крыши, окно.
///
/// Правила: с телом на плечах — нельзя; в падении быстрее `grab_fall_speed_max` — нельзя, быстрее
/// `grab_fall_speed_high` — только за края не ниже `grab_min_height_fast`; перемахивание на бегу —
/// только низкий тип, не медленнее `vault_min_speed` и не в низкий проём (туда — только нарочно).
pub fn find_mantle(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    query: &MantleQuery,
) -> Option<MantlePlan> {
    let mantle = rules.mantle;
    if query.carrying_body || query.fall_speed > mantle.grab_fall_speed_max {
        return None;
    }
    if let MantleTrigger::Vault { speed } = query.trigger
        && !vault_speed_reached(mantle, speed)
    {
        return None;
    }
    let forward = horizontal(query.facing).try_normalize()?;
    let from = query.feet + Vec3::Y * mantle.min_height.max(rules.ledge.surface_skin);
    let to = from + forward * (rules.body.radius + mantle.forward_reach);
    // Луч поиска верха начинается выше предела на `surface_skin`: поверхность, на которой луч
    // начинается, он не видит, а край ровно `max_height` подъёму доступен.
    let search_height = (mantle.max_height - mantle.min_height) + rules.ledge.surface_skin;
    let ledge = match world.cast_ray(from, to) {
        Some(wall) => find_ledge(world, rules, &wall, search_height)?,
        // Перед ступнями воздух: под тонкой плитой торец ищется от верха. Только так: если
        // луч упёрся в забор или стойку без края, сверху нашёлся бы пол за ними — а прежние отказы
        // у такой геометрии верны.
        None => edge::mantle_ledge_from_above(world, rules, query.feet, forward)?,
    };
    // Снизу не цепляемся, и кромку видно.
    if !edge::rise_is_clear(world, rules, query.feet, query.hands(rules), &ledge)
        || !edge::mantle_sees_edge(world, rules, query, &ledge)
    {
        return None;
    }
    let rise = ledge.top_feet.y - query.feet.y;
    if !(mantle.min_height..=mantle.max_height + mantle.height_tolerance).contains(&rise) {
        return None;
    }
    if query.fall_speed > mantle.grab_fall_speed_high && rise < mantle.grab_min_height_fast {
        return None;
    }
    let kind = MantleKind::of(mantle, rise);
    let vault = matches!(query.trigger, MantleTrigger::Vault { .. });
    if vault && (kind != MantleKind::Low || ledge.crouch_only) {
        return None;
    }
    Some(MantlePlan {
        ledge,
        kind,
        duration: kind.duration(mantle, ledge.crouch_only),
    })
}

/// Автоподъём на ступень: на сколько поднять тело перед движением.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepUp {
    /// Высота ступени над ступнями.
    pub rise: f32,
    /// На сколько поднять тело: высота ступени плюс зазор, чтобы капсула не цепляла кромку.
    pub lift: f32,
}

/// Ступень перед игроком при движении `horizontal_motion` (смещение за кадр). `None` — ступени нет:
/// ровный пол, рампа (с ней справляется движок), слишком высоко, мелкая площадка или нет места.
pub fn plan_step_up(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    steps: &StepTuning,
    feet: Vec3,
    horizontal_motion: Vec3,
) -> Option<StepUp> {
    let motion = horizontal(horizontal_motion);
    let dir = motion.try_normalize()?;
    let side = dir.cross(Vec3::Y).normalize();
    let spread = steps.side_probe * rules.body.radius;
    let rise = [0.0, spread, -spread]
        .into_iter()
        .filter_map(|offset| step_rise(world, rules, steps, feet, dir, side * offset))
        .reduce(f32::max)?;

    let lift = rise + rules.ledge.surface_skin;
    let raised = feet + Vec3::Y * lift;
    let room = world.body_fits(raised, rules.body) && world.body_fits(raised + motion, rules.body);
    room.then_some(StepUp { rise, lift })
}

/// Спуск со ступени: тело сошло с кромки и движок перестал считать его стоящим, а под центром тела
/// пол не глубже `snap_down`. Возвращает, на сколько опустить тело; `None` — это обрыв, а не ступень.
///
/// Встроенное прилипание к полу в Godot на кромке задевает край ступени, считает его стеной и
/// отпускает тело в падение, поэтому спуск решается здесь.
pub fn plan_step_down(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    steps: &StepTuning,
    feet: Vec3,
    horizontal_motion: Vec3,
) -> Option<f32> {
    let skin = rules.ledge.surface_skin;
    // Тело с плоским дном стоит на самой высокой опоре под собой. Ступень уже радиуса тела, поэтому
    // кроме центра проверяется точка позади по ходу движения — там ступень, с которой тело сошло.
    let behind =
        horizontal(horizontal_motion).normalize_or_zero() * (-steps.side_probe * rules.body.radius);
    let drop = [Vec3::ZERO, behind]
        .into_iter()
        .filter_map(|offset| {
            let at = feet + offset;
            world
                .cast_ray(at + Vec3::Y * skin, at - Vec3::Y * (steps.snap_down + skin))
                .filter(|hit| hit.normal.y >= rules.ledge.floor_min_normal_y)
                .map(|hit| feet.y - hit.point.y)
        })
        .filter(|drop| *drop > 2.0 * skin && *drop <= steps.snap_down)
        .reduce(f32::min)?;
    let landed = feet - Vec3::Y * drop;
    // Тело только что сошло с кромки и касается подступёнка: касание не считается помехой.
    let body = BodyShape {
        radius: rules.body.radius - skin,
        ..rules.body
    };
    world
        .body_fits(lift(landed, rules.ledge), body)
        .then_some(drop)
}

/// Высота ступени по одной пробе (центр или сбоку капсулы).
fn step_rise(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    steps: &StepTuning,
    feet: Vec3,
    dir: Vec3,
    side: Vec3,
) -> Option<f32> {
    let skin = rules.ledge.surface_skin;
    let floor_y = rules.ledge.floor_min_normal_y;
    let probe_top = feet.y + steps.max_height + skin;
    let column = |at: Vec3| {
        world
            .cast_ray(
                Vec3::new(at.x, probe_top, at.z),
                Vec3::new(at.x, feet.y, at.z),
            )
            .filter(|hit| hit.normal.y >= floor_y)
    };

    let base = feet + side + dir * (rules.body.radius + steps.probe_ahead);
    let top = column(base)?;
    let rise = top.point.y - feet.y;
    if rise <= 2.0 * skin || rise > steps.max_height {
        return None;
    }
    // Перед верхом должна быть вертикальная грань (подступёнок). Иначе это рампа: по ней тело
    // поднимается само, а «ступенька» каждый кадр давала бы рывки.
    let mid = feet.y + rise * 0.5;
    let riser = world.cast_ray(
        Vec3::new(feet.x + side.x, mid, feet.z + side.z),
        Vec3::new(base.x, mid, base.z),
    )?;
    if riser.normal.y.abs() >= floor_y {
        return None;
    }
    // Площадка достаточно глубокая: дальше по ходу пол на той же высоте.
    let deep = column(base + dir * steps.min_depth)?;
    ((deep.point.y - top.point.y).abs() <= skin).then_some(rise)
}

/// Ease-out `1 − (1 − t)^power` для t в [0, 1].
pub(crate) fn ease_out(t: f32, power: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powf(power)
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn horizontal(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

fn lift(feet: Vec3, ledge: &LedgeTuning) -> Vec3 {
    feet + Vec3::Y * ledge.surface_skin
}

#[cfg(test)]
mod lower_tests;

#[cfg(test)]
mod thin_slab_tests;

#[cfg(test)]
mod edge_view_tests;

#[cfg(test)]
mod rise_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StepTuning;
    use crate::rng::Pcg32;
    use crate::test_support::{BoxWorld, tuning};
    use glam::Vec2;

    struct Fixture {
        blink: BlinkTuning,
        ledge: LedgeTuning,
        mantle: MantleTuning,
        steps: StepTuning,
        body: BodyShape,
        crouch_height: f32,
        crouch_eye_height: f32,
    }

    impl Fixture {
        fn new() -> Self {
            let t = tuning();
            Self {
                blink: t.abilities.blink.clone(),
                ledge: t.abilities.ledge.clone(),
                mantle: t.abilities.mantle.clone(),
                steps: t.player.steps.clone(),
                body: BodyShape {
                    radius: t.player.body.radius,
                    height: t.player.body.stand_height,
                },
                crouch_height: t.player.body.crouch_height,
                crouch_eye_height: t.player.body.crouch_eye_height,
            }
        }

        fn rules(&self) -> TraversalRules<'_> {
            TraversalRules {
                blink: &self.blink,
                ledge: &self.ledge,
                mantle: &self.mantle,
                body: self.body,
                crouch_height: self.crouch_height,
                crouch_eye_height: self.crouch_eye_height,
            }
        }
    }

    const FEET: Vec3 = Vec3::ZERO;
    const EYE: Vec3 = Vec3::new(0.0, 1.65, 0.0);

    fn ground() -> BoxWorld {
        BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
    }

    /// Игрок на краю площадки, впереди (по −Z) пропасть с полом на `depth` ниже.
    fn cliff(depth: f32) -> BoxWorld {
        BoxWorld::default()
            .with_box(Vec3::new(-50.0, -1.0, -1.0), Vec3::new(50.0, 0.0, 50.0))
            .with_box(
                Vec3::new(-50.0, -depth - 1.0, -50.0),
                Vec3::new(50.0, -depth, -1.0),
            )
    }

    fn aim_at(point: Vec3) -> Vec3 {
        (point - EYE).normalize()
    }

    #[test]
    fn blinks_onto_floor_ahead() {
        let f = Fixture::new();
        let target = Vec3::new(0.0, 0.0, -6.0);
        let plan = plan_blink(&ground(), &f.rules(), FEET, EYE, aim_at(target)).unwrap();
        assert_eq!(plan.outcome, BlinkOutcome::Stand);
        assert!(plan.feet.distance(target) < 1e-3);
    }

    #[test]
    fn blink_straight_up_is_impossible() {
        let f = Fixture::new();
        assert_eq!(plan_blink(&ground(), &f.rules(), FEET, EYE, Vec3::Y), None);
    }

    #[test]
    fn blink_into_sky_never_rises_above_a_jump() {
        let f = Fixture::new();
        let aim = Vec3::new(0.0, 1.0, -1.0).normalize();
        if let Some(plan) = plan_blink(&ground(), &f.rules(), FEET, EYE, aim) {
            assert!(plan.feet.y <= f.blink.max_air_rise + 1e-3, "{plan:?}");
        }
    }

    #[test]
    fn blink_over_abyss_keeps_height_and_shows_landing() {
        let f = Fixture::new();
        let plan = plan_blink(&cliff(10.0), &f.rules(), FEET, EYE, Vec3::NEG_Z).unwrap();
        assert_eq!(plan.outcome, BlinkOutcome::Fall);
        assert!(plan.feet.y.abs() < 1e-3, "{plan:?}");
        assert!(
            (plan.feet.z + f.blink.max_range).abs() < 1e-3,
            "без отступа: {plan:?}"
        );
        assert!((plan.marker.y + 10.0).abs() < 1e-3, "метка в точке падения");
        assert!((plan.fall_height - 10.0).abs() < 1e-3);
    }

    #[test]
    fn blink_over_shallow_drop_stands_on_lower_floor() {
        let f = Fixture::new();
        let plan = plan_blink(&cliff(1.5), &f.rules(), FEET, EYE, Vec3::NEG_Z).unwrap();
        assert_eq!(plan.outcome, BlinkOutcome::Stand);
        assert!((plan.feet.y + 1.5).abs() < 1e-3);
    }

    #[test]
    fn blink_into_high_ceiling_stays_low() {
        let f = Fixture::new();
        let hall = ground().with_box(Vec3::new(-50.0, 8.0, -50.0), Vec3::new(50.0, 9.0, 50.0));
        let plan = plan_blink(
            &hall,
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 8.0, -4.0)),
        );
        if let Some(plan) = plan {
            assert!(plan.feet.y <= f.blink.max_air_rise + 1e-3, "{plan:?}");
        }
    }

    #[test]
    fn blink_to_low_roof_lands_on_top() {
        let f = Fixture::new();
        let world = ground().with_box(Vec3::new(-5.0, 0.0, -10.0), Vec3::new(5.0, 3.0, -5.0));
        let plan = plan_blink(
            &world,
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 2.5, -5.0)),
        )
        .unwrap();
        assert_eq!(plan.outcome, BlinkOutcome::Stand);
        assert!((plan.feet.y - 3.0).abs() < 1e-3);
        assert!(
            plan.feet.z < -5.0,
            "игрок стоит на крыше, а не перед стеной"
        );
    }

    #[test]
    fn ledge_magnet_catches_aim_just_above_the_edge() {
        let f = Fixture::new();
        let world = ground().with_box(Vec3::new(-5.0, 0.0, -10.0), Vec3::new(5.0, 3.0, -6.0));
        // Прицел на 3° выше края крыши: основной луч уходит в небо.
        let edge = Vec3::new(0.0, 3.0, -6.0);
        let to_edge = (edge - EYE).normalize();
        let right = to_edge.cross(Vec3::Y).normalize();
        let aim = Quat::from_axis_angle(right, 3.0_f32.to_radians()) * to_edge;
        let plan = plan_blink(&world, &f.rules(), FEET, EYE, aim).unwrap();
        assert_eq!(plan.outcome, BlinkOutcome::Stand, "{plan:?}");
        assert!((plan.feet.y - 3.0).abs() < 1e-3);
    }

    #[test]
    fn blink_to_far_ledge_hangs_when_range_is_short() {
        let f = Fixture::new();
        let world = ground().with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0));
        let plan = plan_blink(
            &world,
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 3.6, -11.0)),
        )
        .unwrap();
        assert_eq!(plan.outcome, BlinkOutcome::Hang);
        let ledge = plan.ledge.unwrap();
        assert!((ledge.edge.y - 4.0).abs() < 1e-3);
        assert!(plan.feet.z > -11.0, "висит снаружи стены");
        assert_eq!(plan.exit_velocity, Vec3::ZERO);
    }

    #[test]
    fn blink_low_on_tall_wall_stands_at_its_base() {
        let f = Fixture::new();
        let world = ground().with_box(Vec3::new(-5.0, 0.0, -10.0), Vec3::new(5.0, 10.0, -5.0));
        let plan = plan_blink(
            &world,
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 2.0, -5.0)),
        )
        .unwrap();
        assert_eq!(plan.outcome, BlinkOutcome::Stand, "{plan:?}");
        assert!(plan.feet.y.abs() < 1e-3);
        assert!(plan.feet.z > -5.0, "перед гранью стены");
    }

    #[test]
    fn blink_carries_momentum_along_the_dash() {
        let f = Fixture::new();
        let plan = plan_blink(
            &ground(),
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 0.0, -6.0)),
        )
        .unwrap();
        let expected = Vec3::NEG_Z * f.blink.exit_speed;
        assert!(plan.exit_velocity.distance(expected) < 1e-4);
    }

    #[test]
    fn blink_too_close_is_rejected() {
        let f = Fixture::new();
        let plan = plan_blink(
            &ground(),
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 0.0, -0.4)),
        );
        assert!(plan.is_none());
    }

    #[test]
    fn blink_under_low_ceiling_backs_off() {
        let f = Fixture::new();
        let world = ground().with_box(Vec3::new(-5.0, 1.2, -8.0), Vec3::new(5.0, 2.0, -6.0));
        let plan = plan_blink(
            &world,
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 0.0, -7.0)),
        )
        .unwrap();
        assert_eq!(plan.outcome, BlinkOutcome::Stand);
        assert!(
            plan.feet.z > -6.0 + f.body.radius - 1e-3,
            "капсула не пересекает потолок"
        );
    }

    #[test]
    fn blink_does_not_pass_through_thin_fence_onto_platform_behind() {
        let f = Fixture::new();
        let world = ground()
            .with_box(Vec3::new(-5.0, 0.0, -6.0), Vec3::new(5.0, 1.5, -5.8))
            .with_box(Vec3::new(-5.0, 0.0, -12.0), Vec3::new(5.0, 2.0, -6.2));
        let plan = plan_blink(
            &world,
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 1.2, -5.8)),
        )
        .unwrap();
        assert!(plan.feet.y < 1.0, "не на платформе за забором: {plan:?}");
        assert!(plan.feet.z > -5.8, "игрок остаётся перед забором: {plan:?}");
    }

    #[test]
    fn backoff_never_goes_behind_the_player() {
        let f = Fixture::new();
        // Низкий потолок над всем полом: встать нельзя нигде, отступ не должен уйти за спину.
        let world = ground().with_box(Vec3::new(-50.0, 1.0, -50.0), Vec3::new(50.0, 1.5, 50.0));
        let eye = Vec3::new(0.0, 0.8, 0.0);
        let plan = plan_blink(&world, &f.rules(), FEET, eye, Vec3::NEG_Z);
        if let Some(plan) = plan {
            assert!(plan.feet.z <= 0.0 + 1e-4, "кандидат за спиной: {plan:?}");
        }
    }

    /// Инвариант: падение никогда не начинается выше прыжка, и тело всегда помещается.
    #[test]
    fn falls_never_start_above_a_jump_for_any_aim() {
        let f = Fixture::new();
        let worlds = [
            ground(),
            cliff(10.0),
            ground().with_box(Vec3::new(-50.0, 8.0, -50.0), Vec3::new(50.0, 9.0, 50.0)),
            ground()
                .with_box(Vec3::new(-5.0, 0.0, -10.0), Vec3::new(5.0, 10.0, -5.0))
                .with_box(Vec3::new(4.0, 0.0, -3.0), Vec3::new(8.0, 3.0, 3.0)),
        ];
        let mut rng = Pcg32::new(7, 11);
        for world in &worlds {
            for _ in 0..2000 {
                let aim = Vec3::new(
                    rng.range(-1.0, 1.0),
                    rng.range(-1.0, 1.0),
                    rng.range(-1.0, 1.0),
                );
                let Some(plan) = plan_blink(world, &f.rules(), FEET, EYE, aim) else {
                    continue;
                };
                if plan.outcome == BlinkOutcome::Fall {
                    assert!(
                        plan.feet.y <= FEET.y + f.blink.max_air_rise + 1e-3,
                        "{aim:?}: {plan:?}"
                    );
                }
                let body = if plan.crouched {
                    f.rules().opening_body()
                } else {
                    f.body
                };
                assert!(
                    world.body_fits(lift(plan.feet, &f.ledge), body),
                    "{aim:?}: {plan:?}"
                );
            }
        }
    }

    #[test]
    fn mantles_onto_crate_but_not_step_or_wall() {
        let f = Fixture::new();
        let facing = Vec3::NEG_Z;
        let crate_world = ground().with_box(Vec3::new(-1.0, 0.0, -2.0), Vec3::new(1.0, 1.2, -0.6));
        let plan = find_mantle(&crate_world, &f.rules(), &press(FEET, facing)).unwrap();
        assert!((plan.ledge.top_feet.y - 1.2).abs() < 1e-3);

        let step = ground().with_box(Vec3::new(-1.0, 0.0, -2.0), Vec3::new(1.0, 0.3, -0.6));
        assert!(find_mantle(&step, &f.rules(), &press(FEET, facing)).is_none());

        let wall = ground().with_box(Vec3::new(-1.0, 0.0, -2.0), Vec3::new(1.0, 6.0, -0.6));
        assert!(find_mantle(&wall, &f.rules(), &press(FEET, facing)).is_none());
    }

    #[test]
    fn blink_curve_dashes_then_eases_in() {
        let f = Fixture::new();
        let (from, to) = (Vec3::ZERO, Vec3::new(0.0, 0.0, -10.0));
        assert_eq!(blink_point(from, to, &f.blink, 0.0), from);
        assert!(blink_point(from, to, &f.blink, 1.0).distance(to) < 1e-5);
        let quarter = blink_point(from, to, &f.blink, 0.25).distance(from);
        assert!(
            quarter > 2.5 * 1.5,
            "первая четверть времени — больше половины пути"
        );
    }

    #[test]
    fn mantle_curve_rises_then_steps_forward_above_the_edge() {
        let f = Fixture::new();
        let m = &f.mantle;
        let (start, top) = (Vec3::ZERO, Vec3::new(0.0, 1.2, -0.8));
        assert_eq!(mantle_point(start, top, m, 0.0), start);
        assert!(mantle_point(start, top, m, 1.0).distance(top) < 1e-5);
        let peak = mantle_point(start, top, m, m.rise_fraction);
        assert!((peak.y - (top.y + m.clearance)).abs() < 1e-4);
        assert_eq!((peak.x, peak.z), (start.x, start.z), "сначала строго вверх");
        let mut previous = start.y;
        for i in 1..=20 {
            let p = mantle_point(start, top, m, m.rise_fraction * i as f32 / 20.0);
            assert!(p.y >= previous - 1e-6, "подъём монотонный");
            previous = p.y;
        }
        for i in 0..=20 {
            let s = m.rise_fraction + (1.0 - m.rise_fraction) * i as f32 / 20.0;
            assert!(
                mantle_point(start, top, m, s).y >= top.y - 1e-5,
                "над кромкой"
            );
        }
    }

    #[test]
    fn mantle_keeps_part_of_the_approach_speed() {
        let f = Fixture::new();
        let top = Vec3::new(0.0, 1.4, -0.8);
        let v = mantle_exit_velocity(Vec3::ZERO, top, &f.mantle, 3.0, MantleKind::Mid);
        assert!(v.distance(Vec3::NEG_Z * 3.0 * f.mantle.carry_momentum) < 1e-5);
    }

    // --- Ступени ----------------------------------------------------------------------------

    /// Ступень высотой `height` и глубиной `depth`, передняя грань на 0,4 м впереди (по −Z).
    fn step_world(height: f32, depth: f32) -> BoxWorld {
        ground().with_box(
            Vec3::new(-5.0, 0.0, -0.4 - depth),
            Vec3::new(5.0, height, -0.4),
        )
    }

    /// Смещение за кадр при ходьбе в направлении `dir`.
    fn walk_motion(dir: Vec3) -> Vec3 {
        dir.normalize() * (3.4 / 60.0)
    }

    #[test]
    fn steps_up_onto_curb_and_stair() {
        let f = Fixture::new();
        for height in [0.25, 0.4] {
            let step = plan_step_up(
                &step_world(height, 0.3),
                &f.rules(),
                &f.steps,
                FEET,
                walk_motion(Vec3::NEG_Z),
            )
            .unwrap_or_else(|| panic!("ступень {height} м"));
            assert!((step.rise - height).abs() < 1e-3);
            assert!(step.lift > step.rise);
        }
    }

    #[test]
    fn does_not_step_onto_too_tall_shallow_or_covered_steps() {
        let f = Fixture::new();
        let motion = walk_motion(Vec3::NEG_Z);
        let up = |world: &BoxWorld| plan_step_up(world, &f.rules(), &f.steps, FEET, motion);
        assert_eq!(
            up(&step_world(f.steps.max_height + 0.05, 0.3)),
            None,
            "выше max_height"
        );
        assert_eq!(
            up(&step_world(0.25, 0.08)),
            None,
            "площадка мельче min_depth"
        );
        let ceiling = f.body.height + 0.2;
        let covered = step_world(0.25, 0.3).with_box(
            Vec3::new(-5.0, ceiling, -3.0),
            Vec3::new(5.0, ceiling + 1.0, 3.0),
        );
        assert_eq!(up(&covered), None, "над ступенью нет места для тела");
        assert_eq!(up(&ground()), None, "ровный пол");
    }

    #[test]
    fn steps_only_when_moving_onto_the_step() {
        let f = Fixture::new();
        let world = step_world(0.25, 0.3);
        let along = plan_step_up(&world, &f.rules(), &f.steps, FEET, walk_motion(Vec3::NEG_X));
        assert_eq!(along, None, "движение вдоль кромки");
        let diagonal = plan_step_up(
            &world,
            &f.rules(),
            &f.steps,
            FEET,
            walk_motion(Vec3::new(-1.0, 0.0, -1.0)),
        );
        assert!(
            diagonal.is_some_and(|s| (s.rise - 0.25).abs() < 1e-3),
            "под 45°"
        );
    }
    #[test]
    fn steps_down_onto_lower_step_but_not_off_a_ledge() {
        let f = Fixture::new();
        let on_step = Vec3::new(0.0, 0.25, 0.0);
        let motion = walk_motion(Vec3::Z);
        let down = |world: &BoxWorld, feet: Vec3| {
            plan_step_down(world, &f.rules(), &f.steps, feet, motion)
        };
        let drop = down(&ground(), on_step).expect("ступень вниз");
        assert!((drop - 0.25).abs() < 1e-3);
        assert_eq!(
            down(&ground(), Vec3::new(0.0, 0.8, 0.0)),
            None,
            "обрыв глубже snap_down"
        );
        assert_eq!(
            down(&ground(), Vec3::new(0.0, 0.01, 0.0)),
            None,
            "уже на полу"
        );
    }

    #[test]
    fn step_down_rests_on_the_tread_just_left() {
        let f = Fixture::new();
        // Ступени уже радиуса тела: центр уже над ступенью ниже через одну, а дно тела — над соседней.
        let stairs = ground()
            .with_box(Vec3::new(-5.0, 0.0, -0.7), Vec3::new(5.0, 0.25, -0.3))
            .with_box(Vec3::new(-5.0, 0.0, -5.0), Vec3::new(5.0, 0.5, -0.7));
        let feet = Vec3::new(0.0, 0.5, -0.25);
        let drop = plan_step_down(&stairs, &f.rules(), &f.steps, feet, walk_motion(Vec3::Z));
        assert!(drop.is_some_and(|d| (d - 0.25).abs() < 1e-3), "{drop:?}");
    }

    // ---: типы подъёма, зацеп в падении, низкие проёмы, предел подъёма телепорта ----

    /// Нарочное забирание с земли.
    fn press(feet: Vec3, facing: Vec3) -> MantleQuery {
        MantleQuery {
            feet,
            eye: feet + EYE,
            crouched: false,
            facing,
            fall_speed: 0.0,
            carrying_body: false,
            trigger: MantleTrigger::Deliberate,
        }
    }

    /// Ящик высотой `height` прямо перед игроком (по −Z).
    fn crate_of(height: f32) -> BoxWorld {
        ground().with_box(Vec3::new(-1.0, 0.0, -3.0), Vec3::new(1.0, height, -0.6))
    }

    #[test]
    fn mantle_kind_codes_round_trip() {
        for kind in [MantleKind::Low, MantleKind::Mid, MantleKind::High] {
            assert_eq!(MantleKind::from_code(kind.code()), Some(kind));
        }
        assert_eq!(MantleKind::from_code(7), None);
    }

    #[test]
    fn mantle_type_is_chosen_by_edge_height() {
        let f = Fixture::new();
        let m = &f.mantle;
        for (height, kind, duration) in [
            (0.8, MantleKind::Low, m.low_duration),
            (m.low_max_height, MantleKind::Low, m.low_duration),
            (1.4, MantleKind::Mid, m.mid_duration),
            (1.9, MantleKind::High, m.high_duration),
        ] {
            let plan = find_mantle(&crate_of(height), &f.rules(), &press(FEET, Vec3::NEG_Z))
                .unwrap_or_else(|| panic!("край {height} м"));
            assert_eq!(plan.kind, kind, "край {height} м");
            assert!((plan.duration - duration).abs() < 1e-6);
            assert!(!plan.ledge.crouch_only);
        }
        assert_eq!(
            (m.low_duration, m.mid_duration, m.high_duration),
            (0.2, 0.3, 0.45)
        );
        assert!(find_mantle(&crate_of(2.2), &f.rules(), &press(FEET, Vec3::NEG_Z)).is_none());
    }

    /// Ступни на земле вплотную к передней грани ящика из [`crate_of`] (грань на z = −0,6).
    fn feet_at_crate(f: &Fixture) -> Vec3 {
        Vec3::new(0.0, 0.0, -0.6 + f.body.radius + f.ledge.surface_skin)
    }

    /// верхняя граница подъёма включительная — край ровно `max_height` берётся с земли
    /// нажатием, без прыжка.
    #[test]
    fn mantle_from_ground_onto_exactly_max_height() {
        let f = Fixture::new();
        let height = f.mantle.max_height;
        let plan = find_mantle(
            &crate_of(height),
            &f.rules(),
            &press(feet_at_crate(&f), Vec3::NEG_Z),
        )
        .unwrap_or_else(|| panic!("край ровно {height} м"));
        assert_eq!(plan.kind, MantleKind::High);
        assert!((plan.ledge.top_feet.y - height).abs() < 1e-3);
    }

    #[test]
    fn no_mantle_just_above_max_height() {
        let f = Fixture::new();
        let height = f.mantle.max_height + 0.01;
        let plan = find_mantle(
            &crate_of(height),
            &f.rules(),
            &press(feet_at_crate(&f), Vec3::NEG_Z),
        );
        assert!(plan.is_none(), "край {height} м: {plan:?}");
    }

    #[test]
    fn low_mantle_keeps_full_speed_others_keep_part() {
        let f = Fixture::new();
        let top = Vec3::new(0.0, 1.0, -0.8);
        let low = mantle_exit_velocity(Vec3::ZERO, top, &f.mantle, 4.0, MantleKind::Low);
        let high = mantle_exit_velocity(Vec3::ZERO, top, &f.mantle, 4.0, MantleKind::High);
        assert!((low.length() - 4.0 * f.mantle.low_carry_momentum).abs() < 1e-5);
        assert!((high.length() - 4.0 * f.mantle.carry_momentum).abs() < 1e-5);
    }

    /// в падении быстрее 10 м/с — только края не ниже 1,5 м; быстрее 20 м/с — никаких.
    #[test]
    fn in_fall_grab_depends_on_fall_speed() {
        let f = Fixture::new();
        let m = &f.mantle;
        let falling = |height: f32, speed: f32| {
            find_mantle(
                &crate_of(height),
                &f.rules(),
                &MantleQuery {
                    fall_speed: speed,
                    ..press(FEET, Vec3::NEG_Z)
                },
            )
            .is_some()
        };
        let slow = m.grab_fall_speed_high - 1.0;
        let fast = (m.grab_fall_speed_high + m.grab_fall_speed_max) * 0.5;
        let too_fast = m.grab_fall_speed_max + 1.0;
        assert!(falling(1.0, slow), "медленно — низкий край ловится");
        assert!(!falling(1.0, fast), "быстро — низкий край не ловится");
        assert!(
            falling(m.grab_min_height_fast + 0.1, fast),
            "быстро — высокий ловится"
        );
        assert!(!falling(1.9, too_fast), "очень быстро — никакой");
    }

    #[test]
    fn carry_forbids_mantle() {
        let f = Fixture::new();
        let carrying = MantleQuery {
            carrying_body: true,
            ..press(FEET, Vec3::NEG_Z)
        };
        assert!(find_mantle(&crate_of(1.0), &f.rules(), &press(FEET, Vec3::NEG_Z)).is_some());
        assert!(find_mantle(&crate_of(1.0), &f.rules(), &carrying).is_none());
        let (opening, _) = low_opening(&f, 0.0, 0.0);
        assert!(find_mantle(&opening, &f.rules(), &carrying).is_none());
    }

    #[test]
    fn vault_only_over_low_obstacles_at_sprint_speed() {
        let f = Fixture::new();
        let m = &f.mantle;
        let vault = |height: f32, speed: f32| {
            find_mantle(
                &crate_of(height),
                &f.rules(),
                &MantleQuery {
                    trigger: MantleTrigger::Vault { speed },
                    ..press(FEET, Vec3::NEG_Z)
                },
            )
        };
        let plan = vault(1.0, m.vault_min_speed).expect("перемахивание с рывка");
        assert_eq!(plan.kind, MantleKind::Low);
        assert!(
            vault(1.0, m.vault_min_speed - 0.5).is_none(),
            "медленно — не само"
        );
        assert!(
            vault(1.5, m.vault_min_speed + 1.0).is_none(),
            "средний край — только нарочно"
        );
    }

    const SILL: f32 = 0.9;

    /// Проём в толстой стене перед игроком: подоконник `SILL`, высота и ширина — наименьший проём
    /// для присевшего тела (выведенный из тела) плюс `extra_height` и `extra_width`.
    /// Возвращает мир и размеры проёма (высота, ширина).
    fn low_opening(f: &Fixture, extra_height: f32, extra_width: f32) -> (BoxWorld, Vec2) {
        let opening = f.rules().opening_body();
        let (h, w) = (
            opening.height + extra_height,
            2.0 * opening.radius + extra_width,
        );
        let (face, back) = (-0.6, -2.0);
        let top = SILL + h;
        let world = ground()
            // Подоконник и пол за ним на его высоте.
            .with_box(Vec3::new(-3.0, 0.0, -8.0), Vec3::new(3.0, SILL, face))
            // Перемычка над проёмом и боковые стенки.
            .with_box(Vec3::new(-3.0, top, back), Vec3::new(3.0, 5.0, face))
            .with_box(Vec3::new(-3.0, SILL, back), Vec3::new(-w * 0.5, top, face))
            .with_box(Vec3::new(w * 0.5, SILL, back), Vec3::new(3.0, top, face));
        (world, Vec2::new(h, w))
    }

    /// наименьший низкий проём выводится из тела: ≈ 1,26 × 0,9 м при радиусе 0,4 и приседе 1,2.
    #[test]
    fn minimum_low_opening_is_derived_from_the_body() {
        let f = Fixture::new();
        let o = f.rules().opening_body();
        let expected_h = f.crouch_height + f.mantle.clearance;
        let expected_w = 2.0 * f.body.radius + f.mantle.opening_width_margin;
        assert!((o.height - expected_h).abs() < 1e-6);
        assert!((2.0 * o.radius - expected_w).abs() < 1e-6);
        assert!((o.height - 1.26).abs() < 1e-3 && (2.0 * o.radius - 0.9).abs() < 1e-3);
    }

    #[test]
    fn mantle_into_low_opening_ends_crouched() {
        let f = Fixture::new();
        let (world, size) = low_opening(&f, 0.02, 0.02);
        let plan = find_mantle(&world, &f.rules(), &press(FEET, Vec3::NEG_Z))
            .unwrap_or_else(|| panic!("в проём {size} можно забраться"));
        assert!(plan.ledge.crouch_only, "стоя не помещается — в приседе");
        assert!((plan.ledge.top_feet.y - SILL).abs() < 1e-3);
        let normal = plan.kind.duration(&f.mantle, false);
        assert!((plan.duration - normal * f.mantle.low_opening_duration_scale).abs() < 1e-6);
        assert!((f.mantle.low_opening_duration_scale - 1.5).abs() < 1e-6);
        assert!(
            (hang_mantle_duration(&f.mantle, true) - f.mantle.from_hang_duration * 1.5).abs()
                < 1e-6
        );
    }

    #[test]
    fn hang_mantle_is_from_hang_with_hang_duration() {
        let f = Fixture::new();
        let ledge = Ledge {
            edge: Vec3::new(0.0, 2.0, 0.0),
            top_feet: Vec3::new(0.0, 2.0, -0.5),
            wall_normal: Vec3::Z,
            crouch_only: false,
        };
        let plan = hang_mantle_plan(&f.mantle, ledge);
        assert_eq!(plan.ledge, ledge);
        assert_eq!(plan.kind, MantleKind::FROM_HANG);
        assert_eq!(plan.duration, f.mantle.from_hang_duration);

        let low = hang_mantle_plan(
            &f.mantle,
            Ledge {
                crouch_only: true,
                ..ledge
            },
        );
        assert!(low.ledge.crouch_only);
        assert_eq!(low.duration, hang_mantle_duration(&f.mantle, true));
        assert!(low.duration > plan.duration, "в низкий проём — дольше");
    }

    #[test]
    fn opening_below_crouch_height_is_refused() {
        let f = Fixture::new();
        for (extra_h, extra_w) in [(-0.03, 0.02), (0.02, -0.03)] {
            let (world, size) = low_opening(&f, extra_h, extra_w);
            assert!(
                find_mantle(&world, &f.rules(), &press(FEET, Vec3::NEG_Z)).is_none(),
                "проём {size} меньше наименьшего"
            );
        }
    }

    #[test]
    fn no_low_opening_vault_at_run() {
        let f = Fixture::new();
        let (world, _) = low_opening(&f, 0.02, 0.02);
        let vault = MantleQuery {
            trigger: MantleTrigger::Vault {
                speed: f.mantle.vault_min_speed + 1.0,
            },
            ..press(FEET, Vec3::NEG_Z)
        };
        assert!(SILL <= f.mantle.low_max_height, "край по высоте — низкий");
        assert!(find_mantle(&world, &f.rules(), &vault).is_none());
        assert!(find_mantle(&world, &f.rules(), &press(FEET, Vec3::NEG_Z)).is_some());
    }

    /// Окно-вход в стене толщиной `depth`: подоконник `SILL`, проём 1,3 × 0,9 м (стандарт уровня),
    /// за стеной — комната с полом на `drop` ниже подоконника. Глубокий подоконник — пол ниши.
    fn window_niche(depth: f32, drop: f32) -> BoxWorld {
        let (face, back) = (-0.6, -0.6 - depth);
        let (h, w) = (1.3, 0.9);
        let top = SILL + h;
        BoxWorld::default()
            // Пол снаружи и пол комнаты ниже подоконника.
            .with_box(Vec3::new(-10.0, -1.0, face), Vec3::new(10.0, 0.0, 10.0))
            .with_box(
                Vec3::new(-10.0, -1.0, -20.0),
                Vec3::new(10.0, SILL - drop, back),
            )
            // Стена: подоконник, перемычка, боковые стенки проёма.
            .with_box(Vec3::new(-3.0, 0.0, back), Vec3::new(3.0, SILL, face))
            .with_box(Vec3::new(-3.0, top, back), Vec3::new(3.0, 5.0, face))
            .with_box(Vec3::new(-3.0, SILL, back), Vec3::new(-w * 0.5, top, face))
            .with_box(Vec3::new(w * 0.5, SILL, back), Vec3::new(3.0, top, face))
    }

    /// Вопрос дальше: в окно с подоконником-нишей глубиной 0,5 м (комната ниже на 0,6–1,5 м)
    /// забираются в приседе; ниша мельче `ledge.inset` не годится — точка «встать» оказалась бы над
    /// комнатой.
    #[test]
    fn mantle_into_shallow_window_niche() {
        let f = Fixture::new();
        for drop in [0.6, 1.5] {
            let plan = find_mantle(
                &window_niche(0.5, drop),
                &f.rules(),
                &press(FEET, Vec3::NEG_Z),
            )
            .unwrap_or_else(|| panic!("ниша 0,5 м, комната ниже на {drop} м"));
            assert!(plan.ledge.crouch_only, "проём 1,3 м — в приседе");
            assert!((plan.ledge.top_feet.y - SILL).abs() < 1e-3);
            // Тело выходит за внутреннюю грань стены, но стоит на подоконнике.
            assert!(plan.ledge.top_feet.z - f.body.radius < -0.6 - 0.5);
        }
        let too_shallow = f.ledge.inset - 0.05;
        assert!(
            find_mantle(
                &window_niche(too_shallow, 0.6),
                &f.rules(),
                &press(FEET, Vec3::NEG_Z)
            )
            .is_none(),
            "ниша мельче inset ({}) не работает",
            f.ledge.inset
        );
    }

    #[test]
    fn blink_into_low_opening_arrives_crouched() {
        let f = Fixture::new();
        // Низкий лаз на уровне пола: место только для присевшего тела.
        let opening = f.rules().opening_body();
        let roof = opening.height + 0.02;
        let world = ground().with_box(
            Vec3::new(-5.0, roof, -9.0),
            Vec3::new(5.0, roof + 1.0, -5.0),
        );
        let plan = plan_blink(
            &world,
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 0.0, -7.0)),
        )
        .unwrap();
        assert_eq!(plan.outcome, BlinkOutcome::Stand);
        assert!(plan.crouched, "{plan:?}");
        assert!(plan.feet.z < -5.0, "прибыл в лаз, а не перед ним: {plan:?}");
        // На открытом месте — стоя.
        let open = plan_blink(
            &ground(),
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 0.0, -7.0)),
        )
        .unwrap();
        assert!(!open.crouched);
    }

    /// рывок не поднимает ступни выше старта больше чем на `max_rise`: на слишком высокую
    /// крышу — вис на краю.
    #[test]
    fn blink_rise_is_limited_and_turns_into_hang() {
        let f = Fixture::new();
        assert_eq!(f.blink.max_rise, 5.0);
        let roof = |height: f32| {
            ground().with_box(Vec3::new(-5.0, 0.0, -10.0), Vec3::new(5.0, height, -5.0))
        };
        let below = plan_blink(
            &roof(4.5),
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 4.0, -5.0)),
        )
        .unwrap();
        assert_eq!(below.outcome, BlinkOutcome::Stand, "{below:?}");
        assert!((below.feet.y - 4.5).abs() < 1e-3);

        let above = plan_blink(
            &roof(6.0),
            &f.rules(),
            FEET,
            EYE,
            aim_at(Vec3::new(0.0, 5.5, -5.0)),
        )
        .unwrap();
        assert_eq!(above.outcome, BlinkOutcome::Hang, "{above:?}");
        assert!(above.feet.y <= f.blink.max_rise + 1e-3);

        // Встать сверху нельзя и с прицела прямо в крышу.
        let mut rng = Pcg32::new(3, 5);
        let world = roof(9.0);
        for _ in 0..2000 {
            let aim = Vec3::new(
                rng.range(-1.0, 1.0),
                rng.range(-0.2, 1.0),
                rng.range(-1.0, 0.0),
            );
            if let Some(plan) = plan_blink(&world, &f.rules(), FEET, EYE, aim) {
                assert!(plan.feet.y <= f.blink.max_rise + 1e-3, "{aim:?}: {plan:?}");
            }
        }
    }
}
