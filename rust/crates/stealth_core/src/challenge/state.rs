//! Состояние испытания в `World`: счётчики, итог.

use serde::Serialize;

use super::{ChallengeEnd, ChallengeMetrics, ChallengeRules, DirectorEnd, LimitMetric, score};
use crate::awareness::AwarenessState;
use crate::level::{AwarenessLevel, FailWhen};
use crate::world::{Actor, ContentId, EventRecord, WorldEvent};

/// Погрешность суммы шагов такта, с. Такт мира не фиксированной длины: шаг приходит от движка на
/// каждый такт (`TickDelta`, дельта физики Godot), а к нему добавится масштаб времени, поэтому
/// время испытания — сумма шагов, а не число тактов × шаг. 1800 шагов по 1/60 дают 30 с с ошибкой
/// порядка 1e-12: без допуска время вышло бы на такт позже (тест
/// `time_limit_ends_on_its_tick_despite_float_sum`).
const TIME_EPSILON: f64 = 1e-9;
/// Подъём ступней на земле меньше этого, м, — дрожание опоры, а не набор высоты (`climb_height_m`).
/// Граница шума измерения, не число игры: доли миллиметра от физики, а шаг склона за кадр — см.
const CLIMB_NOISE_M: f32 = 0.005;

/// Что видит испытание в мире на конец такта.
pub(crate) struct ChallengeView<'a> {
    /// Время мира, с.
    pub now: f64,
    /// Осведомлённость живых агентов по порядку появления.
    pub awareness: &'a [(&'a ContentId, AwarenessState)],
    /// Тело игрока из шага этого кадра; `None` — шага не было (стенд, кадры до связи игрока).
    pub player: Option<PlayerSupport>,
}

/// Тело игрока на начало кадра (`World::player_step`): высота ступней, стоит ли на опоре (пол по
/// данным движка после прошлого движения) и режим игрока.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlayerSupport {
    pub feet_y: f32,
    pub on_floor: bool,
    pub phase: PlayerPhase,
}

/// Режим игрока для метрик подъёма: на земле, подъём на уступ, остальное (вис, рывок,
/// подход к жертве, без управления).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlayerPhase {
    Ground,
    Mantle,
    Other,
}

/// Состояние испытания.
#[derive(Debug, Clone, Serialize)]
pub struct ChallengeState {
    id: ContentId,
    #[serde(skip)]
    rules: ChallengeRules,
    started_at: f64,
    metrics: ChallengeMetrics,
    end: Option<ChallengeEnd>,
    /// Высота ступней в первом кадре испытания (условие `landed_low`); `None` — кадра ещё не было.
    start_feet_y: Option<f32>,
    /// Подъёмы игрока без рывка (метрики `mantles`, `climb_height_m`).
    climb: ClimbTrack,
    /// Провал от директора (команда `EndChallenge`) этого такта: команды применяются в начале такта,
    /// итог — в его конце, поэтому в сохранение не попадает.
    #[serde(skip)]
    requested: Option<DirectorEnd>,
}

impl ChallengeState {
    pub(crate) fn new(id: ContentId, rules: ChallengeRules, now: f64) -> Self {
        Self {
            id,
            rules,
            started_at: now,
            metrics: ChallengeMetrics::default(),
            end: None,
            start_feet_y: None,
            climb: ClimbTrack::default(),
            requested: None,
        }
    }

    pub fn id(&self) -> &ContentId {
        &self.id
    }

    pub fn metrics(&self) -> &ChallengeMetrics {
        &self.metrics
    }

    /// Секунды мира от старта испытания до `now`; для идущего испытания (после итога — время итога
    /// в `ChallengeFinished`).
    pub fn elapsed(&self, now: f64) -> f64 {
        now - self.started_at
    }

    /// Итог; `None` — испытание идёт.
    pub fn end(&self) -> Option<&ChallengeEnd> {
        self.end.as_ref()
    }

    pub fn is_finished(&self) -> bool {
        self.end.is_some()
    }

    /// Провал по событиям такта и состоянию мира на его конец. Сначала провал от директора (команда
    /// этого такта), затем события по порядку `seq`
    /// (счётчики, исход рывка): все события такта считаются, причина — первая. Затем внимание
    /// охраны, затем время. `Some` — итог (событие `ChallengeFinished`); после итога — `None`.
    pub(crate) fn check_failure(
        &mut self,
        events: &[EventRecord],
        view: &ChallengeView<'_>,
    ) -> Option<WorldEvent> {
        if self.is_finished() {
            return None;
        }
        let mut end = self
            .requested
            .take()
            .map(|reason| ChallengeEnd::Director { reason });
        for record in events {
            let found = self.count(&record.event);
            end = end.or(found);
        }
        let blinked = events
            .iter()
            .any(|r| matches!(r.event, WorldEvent::BlinkFinished { .. }));
        if let Some(body) = view.player {
            self.climb.step(body, blinked, &mut self.metrics);
        }
        let end = end
            .or_else(|| self.awareness_failure(view.awareness))
            .or_else(|| self.landed_low(view.player))
            .or_else(|| self.time_up(view.now))?;
        Some(self.finish(end, view.now))
    }

