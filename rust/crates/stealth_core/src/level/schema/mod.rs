//! Схема данных уровня: serde-типы всех файлов папки `game/data/levels/<id>/`.
//!
//! Это и есть документация формата для дальше. Правила, общие для всех файлов:
//!
//! - Все поля обязательны, кроме помеченных `Option`. Пустой список пишется явно: `voids = []`.
//! - Неизвестное поле — ошибка (`deny_unknown_fields`): опечатка в имени не теряется.
//! - Значений по умолчанию в коде нет. Версий схемы в файлах нет.
//! - Координаты — метры, мировые: +X — восток, −Z — север, +Y — вверх. Точка `[x, y, z]`,
//!   прямоугольник на плане — `[x, z]`.
//! - Этажи нумеруются как в документах уровня: `1` — уровень земли, `0` — подвал, дальше вверх.
//! - Идентификаторы — `snake_case`. У сущностей здания id составной: `<здание>.<местный>`,
//!   например `mansion.v13`. Внутри уровня id уникален в своём виде.
//! - Строки для игрока — только ключи `strings.csv`. Числа геймплея — в `game/data/tuning/`.

mod building;
mod challenge;
mod placement;
mod routes;

pub use building::*;
pub use challenge::*;
pub use placement::*;
pub use routes::*;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Точка в мире `[x, y, z]`, м.
pub type Point = [f32; 3];

/// Горизонтальное направление `[x, z]` (не обязательно единичное): `[0, -1]` — на север,
/// `[1, 1]` — на юго-восток.
pub type Heading = [f32; 2];

/// Прямоугольник на плане, выровненный по осям: `min` и `max` — `[x, z]`, м.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    /// Северо-западный угол `[x, z]`: меньшие x и z.
    pub min: [f32; 2],
    /// Юго-восточный угол `[x, z]`: большие x и z.
    pub max: [f32; 2],
}

/// Коробка в мире, выровненная по осям: `min` и `max` — `[x, y, z]`, м.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Aabb {
    /// Угол с наименьшими координатами.
    pub min: Point,
    /// Угол с наибольшими координатами.
    pub max: Point,
}

/// Поверхность под ногами: от неё зависит радиус шума шага (множители — `noise.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    /// Камень, брусчатка.
    Stone,
    /// Дерево: доски, настилы.
    Wood,
    /// Металл: пожарные лестницы, кровля из жести.
    Metal,
    /// Шифер кровли.
    Slate,
    /// Вода (шаг по мелководью).
    Water,
    /// Ковёр — самая тихая поверхность.
    Carpet,
}

/// Сторона здания, на которой лежит вход: четыре стены, крыша сверху или пол снизу.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Северная стена (наименьший z пятна).
    North,
    /// Южная стена (наибольший z пятна).
    South,
    /// Восточная стена (наибольший x пятна).
    East,
    /// Западная стена (наименьший x пятна).
    West,
    /// Сверху: люк в потолке или в крыше.
    Top,
    /// Снизу: лаз или сток в полу.
    Bottom,
}

/// Сторона света, куда обращена дверь или лестница.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Facing {
    /// На север (−Z).
    North,
    /// На юг (+Z).
    South,
    /// На восток (+X).
    East,
    /// На запад (−X).
    West,
}

/// Все файлы папки уровня, прочитанные, но ещё не проверенные.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RawLevel {
    /// `level.toml` — заголовок уровня.
    pub level: LevelFile,
    /// `outdoor.toml` — улица.
    pub outdoor: OutdoorFile,
    /// `buildings/*.toml` — здания в порядке имён файлов.
    pub buildings: Vec<BuildingFile>,
    /// `lights.toml` — свет.
    pub lights: LightsFile,
    /// `placement.toml` — охрана, предметы, механизмы.
    pub placement: PlacementFile,
    /// `routes.toml` — заявленные пути игрока и линии взгляда.
    pub routes: RoutesFile,
    /// `mission.toml` — цели миссии.
    pub mission: MissionFile,
    /// `metrics.toml` — коридоры метрик.
    pub metrics: MetricsFile,
    /// `challenges/*.toml` — испытания в порядке имён файлов; папки может не быть.
    pub challenges: Vec<ChallengeFile>,
}

// ---------------------------------------------------------------------------------------------
// level.toml
// ---------------------------------------------------------------------------------------------

