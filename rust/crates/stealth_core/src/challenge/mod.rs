//! Испытание («Испытание — миссия с ограничениями»): миссия уровня плюс
//! ограничения, условия провала, счёт и зерно мира. Определение — [`Challenge`] из проверенного
//! `challenges/<id>.toml`, состояние в `World` — [`ChallengeState`].
//!
//! Счётчики идут по событиям ядра такта по порядку `seq`: рывки (`BlinkFinished`), нажатия
//! устранения впустую (`TakedownRefused`; нажатие без намеченной жертвы событий не даёт) и
//! устранения игроком (`AgentDown`). Внимание охраны — по состоянию мира на конец такта. Итог —
//! одно событие `ChallengeFinished`; после него миссия и счётчики замирают. Правило «миссия
//! не проваливается тревогой» к испытаниям не относится.

mod build;
mod state;

use serde::{Deserialize, Serialize};

pub use state::ChallengeState;
pub(crate) use state::{ChallengeView, PlayerPhase, PlayerSupport};

use crate::level::{AwarenessLevel, FailWhen, Limits, ScoreFile, ScoreMetric};
use crate::mission::Mission;
use crate::takedown::TakedownBlock;
use crate::traversal::BlinkOutcome;
use crate::world::{ContentId, RunSeed};

/// Определение испытания. Старт игрока (`start` в данных) ставит Godot: тело игрока — узел сцены.
#[derive(Debug, Clone, PartialEq)]
pub struct Challenge {
    /// Id испытания (имя файла `challenges/<id>.toml`).
    pub id: ContentId,
    /// Цели и триггеры испытания; id миссии — id испытания.
    pub mission: Mission,
    /// Зерно мира: мир испытания создаётся с ним (`World::new`), иначе старт отвергается.
    pub seed: RunSeed,
    pub rules: ChallengeRules,
}

/// Ограничения, провал и счёт — из проверенных данных.
#[derive(Debug, Clone, PartialEq)]
pub struct ChallengeRules {
    /// Время и потолки счётчиков.
    pub limits: Limits,
    /// Условия провала по порядку файла.
    pub fail: Vec<FailWhen>,
    /// Формула счёта.
    pub score: ScoreFile,
}

/// Чем кончилось испытание.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "end", rename_all = "snake_case")]
pub enum ChallengeEnd {
    /// Все обязательные цели выполнены.
    Completed,
    /// Вышло время.
    TimeUp,
    /// Счётчик превысил потолок из `[limits]` (потолок больше 0).
    Limit { metric: LimitMetric },
    /// Запрещённое действие (потолок 0): провал на первом нарушении.
    Forbidden { metric: LimitMetric },
    /// После первого рывка игрок встал на опору у высоты старта (И3).
    LandedLow,
    /// Агент `agent` дошёл до уровня внимания `level`.
    Awareness {
        agent: ContentId,
        level: AwarenessLevel,
    },
    /// Рывок кончился исходом `outcome`.
    BlinkOutcome { outcome: BlinkOutcome },
    /// Провал, который решает Godot (`MissionDirector`), пришёл командой `EndChallenge`.
    Director { reason: DirectorEnd },
}

/// Провал испытания, который пока решает Godot (переходное): с ним смерть станет
/// загрузкой сохранения, а «пойман» исчезнет вместе с боем.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectorEnd {
    /// Охранник схватил игрока.
    Caught,
    /// Смертельное падение.
    FellToDeath,
}

impl DirectorEnd {
    /// Код для Godot (`WorldHost.CHALLENGE_END_*`). Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Caught => 0,
            Self::FellToDeath => 1,
        }
    }

    /// Причина по коду из Godot. `None` — неизвестный код.
    pub const fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Caught),
            1 => Some(Self::FellToDeath),
            _ => None,
        }
    }

    /// Ключ причины итога: `caught`, `fell_to_death`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Caught => "caught",
            Self::FellToDeath => "fell_to_death",
        }
    }
}

impl ChallengeEnd {
    /// Успех ли это.
    pub const fn success(&self) -> bool {
        matches!(self, Self::Completed)
    }

    /// Ключ причины для показа и строки итога: `completed`, `time_up`, `limit_blinks`,
    /// `awareness_suspicious`, `blink_fall` и т. п. Текст — ключ `strings.csv`
    /// `CHALLENGE_END_<КЛЮЧ>`.
    pub fn key(&self) -> String {
        match self {
            Self::Completed => "completed".to_owned(),
            Self::TimeUp => "time_up".to_owned(),
            Self::Limit { metric } => format!("limit_{}", metric.key()),
            Self::Forbidden { metric } => format!("forbidden_{}", metric.action()),
            Self::LandedLow => "landed_low".to_owned(),
            Self::Awareness { level, .. } => format!("awareness_{}", awareness_key(*level)),
            Self::BlinkOutcome { outcome } => format!("blink_{}", outcome_key(*outcome)),
            Self::Director { reason } => reason.key().to_owned(),
        }
    }
}

