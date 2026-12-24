//! `placement.toml` — охрана, колокола, точки облавы, разговоры, автоточки, предметы, ключи,
//! сейфы, укрытия, механизмы, источники маскировки, места пряток. Охрана расставляется при
//! запуске по этим данным, а не запекается в сцену.

use serde::{Deserialize, Serialize};

use super::{Aabb, Heading, Point};

/// `placement.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlacementFile {
    /// Охрана.
    pub guards: Vec<Guard>,
    /// Колокола тревоги.
    pub bells: Vec<Bell>,
    /// Точки облавы.
    pub search_points: Vec<SearchPoint>,
    /// Разговоры охраны.
    pub conversations: Vec<Conversation>,
    /// Автоточки сохранения.
    pub checkpoints: Vec<Checkpoint>,
    /// Предметы для подбора.
    pub pickups: Vec<Pickup>,
    /// Ключи.
    pub keys: Vec<Key>,
    /// Сейфы.
    pub safes: Vec<Safe>,
    /// Укрытия цели.
    pub refuges: Vec<Refuge>,
    /// Механизмы уровня (лебёдка).
    pub hazards: Vec<Hazard>,
    /// Источники маскирующего шума.
    pub masking_sources: Vec<MaskingSource>,
    /// Места пряток тел. Вода прячет тело сама, её сюда не пишут.
    pub hide_spots: Vec<HideSpot>,
}

/// Охранник.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    /// Id охранника: имя из документов уровня в `snake_case` (`sergeant`, `fish_cutter`).
    pub id: String,
    /// Архетип из `guards.toml [archetypes]`.
    pub archetype: String,
    /// Зона улицы, где стоит. Ровно одно из `zone` и `room`.
    pub zone: Option<String>,
    /// Комната здания, где стоит (по ней — этаж). Ровно одно из `zone` и `room`.
    pub room: Option<String>,
    /// Пост или маршрут.
    pub kind: GuardKind,
    /// Точки: у поста — одна, у маршрута — не меньше двух, по кругу.
    pub points: Vec<GuardPoint>,
    /// Ключ на поясе из `[[keys]]`.
    pub carries_key: Option<String>,
    /// Разговоры из `[[conversations]]`, в которых он участвует.
    pub conversations: Vec<String>,
    /// Укрытие из `[[refuges]]`, куда он бежит при тревоге (только у цели).
    pub refuge: Option<String>,
    /// Задача при тревоге: встать в точку (телохранитель у двери укрытия).
    pub on_alarm: Option<OnAlarm>,
}

/// Вид охранника.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardKind {
    /// Стоит на посту.
    Post,
    /// Ходит маршрутом.
    Patrol,
}

/// Точка поста или маршрута.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuardPoint {
    /// Где стоит (ступни).
    pub position: Point,
    /// Сколько ждёт в точке, с.
    pub wait: f32,
    /// Куда смотрит, пока ждёт. Нет — по направлению движения.
    pub facing: Option<Heading>,
}

/// Задача охранника при тревоге.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OnAlarm {
    /// Куда идти.
    pub goto: Point,
    /// Куда смотреть на месте.
    pub face: Heading,
}

/// Колокол тревоги.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bell {
    /// Id колокола.
    pub id: String,
    /// Где колокол.
    pub position: Point,
    /// Зоны, из которых заметившие бегут к этому колоколу.
    pub runner_zones: Vec<String>,
    /// Подкрепления, которые выходят по звону.
    pub reinforcements: Vec<Reinforcement>,
}

/// Отряд подкрепления по колоколу.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reinforcement {
    /// Архетип из `guards.toml [archetypes]`.
    pub archetype: String,
    /// Точка появления.
    pub spawn: Point,
    /// Сколько охранников.
    pub count: u32,
    /// Задача отряда.
    pub task: ReinforcementTask,
}

/// Задача подкрепления.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReinforcementTask {
    /// Встать постом.
    GuardPoint,
    /// Искать по точкам облавы.
    Search,
}

/// Точка облавы.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SearchPoint {
    /// Id точки.
    pub id: String,
    /// Зона улицы. Ровно одно из `zone` и `room`.
    pub zone: Option<String>,
    /// Комната здания. Ровно одно из `zone` и `room`.
    pub room: Option<String>,
    /// Где осматриваться.
    pub position: Point,
    /// Точка у подъёма на крышу: её выбирают при облаве «к крышам».
    pub roof_access: bool,
}