/// `level.toml` — заголовок уровня.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LevelFile {
    /// Id уровня; совпадает с именем папки данных и папки сцен (`harbor_district`).
    pub id: String,
    /// Ключ имени уровня в `strings.csv`.
    pub name_key: String,
    /// Границы уровня на плане. Все точки данных лежат внутри.
    pub bounds: Rect,
    /// Высота земли, м.
    pub ground: f32,
    /// Нижняя отметка уровня, м: от неё сборщик строит сплошные зоны (`support = "solid"`) —
    /// так получаются стенки набережных. Ниже пола зон, низа плит и дна воды; подвалы зданий
    /// отвечают за себя сами.
    pub base_y: f32,
    /// Зерно генератора случайных чисел уровня.
    pub seed: u64,
    /// Где и как появляется игрок.
    pub start: Start,
    /// Область эвакуации: дойти сюда — закончить уровень.
    pub extraction: Aabb,
    /// Фоновый свет.
    pub ambient: Ambient,
    /// Материалы-заготовки блоков по типу (`[block_materials]`, необязательно): имя — файл
    /// `materials/blockout/<имя>.tres` (есть ли файл, проверяет Godot-сторона). Типа нет в
    /// таблице — блок красится как раньше, по поверхности из данных.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub block_materials: BTreeMap<BlockKind, String>,
}

/// Тип блока, который строит сборщик уровня: ключ таблицы `[block_materials]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    /// Стены оболочки, сплошные объёмы зданий, слуховые окна; зоны улицы вида `wall`.
    Wall,
    /// Зоны улицы видов `street` и `yard` — земля, по которой ходят. Полы интерьеров — ручные.
    Floor,
    /// Плоские и скатные крыши, крышки частичных этажей; зоны улицы вида `roof`.
    Roof,
    /// Ступени уличных лестниц.
    Stairs,
    /// Уличные пандусы.
    Ramp,
    /// Плиты балконов.
    Balcony,
    /// Площадки пожарных лестниц у окон.
    Landing,
    /// Бортики вырезов кровли.
    Curb,
    /// Дно воды.
    WaterBed,
    /// Уличные блоки и блоки зданий (`[[blocks]]`).
    Block,
}

/// Старт игрока.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// Точка ступней.
    pub position: Point,
    /// Куда смотрит игрок.
    pub facing: Heading,
}

/// Фоновый свет уровня: луна на улице и фон внутри зданий.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Ambient {
    /// Направление лунного света (куда светит), не обязательно единичное.
    pub moon_direction: Point,
    /// Сила лунного света на улице, 0…1.
    pub moon_strength: f32,
    /// Сила фонового света внутри зданий, 0…1.
    pub indoor_strength: f32,
}

// ---------------------------------------------------------------------------------------------
// outdoor.toml
// ---------------------------------------------------------------------------------------------

/// `outdoor.toml` — улица: зоны, уличные блоки, вода, лестницы, люки в мостовой.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OutdoorFile {
    /// Зоны: улицы, дворы, крыши с охраной, верх стен.
    pub zones: Vec<Zone>,
    /// Уличные блоки: стены, ящики, причалы, вывески, навесы.
    pub blocks: Vec<Block>,
    /// Вода: канал, гавань.
    pub water: Vec<Water>,
    /// Уличные лестницы и пандусы, по которым ходят; ступени и пандус строит сборщик.
    pub stairs: Vec<StreetStair>,
    /// Уличные лестницы, по которым лезут руками (лестница крана).
    pub ladders: Vec<Ladder>,
    /// Люки в мостовой (вход в подвал или сток).
    pub hatches: Vec<StreetHatch>,
}

/// Зона улицы: место на плане с полом на одной высоте.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    /// Id зоны.
    pub id: String,
    /// Прямоугольник зоны на плане.
    pub rect: Rect,
    /// Высота пола зоны, м.
    pub elevation: f32,
    /// Поверхность пола.
    pub surface: Surface,
    /// Вид зоны.
    pub kind: ZoneKind,
    /// Что под полом зоны: сплошная опора, плита над открытым местом или ничего (пол строит
    /// здание или блок).
    pub support: ZoneSupport,
    /// Толщина плиты, м. Обязательна ровно при `support = "slab"`.
    pub slab_thickness: Option<f32>,
}

/// Что строит сборщик под полом зоны («Кто строит землю»). Вне зон и зданий — пустота.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneSupport {
    /// Сплошная коробка от `level.toml base_y` до `elevation`: земля, набережная, стена.
    Solid,
    /// Плита толщиной `slab_thickness` под полом, под ней открытое место (терраса над аркадой).
    Slab,
    /// Ничего: зона только описывает поверхность, высоту и вид для `zone_at` и `surface_at`, а пол
    /// под ней строит здание (крыша, плита балкона или террасы) или блок.
    None,
}

