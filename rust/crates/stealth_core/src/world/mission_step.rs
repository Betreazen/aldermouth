//! Миссия и испытание в такте мира (М17): старт по данным уровня и шаг в конце
//! такта. Без миссии такт не меняется: шаг ничего не делает, события и сохранение прежние.
//!
//! Порядок кадра в игре (`process_physics_priority`): `Player` (−3) делает шаг и отчёт тела
//! (`report_player_pose`), затем `WorldHost` (−2) — такт, в конце которого шаг миссии. Цель «дойти»
//! видит тело из отчёта этого кадра. Отчёт без шага отвергается (`WorldError::PlayerNotStepped`),
//! а такт без отчёта ядро не запрещает (стенды, кадры до связи игрока). Поэтому тело — разовое:
//! шаг миссии забирает его, и такт без отчёта в своём кадре не засчитывает зону по телу прошлого
//! кадра (тест `tick_without_body_report_does_not_use_stale_body`).
//!
//! Испытание: в конце такта сначала проверяется провал (счётчики по событиям такта, условия
//! из данных, время); провал сильнее успеха в том же такте, и миссия тогда уже не шагает. Без
//! провала шагает миссия, её завершение — успех. Пока идёт рывок, успех ждёт его прибытия, а провал
//! проверяется как обычно: время, вышедшее за рывок, или исход `fall` в такте прибытия делают
//! выполненную миссию провалом. После итога миссия и счётчики замирают.

use glam::Vec3;

use super::perception_input::agent_of;
use super::{ContentId, PlayerMode, TraversePath, World, WorldError};
use crate::awareness::AwarenessState;
use crate::challenge::{Challenge, ChallengeState, ChallengeView};
use crate::mission::{Mission, MissionState, MissionView, PlayerCapsule};

impl World {
    /// Начинает миссию: цели находят своих агентов (агенты уже в мире), цели без `requires`
    /// открываются сразу — события `ObjectiveChanged` уходят с ближайшей выдачей. Повторный старт
    /// и цель, которой нет среди агентов, — ошибка; миссия тогда не начинается.
    ///
    /// Цели решаются по состоянию мира, а триггеры — по событиям тактов после старта. Поэтому
    /// агент, убитый до старта, сразу закрывает цель-устранение, но триггер `agent_down` по нему
    /// не срабатывает (тест `target_killed_before_start_closes_objective_but_fires_no_trigger`).
    pub fn start_mission(&mut self, mission: Mission) -> Result<(), WorldError> {
        if self.mission.is_some() {
            return Err(WorldError::MissionAlreadyStarted);
        }
        let mut state = MissionState::new(mission, &self.agents)?;
        let events = state.step(&[], self.mission_view(self.player_body));
        self.mission = Some(state);
        let tick = self.clock.tick();
        for event in events {
            self.events.push(tick, event);
        }
        Ok(())
    }

    /// Начинает испытание: его миссию ([`Self::start_mission`]) и счёт с этого момента. Мир должен
    /// быть создан с зерном испытания (`World::new(…, challenge.seed)`), иначе прогоны не сравнимы —
    /// `WorldError::ChallengeSeedMismatch`. Повторный старт — `MissionAlreadyStarted`.
    pub fn start_challenge(&mut self, challenge: Challenge) -> Result<(), WorldError> {
        if self.seed() != challenge.seed {
            return Err(WorldError::ChallengeSeedMismatch {
                challenge: challenge.id,
                world: self.seed().0,
                expected: challenge.seed.0,
            });
        }
        self.start_mission(challenge.mission)?;
        let now = self.clock.world_time();
        self.challenge = Some(ChallengeState::new(challenge.id, challenge.rules, now));
        Ok(())
    }

    /// Состояние миссии; `None` — миссия не начата.
    pub fn mission(&self) -> Option<&MissionState> {
        self.mission.as_ref()
    }

    /// Состояние испытания; `None` — идёт не испытание.
    pub fn challenge(&self) -> Option<&ChallengeState> {
        self.challenge.as_ref()
    }

    /// Шаг миссии в конце такта: события такта — с номера `first` в очереди. Тело игрока из
    /// отчёта этого кадра забирается и в следующий такт не переходит.
    pub(super) fn step_mission(&mut self, first: usize) {
        let body = self.player_body.take();
        if !self.challenge_allows_mission(first) {
            return;
        }
        let Some(mut state) = self.mission.take() else {
            return;
        };
        let events = state.step(self.events.pending_since(first), self.mission_view(body));
        let completed = state.is_completed();
        self.mission = Some(state);
        let tick = self.clock.tick();
        for event in events {
            self.events.push(tick, event);
        }
        if completed {
            self.finish_challenge_by_mission();
        }
    }

    /// Провал испытания в этом такте. `false` — миссия больше не шагает: испытание кончилось
    /// раньше или провалилось сейчас. Без испытания — `true`.
    fn challenge_allows_mission(&mut self, first: usize) -> bool {
        let player = self.player_support.take();
        let Some(mut challenge) = self.challenge.take() else {
            return true;
        };
        let finished = if challenge.is_finished() {
            None
        } else {
            let awareness = if challenge.watches_awareness() {
                self.awareness_of_living()
            } else {
                Vec::new()
            };
            let view = ChallengeView {
                now: self.clock.world_time(),
                awareness: &awareness,
                player,
            };
            challenge.check_failure(self.events.pending_since(first), &view)
        };
        let allows = !challenge.is_finished();
        self.challenge = Some(challenge);
        if let Some(event) = finished {
            self.events.push(self.clock.tick(), event);
        }
        allows
    }

    /// Миссия испытания выполнена: успех, если итога ещё не было. Пока идёт рывок, успех ждёт его
    /// конца: тело пролетает область по пути, а рывок — действие испытания, и его исход
    /// (`BlinkFinished` такта прибытия) должен попасть в счётчики раньше итога.
    fn finish_challenge_by_mission(&mut self) {
        if matches!(
            self.player.mode(),
            PlayerMode::Traverse {
                path: TraversePath::Blink { .. },
                ..
            }
        ) {
            return;
        }
        let now = self.clock.world_time();
        let Some(event) = self.challenge.as_mut().and_then(|c| c.succeed(now)) else {
            return;
        };
        self.events.push(self.clock.tick(), event);
    }

    /// Осведомлённость живых агентов по порядку появления.
    fn awareness_of_living(&self) -> Vec<(&ContentId, AwarenessState)> {
        self.observers
            .iter()
            .filter_map(|o| {
                let agent = self.agents.get(agent_of(o.id))?;
                Some((agent.content(), o.mind.snapshot().state))
            })
            .collect()
    }

    /// Тело игрока из отчёта кадра для цели «дойти»: ступни и рост стойки этого кадра.
    pub(super) fn remember_player_body(&mut self, feet: Vec3) {
        let body = &self.tuning.player.body;
        self.player_body = Some(PlayerCapsule {
            feet,
            radius: body.radius,
            height: body.height(self.player.crouching()),
        });
    }

    fn mission_view(&self, player: Option<PlayerCapsule>) -> MissionView<'_> {
        MissionView {
            agents: &self.agents,
            player,
        }
    }
}
