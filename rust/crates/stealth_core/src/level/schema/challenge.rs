//! `challenges/<id>.toml` — испытания уровня («Испытание — миссия с ограничениями»).
//!
//! Испытание — миссия этого же уровня (цели и триггеры — та же схема, что у `mission.toml`) плюс
//! ограничения, условия провала, счёт и зерно мира. Имя файла совпадает с id испытания. Исполняет
//! ядро (`stealth_core::challenge`). Все числа — данные испытания, в коде их нет.

use serde::{Deserialize, Serialize};

use super::{Objective, Point, Start, Trigger};
use crate::traversal::BlinkOutcome;

/// Папка испытаний внутри папки уровня.
pub const CHALLENGES_DIR: &str = "challenges";

/// Файл испытания.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChallengeFile {
    /// Id испытания; совпадает с именем файла (`--challenge=<id>`).
    pub id: String,
    /// Ключ названия испытания в `strings.csv`.
    pub title: String,
    /// Зерно мира (`RunSeed`): при одном зерне и одном вводе итог тот же.
    pub seed: u64,
    /// Где появляется игрок; нет — старт уровня (`level.toml start`).
    pub start: Option<Start>,
    /// Охрана испытания: id охранников `placement.toml`, которые появляются; остальных в
    /// испытании нет вовсе. Нет поля — вся охрана уровня; пустой список — без охраны. Расставляет
    /// Godot (как и старт игрока), проверка — здесь.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guards: Option<Vec<String>>,
    /// Области для целей `reach` (кроме `extraction` из `level.toml`).
    pub areas: Vec<AreaDef>,
    /// Цели — как в `mission.toml`; `area` — `extraction` или id из `areas`.
    pub objectives: Vec<Objective>,
    /// Триггеры — как в `mission.toml`.
    pub triggers: Vec<Trigger>,
    /// Время и потолки счётчиков действий.
    pub limits: Limits,
    /// Условия провала, кроме исчерпанных ограничений.
    pub fail: Vec<FailWhen>,
    /// Формула счёта.
    pub score: ScoreFile,
}

/// Область уровня: коробка в мировых координатах.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AreaDef {
    /// Id области; не `extraction` (это имя занято коробкой `level.toml`).
    pub id: String,
    /// Нижний угол коробки.
    pub min: Point,
    /// Верхний угол коробки.
    pub max: Point,
}

/// Ограничения испытания. Счётчик без потолка (`None`) не ограничен. Потолок `N` значит «не больше
/// `N`»: провал — на действии `N + 1`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Время на испытание, с мира: дошло — провал «время вышло».
    pub time_s: f64,
    /// Рывков телепорта (`BlinkFinished`). `0` — телепорт запрещён.
    pub blinks: Option<u32>,
    /// Нажатий устранения впустую (`TakedownRefused`; нажатие без жертвы — не попытка).
    pub wasted_presses: Option<u32>,
    /// Устранений игроком (`AgentDown` от игрока).
    pub takedowns: Option<u32>,
}

/// Условие провала: поле `when` — вид, остальные поля — параметры.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(tag = "when", rename_all = "snake_case", deny_unknown_fields)]
pub enum FailWhen {
    /// Любой живой агент дошёл до уровня внимания `level` (на конец такта).
    Awareness { level: AwarenessLevel },
    /// Рывок телепорта кончился исходом `outcome`.
    BlinkOutcome { outcome: BlinkOutcome },
    /// После первого рывка игрок стоит на опоре не выше высоты старта + `above_start` м (И3:
    /// «упал на землю» любым способом — падение после рывка, отпускание виса, сход с края). Высота
    /// старта — ступни в первом кадре испытания.
    LandedLow { above_start: f64 },
}

/// Уровень внимания по имени порога в `perception.toml [profiles.*.awareness] <имя>_threshold`.
/// Число берётся из профиля агента: состояние осведомлённости меняется ровно на этом пороге.
/// Порядок вариантов — порядок уровней: `suspicious` ниже `alert`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AwarenessLevel {
    /// `suspicious_threshold`: «что-то заметил, идёт проверить».
    Suspicious,
    /// `alert_threshold`: тревога или поиск.
    Alert,
}

/// Счёт: `max(0, base + Σ k · метрика)`. Языка выражений нет: метрики — перечисление ядра.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScoreFile {
    /// Начальный счёт.
    pub base: f64,
    /// Слагаемые; метрика — не больше одного раза.
    pub terms: Vec<ScoreTerm>,
}

/// Слагаемое счёта: `k · метрика`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScoreTerm {
    pub metric: ScoreMetric,
    pub k: f64,
}

/// Метрика испытания для счёта.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoreMetric {
    /// Время от старта испытания до итога, с мира.
    TimeS,
    /// Рывков телепорта.
    Blinks,
    /// Рывков с исходом «встал».
    BlinksStand,
    /// Рывков с исходом «повис».
    BlinksHang,
    /// Рывков с исходом «падает».
    BlinksFall,
    /// Нажатий устранения впустую.
    WastedPresses,
    /// Устранений игроком.
    Takedowns,
}

impl ScoreMetric {
    /// Имя метрики, как в данных и в строке итога JSONL.
    pub const fn key(self) -> &'static str {
        match self {
            Self::TimeS => "time_s",
            Self::Blinks => "blinks",
            Self::BlinksStand => "blinks_stand",
            Self::BlinksHang => "blinks_hang",
            Self::BlinksFall => "blinks_fall",
            Self::WastedPresses => "wasted_presses",
            Self::Takedowns => "takedowns",
        }
    }
}