/// Вид зоны улицы.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneKind {
    /// Улица, проулок, площадь.
    Street,
    /// Двор.
    Yard,
    /// Крыша, по которой ходят (охрана на крыше).
    Roof,
    /// Верх стены.
    Wall,
}

/// Блок — коробка геометрии: стена, ящик, причал, навес, плита балкона. Одна схема у уличных
/// блоков и у блоков здания.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    /// Id блока; у блока здания — `<здание>.<местный>`.
    pub id: String,
    /// Угол с наименьшими координатами.
    pub min: Point,
    /// Угол с наибольшими координатами.
    pub max: Point,
    /// Поверхность верха. Можно ли встать на верх, решают геометрия и правила перемещения, флага
    /// нет (скрытых запретов лазания нет).
    pub surface: Surface,
}

/// Вода: любая вода прячет тело, охрана в неё не заходит.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Water {
    /// Id воды; у воды здания — `<здание>.<местный>`.
    pub id: String,
    /// Прямоугольник воды на плане.
    pub rect: Rect,
    /// Высота поверхности воды, м.
    pub surface_y: f32,
    /// Глубина от поверхности до дна, м.
    pub depth: f32,
    /// Выходы из воды — точки на кромке, где можно выбраться. К ним идут погоня и облава.
    /// Хотя бы один.
    pub exits: Vec<Point>,
}

/// Уличная лестница или пандус, по которым ходят. Ступени и пандус строит сборщик между `bottom`
/// и `top`. Подъём одной ступени не выше предельной ступени игрока (`player.toml [steps]`), уклон
/// пандуса не круче предела пола (`abilities.toml [ledge] floor_min_normal_y`).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StreetStair {
    /// Id лестницы.
    pub id: String,
    /// Ступени или пандус.
    pub kind: StreetStairKind,
    /// Середина нижнего края, м. Лежит в границах уровня.
    pub bottom: Point,
    /// Середина верхнего края, м; выше `bottom`. Лежит в границах уровня.
    pub top: Point,
    /// Ширина поперёк подъёма, м.
    pub width: f32,
    /// Число ступеней. Обязательно ровно у `steps`.
    pub step_count: Option<u32>,
}

/// Вид уличной лестницы.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StreetStairKind {
    /// Ступени.
    Steps,
    /// Пандус — ровный наклон без ступеней.
    Ramp,
}

/// Лестница, по которой лезут руками: стремянка, лестница к люку, пожарная. Охрана по ним
/// не ходит.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Ladder {
    /// Id лестницы; у лестницы здания — `<здание>.<местный>`.
    pub id: String,
    /// Вид лестницы.
    pub kind: LadderKind,
    /// Низ лестницы (у ступеней).
    pub bottom: Point,
    /// Верх лестницы.
    pub top: Point,
    /// Куда обращена лестница (сторона, с которой на неё встают).
    pub facing: Facing,
    /// Поверхность ступеней: у пожарной — `metal`.
    pub surface: Surface,
    /// Id окон-входов, у которых на лестнице есть площадка.
    pub landings: Vec<String>,
}

/// Вид лестницы.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LadderKind {
    /// Стремянка.
    Step,
    /// Лестница к люку.
    Hatch,
    /// Пожарная лестница на фасаде.
    FireEscape,
}

/// Люк в мостовой: ведёт в комнату здания (подвал) или в зону.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StreetHatch {
    /// Id люка.
    pub id: String,
    /// Середина люка на мостовой. Лежит в зоне вида `street` или `yard`.
    pub position: Point,
    /// Размер проёма `[x, z]`, м.
    pub size: [f32; 2],
    /// Куда ведёт: id комнаты здания или id зоны.
    pub leads_to: String,
    /// Id ключа из `placement.toml`, если люк заперт.
    pub locked: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// lights.toml
// ---------------------------------------------------------------------------------------------

/// `lights.toml` — все источники света, которые влияют на стелс. В сценах интерьеров своих
/// источников нет.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LightsFile {
    /// Источники света.
    pub lights: Vec<Light>,
}

/// Источник света.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    /// Id источника.
    pub id: String,
    /// Id пресета лампы: числа света — `lamps.toml`, вид — ресурс `LampPreset` с тем же именем.
    pub preset: String,
    /// Где лампа, м.
    pub position: Point,
    /// Зона улицы, где висит лампа. Ровно одно из `in_zone` и `in_room`.
    pub in_zone: Option<String>,
    /// Комната здания, где висит лампа. Ровно одно из `in_zone` и `in_room`.
    pub in_room: Option<String>,
}
