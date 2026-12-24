//! `buildings/<id>.toml` — одно здание. Файл здания — будущая единица подгрузки.

use serde::{Deserialize, Serialize};

use super::{Block, Facing, Ladder, Point, Rect, Side, Surface, Water};

/// Одно здание: пятно, этажи, крыша, оболочка, интерьер, входы, двери, комнаты, лестницы.
/// Имя файла совпадает с `id`: `buildings/mansion.toml` → `id = "mansion"`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingFile {
    /// Id здания — приставка id всех его сущностей (`mansion.v13`).
    pub id: String,
    /// Внутрь можно попасть. Тогда у здания есть сцена интерьера `interior`.
    pub enterable: bool,
    /// Пятно здания на плане; без поворота.
    pub footprint: Rect,
    /// Отметка основания, м. У галереи на столбах этажи начинаются выше.
    pub ground: f32,
    /// Сцена интерьера (`res://levels/<уровень>/interiors/<id>.tscn`). Есть ровно у
    /// входимых зданий.
    pub interior: Option<String>,
    /// Оболочка: стиль фасада, материал, толщина наружных стен.
    pub shell: Shell,
    /// Крыша.
    pub roof: Roof,
    /// Этажи по возрастанию номера, без наложений по высоте.
    pub levels: Vec<Storey>,
    /// Входы снаружи: двери, проёмы, окна, балконы, люки, лазы.
    pub entrances: Vec<Entrance>,
    /// Все двери здания, включая внутренние: у двери есть шум, замок, ключ и проход охраны.
    pub doors: Vec<Door>,
    /// Комнаты. По ним ядро знает этаж и поверхность под ногами (`room_at`, `surface_at`).
    pub rooms: Vec<Room>,
    /// Пустоты в перекрытиях: атриум, двор-колодец, проём тали, световой фонарь.
    pub voids: Vec<Void>,
    /// Лестницы и пандусы, по которым ходит и охрана.
    pub stairs: Vec<Stair>,
    /// Всё, по чему лезут руками, включая стремянки внутри. Охрана по ним не ходит.
    pub ladders: Vec<Ladder>,
    /// Блоки, пристроенные к зданию: навесы, портики, плиты балконов, дорожки по скатам, балки.
    pub blocks: Vec<Block>,
    /// Вода внутри здания (бассейн лодочного сарая).
    pub water: Vec<Water>,
    /// Люкарны: слуховые окна на скатной крыше.
    pub dormers: Vec<Dormer>,
}

/// Оболочка здания.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Shell {
    /// Стиль фасада (набор модулей сборщика), например `warehouse`.
    pub style: String,
    /// Материал стен, например `brick`.
    pub material: String,
    /// Толщина наружных стен, м. Из неё выходит глубина ниши окна.
    pub wall_thickness: f32,
}

/// Крыша здания.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Roof {
    /// Вид крыши. Ходимость ската — по уклону из настроек.
    pub kind: RoofKind,
    /// Высота крыши (верх кровли), мировая, м.
    pub height: f32,
    /// Поверхность кровли.
    pub surface: Surface,
}

/// Вид крыши.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RoofKind {
    /// Плоская.
    Flat,
    /// Скатная.
    Pitched,
}

/// Этаж здания. В файле — `[[levels]]`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Storey {
    /// Номер этажа: `1` — уровень земли, `0` — подвал.
    pub index: u32,
    /// Отметка пола этажа, мировая, м.
    pub elevation: f32,
    /// Высота этажа от пола до пола следующего, м.
    pub height: f32,
    /// Пятно частичного этажа (надстройка, кровельная будка, башня). Нет — этаж на всё пятно
    /// здания. Есть — этаж занимает только этот прямоугольник внутри пятна; входы, комнаты и
    /// пустоты этажа проверяются по нему.
    pub footprint: Option<Rect>,
}