/// Разговор охраны.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Conversation {
    /// Id разговора — он же ключ строк (`CONV_REFUGE`).
    pub id: String,
    /// Участники — id охранников.
    pub speakers: Vec<String>,
    /// Точка встречи.
    pub meet_point: Point,
    /// Радиус, в котором разговор слышен игроку, м.
    pub hear_radius: f32,
}

/// Автоточка сохранения.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    /// Id автоточки.
    pub id: String,
    /// Области срабатывания.
    pub areas: Vec<Aabb>,
    /// Срабатывает один раз за прохождение.
    pub once: bool,
}

/// Предмет для подбора.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pickup {
    /// Id предмета.
    pub id: String,
    /// Вид предмета.
    pub kind: PickupKind,
    /// Где лежит.
    pub position: Point,
    /// Ключ текста записки в `strings.csv`. Есть ровно у `note`.
    pub note_key: Option<String>,
    /// Пост, который уводят этим броском. Только у `throwable`.
    pub for_guard: Option<String>,
}

/// Вид предмета.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PickupKind {
    /// Флакон.
    Elixir,
    /// Бросаемый предмет: бутылка, банка, подкова.
    Throwable,
    /// Записка.
    Note,
    /// Ключ на месте (на гвозде, на столе).
    Key,
}

/// Ключ.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    /// Id ключа.
    pub id: String,
    /// У кого ключ.
    pub holder: KeyHolder,
    /// Двери, которые он открывает. У каждой из них `key` — этот ключ.
    pub opens: Vec<String>,
}

/// У кого ключ. В файле — `holder = { guard = "sergeant" }` или `holder = { place = "k1_nail" }`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyHolder {
    /// На поясе у охранника (id охранника).
    Guard(String),
    /// Лежит на месте: id предмета вида `key` из `[[pickups]]`.
    Place(String),
}

/// Сейф.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Safe {
    /// Id сейфа.
    pub id: String,
    /// Комната, где стоит сейф.
    pub room: String,
    /// Где стоит.
    pub position: Point,
    /// Код замка (цифры строкой, `"1234"`).
    pub code: String,
}

/// Укрытие цели: комната с запираемой дверью и другими путями внутрь.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Refuge {
    /// Id укрытия.
    pub id: String,
    /// Комната укрытия.
    pub room: String,
    /// Дверь, которую цель запирает за собой.
    pub door: String,
    /// Другие пути внутрь — входы здания (окно, люк).
    pub entrances: Vec<String>,
}

/// Механизм уровня: лебёдка, люстра. Стадии идут по времени мира.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Hazard {
    /// Id механизма.
    pub id: String,
    /// Что запускает механизм.
    pub trigger: HazardTrigger,
    /// Стадии по порядку. Шумы стадий — в `noise.toml`.
    pub stages: Vec<HazardStage>,
    /// Область удара: агент в ней на стадии `impact` погибает (несчастный случай).
    pub impact_area: Aabb,
}

/// Что запускает механизм: место взаимодействия.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HazardTrigger {
    /// Вид запуска.
    pub kind: HazardTriggerKind,
    /// Где взаимодействовать.
    pub position: Point,
}

/// Вид запуска механизма.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HazardTriggerKind {
    /// Перерубить верёвку.
    Rope,
    /// Выбить стопор.
    Stopper,
}

/// Стадия механизма.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HazardStage {
    /// Вид стадии.
    pub kind: HazardStageKind,
    /// Длительность стадии, с.
    pub duration: f32,
}

/// Вид стадии механизма.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HazardStageKind {
    /// Запущен.
    Triggered,
    /// Груз срывается.
    Slipping,
    /// Удар.
    Impact,
}

/// Источник маскирующего шума: кран, часы, прибой. Фазы и зона глушения — числа сессии
/// звука в настройках по профилю.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MaskingSource {
    /// Id источника.
    pub id: String,
    /// Профиль источника из `noise.toml [masking]` (фазы, радиус).
    pub profile: String,
    /// Где источник.
    pub position: Point,
}

/// Место пряток тела.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HideSpot {
    /// Id места.
    pub id: String,
    /// Вид места.
    pub kind: HideKind,
    /// Область, куда кладут тело.
    pub area: Aabb,
}

/// Вид места пряток.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HideKind {
    /// Лодка.
    Boat,
    /// Ниша.
    Niche,
}