    /// Провал от директора (`Command::EndChallenge`): причина итога в конце этого такта, раньше
    /// событий такта — директор решил его в прошлом кадре. Итог уже был или причина уже есть — ничего.
    pub(crate) fn request_end(&mut self, reason: DirectorEnd) {
        if !self.is_finished() && self.requested.is_none() {
            self.requested = Some(reason);
        }
    }

    /// Миссия выполнена: успех, если итога ещё не было.
    pub(crate) fn succeed(&mut self, now: f64) -> Option<WorldEvent> {
        if self.is_finished() {
            return None;
        }
        Some(self.finish(ChallengeEnd::Completed, now))
    }

    /// Счётчики по событию; превышен потолок или исход рывка из `fail` — причина провала.
    fn count(&mut self, event: &WorldEvent) -> Option<ChallengeEnd> {
        let m = &mut self.metrics;
        let metric = match *event {
            WorldEvent::BlinkFinished { outcome, .. } => {
                m.blinks = m.blinks.saturating_add(1);
                let slot = m.blink_outcomes.slot(outcome);
                *slot = slot.saturating_add(1);
                let failing = FailWhen::BlinkOutcome { outcome };
                if !self.over(LimitMetric::Blinks) && self.rules.fail.contains(&failing) {
                    return Some(ChallengeEnd::BlinkOutcome { outcome });
                }
                LimitMetric::Blinks
            }
            WorldEvent::TakedownRefused { reason, .. } => {
                m.wasted_presses = m.wasted_presses.saturating_add(1);
                let slot = m.wasted_by_reason.slot(reason);
                *slot = slot.saturating_add(1);
                LimitMetric::WastedPresses
            }
            WorldEvent::AgentDown {
                by: Some(Actor::Player),
                ..
            } => {
                m.takedowns = m.takedowns.saturating_add(1);
                LimitMetric::Takedowns
            }
            _ => return None,
        };
        self.over(metric).then(|| self.limit_end(metric))
    }

    /// Потолок счётчика из `[limits]`; `None` — не ограничен.
    fn ceiling(&self, metric: LimitMetric) -> Option<u32> {
        let l = &self.rules.limits;
        match metric {
            LimitMetric::Blinks => l.blinks,
            LimitMetric::WastedPresses => l.wasted_presses,
            LimitMetric::Takedowns => l.takedowns,
        }
    }

    /// Счётчик превысил потолок `[limits]`.
    fn over(&self, metric: LimitMetric) -> bool {
        self.ceiling(metric)
            .is_some_and(|max| self.metrics.count(metric) > max)
    }

    /// Причина превышения: потолок 0 — запрет (`forbidden_*`), больше 0 — `limit_*`.
    fn limit_end(&self, metric: LimitMetric) -> ChallengeEnd {
        if self.ceiling(metric) == Some(0) {
            ChallengeEnd::Forbidden { metric }
        } else {
            ChallengeEnd::Limit { metric }
        }
    }

    /// После первого рывка тело на опоре не выше старта + `above_start`. Первый кадр с телом
    /// задаёт высоту старта и сам не проверяется.
    fn landed_low(&mut self, player: Option<PlayerSupport>) -> Option<ChallengeEnd> {
        let body = player?;
        let Some(start) = self.start_feet_y else {
            self.start_feet_y = Some(body.feet_y);
            return None;
        };
        if !body.on_floor || self.metrics.blinks == 0 {
            return None;
        }
        let low = |above: f64| f64::from(body.feet_y) <= f64::from(start) + above;
        self.rules.fail.iter().find_map(|when| match *when {
            FailWhen::LandedLow { above_start } if low(above_start) => {
                Some(ChallengeEnd::LandedLow)
            }
            _ => None,
        })
    }

    /// Есть ли в `fail` условие по вниманию охраны: без него состояние охраны не собирается.
    pub(crate) fn watches_awareness(&self) -> bool {
        self.rules
            .fail
            .iter()
            .any(|w| matches!(w, FailWhen::Awareness { .. }))
    }