/// Вход в здание.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Entrance {
    /// Id входа (`<здание>.<местный>`, например `mansion.v13`).
    pub id: String,
    /// Вид входа.
    pub kind: EntranceKind,
    /// Номер этажа, на котором вход.
    pub level: u32,
    /// Сторона здания. Вход лежит на этой грани пятна (своего этажа).
    pub side: Side,
    /// Низ проёма (порог или подоконник), середина по ширине.
    pub base: Point,
    /// Ширина × высота проёма, м. Проём во всю сторону — ширина равна длине грани.
    pub size: [f32; 2],
    /// Комната этого здания, куда ведёт вход.
    pub leads_to: String,
    /// Дверь из `[[doors]]` этого здания. Обязательна у `door` и `balcony`.
    pub door: Option<String>,
    /// Глубина плиты балкона, м (плиту строит сборщик). Только у `balcony`, и у него обязательна.
    pub depth: Option<f32>,
}

/// Вид входа.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EntranceKind {
    /// Дверь.
    Door,
    /// Открытый проём без двери (сторона галереи, ворота без створок).
    Opening,
    /// Окно; лезут в приседе.
    Window,
    /// Балконная дверь с плитой балкона.
    Balcony,
    /// Люк.
    Hatch,
    /// Выход на крышу.
    Roof,
    /// Лаз (сток, дыра): только в приседе.
    Crawl,
    /// Вход с лестницы.
    Ladder,
}

/// Дверь — снаружи или внутри здания.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Door {
    /// Id двери (`<здание>.<местный>`).
    pub id: String,
    /// Низ проёма двери (порог), середина по ширине.
    pub base: Point,
    /// Ширина × высота, м.
    pub size: [f32; 2],
    /// Куда обращена лицевая сторона.
    pub facing: Facing,
    /// Ключ из `placement.toml [[keys]]`. Нет — дверь не заперта.
    pub key: Option<String>,
}

/// Комната.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    /// Id комнаты (`<здание>.<местный>`).
    pub id: String,
    /// Номер этажа.
    pub level: u32,
    /// Высота пола, мировая, м. У галереи или антресоли внутри этажа своя (например, 2,8).
    pub floor_y: f32,
    /// Прямоугольник комнаты на плане.
    pub rect: Rect,
    /// Поверхность пола.
    pub surface: Surface,
}

/// Пустота в перекрытиях: полов этажей выше `from_level` до `to_level` включительно в этом
/// прямоугольнике нет.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Void {
    /// Id пустоты (`<здание>.<местный>`).
    pub id: String,
    /// Прямоугольник пустоты на плане.
    pub rect: Rect,
    /// Пустота над этим этажом…
    pub from_level: u32,
    /// …до этого. Номер на единицу выше верхнего этажа — крыша.
    pub to_level: u32,
    /// Вырез кровли: обязателен, если пустота доходит до крыши, иначе запрещён.
    pub roof_cap: Option<RoofCap>,
}

/// Чем закрыт вырез кровли над пустотой.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RoofCap {
    /// Открыт или застеклён.
    pub kind: RoofCapKind,
    /// Высота бортика вокруг выреза над кровлей, м.
    pub curb_height: f32,
}

/// Вид выреза кровли.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RoofCapKind {
    /// Открыт (двор-колодец).
    Open,
    /// Световой фонарь (стекло).
    Skylight,
}

/// Лестница или пандус, по которым ходит и охрана.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Stair {
    /// Id лестницы (`<здание>.<местный>`).
    pub id: String,
    /// Вид лестницы.
    pub kind: StairKind,
    /// С какого этажа.
    pub from_level: u32,
    /// На какой этаж.
    pub to_level: u32,
    /// Низ лестницы.
    pub bottom: Point,
    /// Верх лестницы.
    pub top: Point,
}

/// Вид лестницы для хождения.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StairKind {
    /// Парадная, открытая.
    Open,
    /// Служебная.
    Service,
}

/// Люкарна — слуховое окно на скатной крыше. Сборщик строит её объём вокруг окна-входа.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Dormer {
    /// Id люкарны (`<здание>.<местный>`).
    pub id: String,
    /// Вход вида `window` верхнего этажа этого здания.
    pub entrance: String,
    /// Ширина люкарны, м.
    pub width: f32,
    /// Высота люкарны, м.
    pub height: f32,
    /// Вынос люкарны из ската, м.
    pub depth: f32,
}
