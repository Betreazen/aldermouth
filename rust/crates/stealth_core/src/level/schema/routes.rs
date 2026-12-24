//! `routes.toml` (заявленные пути игрока и линии взгляда), `mission.toml` (цели и триггеры)
//! и `metrics.toml` (коридоры метрик).

use serde::{Deserialize, Serialize};

use super::Point;

/// `routes.toml`: пути, которые проходят проверки уровня и боты.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RoutesFile {
    /// Заявленные пути игрока.
    pub routes: Vec<Route>,
    /// Линии взгляда (О4: цель видна со старта).
    pub sightlines: Vec<Sightline>,
}

/// Заявленный путь игрока: точка начала и шаги.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    /// Id пути.
    pub id: String,
    /// Откуда начинается путь (ступни).
    pub from: Point,
    /// Шаги по порядку: каждый начинается там, где кончился предыдущий.
    pub steps: Vec<RouteStep>,
}

/// Шаг пути.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RouteStep {
    /// Как движется игрок.
    pub kind: StepKind,
    /// Куда приходит (ступни).
    pub to: Point,
}

/// Вид движения в шаге пути.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// Пешком.
    Walk,
    /// Забраться на уступ.
    Mantle,
    /// Повиснуть и подняться из виса.
    Hang,
    /// Телепорт.
    Blink,
    /// Прыжок.
    Jump,
    /// Спрыгнуть вниз (в том числе из ниши окна).
    Drop,
    /// Пролезть в приседе.
    Crawl,
    /// По лестнице руками.
    Ladder,
}

/// Линия взгляда: должна ли точка `to` быть видна из `from`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sightline {
    /// Откуда смотрят (глаза).
    pub from: Point,
    /// Куда смотрят.
    pub to: Point,
    /// Должна быть видна (`true`) или закрыта (`false`).
    pub visible: bool,
}

/// `mission.toml` — цели и триггеры миссии уровня. Исполняет ядро (`mission`).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MissionFile {
    /// Id миссии.
    pub id: String,
    /// Ключ названия миссии в `strings.csv`.
    pub title: String,
    /// Цели миссии. `requires` ссылается только на цели выше по файлу.
    pub objectives: Vec<Objective>,
    /// Триггеры: событие ядра с фильтром → действия из фиксированного набора.
    pub triggers: Vec<Trigger>,
}

/// Цель миссии.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Objective {
    /// Id цели.
    pub id: String,
    /// Ключ текста задачи в `strings.csv` (строка задачи в HUD).
    pub title: String,
    /// Вид цели.
    pub kind: ObjectiveKind,
    /// Обязательная (`false` — побочная). Миссия выполнена, когда выполнены все обязательные.
    pub required: bool,
    /// Цели выше по файлу, после которых открывается эта.
    pub requires: Vec<String>,
    /// У `eliminate`: id охранника из `placement.toml`.
    pub target: Option<String>,
    /// У `collect`: id предмета.
    pub item: Option<String>,
    /// У `reach`: id области (пока одна — `extraction` из `level.toml`).
    pub area: Option<String>,
}

/// Триггер миссии: событие ядра `on` → действия `do` по порядку. Скриптового языка нет; набор
/// событий и действий растёт по одному, когда в данных уровня появляется случай.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    /// Событие с фильтром.
    pub on: TriggerOn,
    /// Действия по порядку.
    #[serde(rename = "do")]
    pub actions: Vec<TriggerAction>,
}

/// Событие триггера: поле `event` — вид, остальные поля — фильтр.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub enum TriggerOn {
    /// Охранник `id` (из `placement.toml`) выведен из строя — любым видом и причиной.
    AgentDown { id: String },
}

/// Действие триггера: поле `action` — вид.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum TriggerAction {
    /// Поднять флаг миссии `flag`.
    SetFlag { flag: String },
}

/// Вид цели миссии.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveKind {
    /// Устранить (только убийство).
    Eliminate,
    /// Забрать предмет.
    Collect,
    /// Дойти до области.
    Reach,
}