/// Счётчик с потолком в `[limits]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitMetric {
    Blinks,
    WastedPresses,
    Takedowns,
}

impl LimitMetric {
    /// Имя счётчика, как в `[limits]` и в ключе причины `limit_<имя>`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Blinks => "blinks",
            Self::WastedPresses => "wasted_presses",
            Self::Takedowns => "takedowns",
        }
    }

    /// Действие счётчика в ключе запрета `forbidden_<действие>`: `blink`, `wasted_press`,
    /// `takedown`.
    pub const fn action(self) -> &'static str {
        match self {
            Self::Blinks => "blink",
            Self::WastedPresses => "wasted_press",
            Self::Takedowns => "takedown",
        }
    }
}

/// Метрики испытания для счёта и строки итога. Структуры фиксированные: порядок полей и их состав
/// не зависят от хода игры.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ChallengeMetrics {
    /// Рывков телепорта.
    pub blinks: u32,
    /// Рывки по исходам.
    pub blink_outcomes: BlinkCounts,
    /// Нажатий устранения впустую (одна попытка на окно буфера).
    pub wasted_presses: u32,
    /// Нажатия впустую по причинам отказа.
    pub wasted_by_reason: RefusalCounts,
    /// Устранений игроком.
    pub takedowns: u32,
    /// Подъёмов на уступ без рывка (обход трассы пешком виден в журнале).
    pub mantles: u32,
    /// Набор высоты ступней без рывка, м: подъёмы на уступ, автоподъём на ступень, лестницы и склоны,
    /// подъём из виса без рывка (и после спуска с края); после рывка до земли, падение и
    /// дрожание опоры не считаются (`ClimbTrack` в `state.rs`).
    /// `f64` — поэтому у метрик нет `Eq`, сравнения только через `PartialEq`.
    pub climb_height_m: f64,
}

/// Рывки по исходам.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlinkCounts {
    pub stand: u32,
    pub hang: u32,
    pub fall: u32,
}

/// Отказы устранения по причинам (`TakedownBlock`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalCounts {
    pub too_far: u32,
    pub height_gap: u32,
    pub not_behind: u32,
    pub victim_alerted: u32,
    pub obstructed: u32,
    pub no_room: u32,
}

impl ChallengeMetrics {
    /// Значение метрики счёта; `time_s` — время испытания.
    pub fn value(&self, metric: ScoreMetric, time_s: f64) -> f64 {
        match metric {
            ScoreMetric::TimeS => time_s,
            ScoreMetric::Blinks => f64::from(self.blinks),
            ScoreMetric::BlinksStand => f64::from(self.blink_outcomes.stand),
            ScoreMetric::BlinksHang => f64::from(self.blink_outcomes.hang),
            ScoreMetric::BlinksFall => f64::from(self.blink_outcomes.fall),
            ScoreMetric::WastedPresses => f64::from(self.wasted_presses),
            ScoreMetric::Takedowns => f64::from(self.takedowns),
        }
    }

    /// Счётчик с потолком.
    pub const fn count(&self, metric: LimitMetric) -> u32 {
        match metric {
            LimitMetric::Blinks => self.blinks,
            LimitMetric::WastedPresses => self.wasted_presses,
            LimitMetric::Takedowns => self.takedowns,
        }
    }
}

impl BlinkCounts {
    fn slot(&mut self, outcome: BlinkOutcome) -> &mut u32 {
        match outcome {
            BlinkOutcome::Stand => &mut self.stand,
            BlinkOutcome::Hang => &mut self.hang,
            BlinkOutcome::Fall => &mut self.fall,
        }
    }
}

impl RefusalCounts {
    fn slot(&mut self, reason: TakedownBlock) -> &mut u32 {
        match reason {
            TakedownBlock::TooFar => &mut self.too_far,
            TakedownBlock::HeightGap => &mut self.height_gap,
            TakedownBlock::NotBehind => &mut self.not_behind,
            TakedownBlock::VictimAlerted => &mut self.victim_alerted,
            TakedownBlock::Obstructed => &mut self.obstructed,
            TakedownBlock::NoRoom => &mut self.no_room,
        }
    }
}

/// Счёт по формуле данных: `max(0, base + Σ k · метрика)`.
pub fn score(formula: &ScoreFile, metrics: &ChallengeMetrics, time_s: f64) -> f64 {
    let sum = formula.terms.iter().fold(formula.base, |acc, t| {
        acc + t.k * metrics.value(t.metric, time_s)
    });
    sum.max(0.0)
}

const fn awareness_key(level: AwarenessLevel) -> &'static str {
    match level {
        AwarenessLevel::Suspicious => "suspicious",
        AwarenessLevel::Alert => "alert",
    }
}

const fn outcome_key(outcome: BlinkOutcome) -> &'static str {
    match outcome {
        BlinkOutcome::Stand => "stand",
        BlinkOutcome::Hang => "hang",
        BlinkOutcome::Fall => "fall",
    }
}

#[cfg(test)]
mod tests;