    /// Первый по порядку появления живой агент, дошедший до уровня внимания из `fail`; причина —
    /// высший из достигнутых им уровней, а не первый по порядку файла.
    fn awareness_failure(
        &self,
        awareness: &[(&ContentId, AwarenessState)],
    ) -> Option<ChallengeEnd> {
        awareness.iter().find_map(|&(agent, state)| {
            let level = self
                .rules
                .fail
                .iter()
                .filter_map(|when| match *when {
                    FailWhen::Awareness { level } if reached(state, level) => Some(level),
                    _ => None,
                })
                .max()?;
            Some(ChallengeEnd::Awareness {
                agent: agent.clone(),
                level,
            })
        })
    }

    fn time_up(&self, now: f64) -> Option<ChallengeEnd> {
        (now - self.started_at >= self.rules.limits.time_s - TIME_EPSILON)
            .then_some(ChallengeEnd::TimeUp)
    }

    /// Итог испытания. Счёт — только у успеха: провал даёт 0 (число, формат итога один), его
    /// метрики пишутся полностью. Правило здесь, а не у писателя трека: экран итога и строка JSONL
    /// берут один и тот же итог ядра.
    fn finish(&mut self, end: ChallengeEnd, now: f64) -> WorldEvent {
        let time_s = now - self.started_at;
        let success = end.success();
        let score = if success {
            score(&self.rules.score, &self.metrics, time_s)
        } else {
            0.0
        };
        let event = WorldEvent::ChallengeFinished {
            challenge: self.id.clone(),
            success,
            end: end.clone(),
            time_s,
            score,
            metrics: self.metrics,
        };
        self.end = Some(end);
        event
    }
}

/// Состояние осведомлённости дошло до уровня: `suspicious` — любое, кроме спокойного (подозрение
/// дошло до `suspicious_threshold`), `alert` — тревога или поиск (подозрение дошло до
/// `alert_threshold`; поиск без тревоги начинается на этом пороге).
const fn reached(state: AwarenessState, level: AwarenessLevel) -> bool {
    match level {
        AwarenessLevel::Suspicious => !matches!(state, AwarenessState::Unaware),
        AwarenessLevel::Alert => {
            matches!(state, AwarenessState::Alerted | AwarenessState::Searching)
        }
    }
}

/// Подъёмы без рывка по телу игрока на начало кадра (И3): набор высоты ступней на земле
/// (`climb_height_m`) и вход в подъём на уступ (`mantles`).
///
/// Считается всё, чем ступни на земле оказались выше, чем в прошлый раз на земле, без рывка между:
/// - подъём на уступ с земли (он же даёт `mantles`);
/// - автоподъём тела на ступень (`plan_step_up` в шаге движения);
/// - лестницы и склоны;
/// - подъём из виса без рывка, в том числе вис после спуска с края (`Lower`): из такого виса
///   подъём на уступ тоже даёт `mantles`.
///
/// Не считается: всё после рывка до следующего кадра на земле (высота рывка, вис после него и подъём
/// из этого виса), падение и спуск (набор от них не убывает), дрожание опоры меньше `CLIMB_NOISE_M`.
///
/// Подъём на уступ длится много кадров (`mantle` в `abilities.toml` — доли секунды при 60 Гц),
/// поэтому вход в него виден в теле на начало кадра; счёт — кадром позже начала. В слепок
/// состояния (`Serialize`, отладка и телеметрия) поле входит намеренно.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
struct ClimbTrack {
    /// Опорная высота ступней на земле: от неё меряется подъём; `None` — кадра на земле ещё не было.
    ground_y: Option<f32>,
    /// После последнего кадра на земле был рывок.
    blinked: bool,
    /// В прошлом кадре с телом шёл подъём на уступ.
    mantling: bool,
}

impl ClimbTrack {
    fn step(&mut self, body: PlayerSupport, blinked: bool, m: &mut ChallengeMetrics) {
        self.blinked |= blinked;
        let mantling = body.phase == PlayerPhase::Mantle;
        if mantling && !self.mantling && !self.blinked {
            m.mantles = m.mantles.saturating_add(1);
        }
        self.mantling = mantling;
        if body.phase != PlayerPhase::Ground || !body.on_floor {
            return;
        }
        let y = body.feet_y;
        match self.ground_y {
            Some(base) if !self.blinked => {
                // Подъём меньше порога копится от опорной высоты, а не пропадает: медленный склон
                // считается, дрожание опоры на ровном месте — нет.
                let rise = y - base;
                if rise >= CLIMB_NOISE_M {
                    m.climb_height_m += f64::from(rise);
                    self.ground_y = Some(y);
                } else if rise < 0.0 {
                    self.ground_y = Some(y);
                }
            }
            _ => self.ground_y = Some(y),
        }
        self.blinked = false;
    }
}