/// `metrics.toml` — целевые коридоры метрик уровня и параметры расчёта.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MetricsFile {
    /// Коридоры: метрика должна лежать в `[min, max]`.
    pub corridors: Vec<MetricCorridor>,
    /// Шаг сетки изовистов, м.
    pub isovist_step: f32,
    /// Дальность луча изовиста, м.
    pub isovist_range: f32,
    /// Угол обзора изовиста, градусы.
    pub isovist_fov_deg: f32,
    /// Сколько точек глаз брать на маршруте патруля.
    pub probe_points: u32,
    /// Пороги скрипта метрик: числа определений метрик — в данных, не в коде.
    pub params: MetricParams,
    /// Допуски проверок уровня в Godot: числа проверок — в данных, не в коде теста.
    pub checks: CheckTolerances,
    /// Точки замера кадра (протокол замера): неподвижные камеры, по id сравниваются
    /// прогоны разных версий и машин.
    pub perf_points: Vec<PerfPoint>,
}

/// `metrics.toml [params]` — пороги определений метрик.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MetricParams {
    /// М2: площадь «выше улицы» — выше `ground` уровня больше чем на столько, м.
    pub above_street: f32,
    /// М9: крыши «одной высоты» — разница высот не больше, м.
    pub same_height: f32,
    /// М9: разрыв крыш «близкий» — не шире, м (доля таких — в подробностях М9).
    pub roof_gap_near: f32,
    /// М9: разрыв крыш «дальний» — шире, м (доля таких — в подробностях М9).
    pub roof_gap_far: f32,
    /// М21–М22: клетка «у укрытия» — укрытие не дальше, м.
    pub cover_reach: f32,
    /// М24: место засады выше точки патруля на `[min, max]`, м.
    pub ambush_height: [f32; 2],
    /// М24: место засады не дальше от точки патруля по горизонтали, м.
    pub ambush_reach: f32,
}

/// Точка замера кадра.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PerfPoint {
    /// Id точки: по нему сравниваются прогоны.
    pub id: String,
    /// Где стоят ступни игрока, м; камера — на высоте его глаз.
    pub position: Point,
    /// Рысканье взгляда вокруг вертикали, градусы: 0 — на север (−Z), 90 — на запад.
    pub yaw_deg: f32,
    /// Наклон взгляда, градусы: больше нуля — вверх, в [−90, 90].
    pub pitch_deg: f32,
    /// Подпись для отчёта.
    pub label: String,
}

/// `metrics.toml [checks]` — допуски проверок уровня 1–10.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CheckTolerances {
    /// Наибольшее расстояние от точки охраны, облавы, колокола, разговора или появления до
    /// ближайшей точки навмеша, м (навмеш лежит над полом на высоту ячейки).
    pub navmesh_distance: f32,
    /// Допуск пола интерьера от `floor_y` комнаты, м (±0,05).
    pub floor_height: f32,
    /// Насколько конец шага пути игрока может отстоять от заявленной точки, м.
    pub route_reach: f32,
    /// Насколько за краем проёма двери щупать стену (проверка «дверь в проёме стены»), м.
    pub jamb_probe: f32,
    /// Сколько физических кадров ждать, пока карта навигации примет собранный мир.
    pub nav_ready_frames: u32,
    /// Сколько высот в прыжке пробовать, ища край для виса (шаг `hang` пути).
    pub hang_samples: u32,
    /// Сколько прицелов ниже точки прибытия пробовать для телепорта (шаг `blink` пути).
    pub blink_aim_steps: u32,
    /// Доли стороны прямоугольника для сетки выборки (пол комнат, запретные объёмы), каждая в (0, 1).
    pub sample_fractions: Vec<f32>,
}

/// Коридор метрики.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MetricCorridor {
    /// Id метрики (`m1` … `m25`).
    pub metric: String,
    /// Нижняя граница.
    pub min: f32,
    /// Верхняя граница.
    pub max: f32,
}
