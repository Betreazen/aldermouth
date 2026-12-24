//! Миссия мира для Godot (М17): старт по данным уровня и константы событий. Цели считает
//! ядро в такте; смена приходит событиями `EV_OBJECTIVE_CHANGED` (`objective` — id цели,
//! `status` — `OBJECTIVE_*`) и `EV_MISSION_COMPLETED` (`mission` — id миссии), их раздаёт
//! `EventRouter`, показывает `MissionDirector`.

use godot::prelude::*;
use stealth_core::challenge::{Challenge, DirectorEnd};
use stealth_core::mission::{Mission, ObjectiveStatus};
use stealth_core::world::RunSeed;

use super::WorldHost;
use super::dict::{Refusal, codes, keys, metrics_to_dictionary};
use crate::config::GameConfig;
use crate::level::LevelData;

#[godot_api(secondary)]
impl WorldHost {
    /// Цель миссии сменила состояние: `objective` (id), `status` (`OBJECTIVE_*`).
    #[constant]
    const EV_OBJECTIVE_CHANGED: i64 = codes::EV_OBJECTIVE_CHANGED;
    /// Все обязательные цели выполнены: `mission` (id).
    #[constant]
    const EV_MISSION_COMPLETED: i64 = codes::EV_MISSION_COMPLETED;
    /// Испытание кончилось: `challenge`, `success`, `reason` (ключ причины), `reason_agent`,
    /// `time_s`, `score`, `metrics` (словарь).
    #[constant]
    const EV_CHALLENGE_FINISHED: i64 = codes::EV_CHALLENGE_FINISHED;
    /// Провал испытания, который решает Godot (`MissionDirector`, переходное): `reason` —
    /// `CHALLENGE_END_*`. Ядро выдаёт `EV_CHALLENGE_FINISHED` с этой причиной; итог уже был — ничего.
    #[constant]
    const CMD_END_CHALLENGE: i64 = codes::CMD_END_CHALLENGE;
    /// Причина `CMD_END_CHALLENGE`: игрока схватили.
    #[constant]
    const CHALLENGE_END_CAUGHT: i64 = DirectorEnd::Caught.code();
    /// Причина `CMD_END_CHALLENGE`: смертельное падение.
    #[constant]
    const CHALLENGE_END_FELL_TO_DEATH: i64 = DirectorEnd::FellToDeath.code();
    /// Цель ждёт целей из `requires`.
    #[constant]
    const OBJECTIVE_LOCKED: i64 = ObjectiveStatus::Locked.code();
    /// Цель открыта.
    #[constant]
    const OBJECTIVE_ACTIVE: i64 = ObjectiveStatus::Active.code();
    /// Цель выполнена.
    #[constant]
    const OBJECTIVE_DONE: i64 = ObjectiveStatus::Done.code();

    /// Начинает миссию уровня из `mission.toml` проверенных данных `level`. Агенты-цели уже должны
    /// быть в мире (`spawn_agent`). Первые `EV_OBJECTIVE_CHANGED` уходят с ближайшей выдачей
    /// событий. `false` — данные не загружены или мир отказал (ошибка в логе).
    #[func]
    fn start_mission(&mut self, level: Gd<LevelData>) -> bool {
        let result = {
            let level = level.bind();
            level
                .core()
                .ok_or_else(Refusal::level_not_loaded)
                .and_then(|data| Mission::from_level(data).map_err(Refusal::from))
        }
        .and_then(|mission| {
            let world = self.world.as_mut().ok_or_else(Refusal::before_setup)?;
            world.start_mission(mission).map_err(Refusal::from)
        });
        let started = result.is_ok();
        self.report_refusal("start_mission", result);
        started
    }

    /// Создаёт мир по настройкам с зерном `seed` — зерном испытания (`challenges/<id>.toml seed`).
    /// Как и `setup`, заменяет прежний мир целиком. Отрицательное зерно — `false` и ошибка в
    /// лог, мир не создаётся.
    #[func]
    fn setup_seeded(&mut self, config: Gd<GameConfig>, seed: i64) -> bool {
        match u64::try_from(seed) {
            Ok(seed) => {
                self.setup_with(config, RunSeed(seed));
                true
            }
            Err(_) => {
                godot_error!("WorldHost: зерно мира {seed} отрицательное");
                false
            }
        }
    }

    /// Зерно мира; −1 — мира нет (до `setup`). Зерно больше `i64::MAX` — тоже −1: из данных такое
    /// не приходит (TOML хранит целые в `i64`).
    #[func]
    fn seed(&self) -> i64 {
        self.world
            .as_ref()
            .and_then(|w| i64::try_from(w.seed().0).ok())
            .unwrap_or(-1)
    }

    /// Начинает испытание `challenge` уровня `level` (`challenges/<id>.toml`): его миссию и счёт.
    /// Мир должен быть создан с зерном испытания (`setup_seeded`), агенты-цели — уже в мире. Итог
    /// придёт событием `EV_CHALLENGE_FINISHED`. `false` — данных нет, испытания нет или мир отказал
    /// (ошибка в логе).
    #[func]
    fn start_challenge(&mut self, level: Gd<LevelData>, challenge: GString) -> bool {
        let result = {
            let level = level.bind();
            level
                .core()
                .ok_or_else(Refusal::level_not_loaded)
                .and_then(|data| {
                    Challenge::from_level(data, &challenge.to_string()).map_err(Refusal::from)
                })
        }
        .and_then(|challenge| {
            let world = self.world.as_mut().ok_or_else(Refusal::before_setup)?;
            world.start_challenge(challenge).map_err(Refusal::from)
        });
        let started = result.is_ok();
        self.report_refusal("start_challenge", result);
        started
    }

    /// Идущее испытание на этот миг: `challenge` (id), `time_s` от старта, `metrics` — словарь
    /// метрик, как в `EV_CHALLENGE_FINISHED`. Для строки итога прерванного прогона (F9, меню,
    /// закрытие окна). Пусто — испытания нет или итог уже был.
    #[func]
    fn challenge_progress(&self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(world) = self.world.as_ref() else {
            return dict;
        };
        let Some(state) = world.challenge().filter(|s| !s.is_finished()) else {
            return dict;
        };
        dict.set(keys::CHALLENGE, state.id().as_str());
        dict.set(keys::TIME_S, state.elapsed(world.clock().world_time()));
        dict.set(keys::METRICS, &metrics_to_dictionary(state.metrics()));
        dict
    }
}
