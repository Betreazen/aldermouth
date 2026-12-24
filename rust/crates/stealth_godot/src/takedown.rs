//! `TakedownSolver` — одна проверка тихого убийства на физике Godot и коды подсказок и причин.
//!
//! Выбор жертвы с буфером нажатия, грейсом и гистерезисом считает мир ядра в кадре игрока
//! (`WorldHost.report_player_pose`). Здесь остаётся одна проверка без грейса и буфера
//! (`Guard.can_be_taken_down_from`) и коды, которыми GDScript читает подсказку.

use godot::classes::Node3D;
use godot::prelude::*;
use stealth_core::awareness::AwarenessState;
use stealth_core::takedown::{self, Attacker, TakedownBlock, TakedownHint, Victim};

use crate::config::GameConfig;
use crate::convert::to_vec3;
use crate::traversal::GodotSpace;

#[derive(GodotClass)]
#[class(no_init, base = RefCounted)]
pub struct TakedownSolver {
    config: Gd<GameConfig>,
    /// Что закрывает обзор между игроком и жертвой (стены, заборы).
    #[var]
    geometry_mask: u32,
    /// Что мешает игроку встать в позу убийства (геометрия и другие персонажи).
    #[var]
    body_mask: u32,
}

#[godot_api]
impl TakedownSolver {
    #[constant]
    const HINT_NONE: i64 = TakedownHint::NONE_CODE;
    #[constant]
    const HINT_READY: i64 = TakedownHint::READY_CODE;
    #[constant]
    const HINT_BLOCKED: i64 = TakedownHint::BLOCKED_CODE;
    #[constant]
    const BLOCK_TOO_FAR: i64 = TakedownBlock::TooFar.code();
    #[constant]
    const BLOCK_NOT_BEHIND: i64 = TakedownBlock::NotBehind.code();
    #[constant]
    const BLOCK_VICTIM_ALERTED: i64 = TakedownBlock::VictimAlerted.code();
    #[constant]
    const BLOCK_OBSTRUCTED: i64 = TakedownBlock::Obstructed.code();
    #[constant]
    const BLOCK_NO_ROOM: i64 = TakedownBlock::NoRoom.code();
    /// Жертва рядом, но на другой высоте; ниже ли она — `PlayerReportView.takedown_below`.
    #[constant]
    const BLOCK_HEIGHT_GAP: i64 = TakedownBlock::HeightGap.code();
    /// `check`: устранение возможно.
    #[constant]
    const ALLOWED: i64 = 0;
    /// `check`: проверить не удалось (неверный вход или нет пространства физики) — не причина
    /// отказа правила, а ошибка движка, она уже в журнале.
    #[constant]
    const CHECK_FAILED: i64 = -1;

    #[func]
    fn create(config: Gd<GameConfig>, geometry_mask: u32, body_mask: u32) -> Gd<Self> {
        Gd::from_object(Self {
            config,
            geometry_mask,
            body_mask,
        })
    }

    /// Одна проверка тихого убийства одной жертвы — то же правило, что у выбора (ядро,
    /// `takedown::check`): досягаемость, луч «грудь — грудь», тревога, «со спины», место для позы;
    /// взгляд игрока — на жертву. `ALLOWED` — можно, `BLOCK_*` — причина, `CHECK_FAILED` — ошибка
    /// входа или движка. `victim_state` — код `WorldHost.AWARENESS_*`. Вызывать в физическом кадре.
    /// Проверка без грейса и буфера: исход нажатия решает `step`, поэтому на время грейса `check`
    /// строже исхода.
    /// Аргументов много: это снимки игрока и жертвы теми же векторами, что у `step` (словарь был бы
    /// медленнее и без типов).
    #[func]
    #[allow(clippy::too_many_arguments)]
    fn check(
        &self,
        world: Gd<Node3D>,
        attacker_feet: Vector3,
        attacker_chest: Vector3,
        victim_feet: Vector3,
        victim_chest: Vector3,
        victim_forward: Vector3,
        victim_state: i64,
        sliding: bool,
        exclude: Array<Rid>,
    ) -> i64 {
        let Some(state) = AwarenessState::from_code(victim_state) else {
            godot_error!("TakedownSolver.check: неизвестный код состояния {victim_state}");
            return Self::CHECK_FAILED;
        };
        let Some(space) = GodotSpace::new(&world, self.geometry_mask, self.body_mask, exclude)
        else {
            godot_error!("TakedownSolver.check: нет пространства физики");
            return Self::CHECK_FAILED;
        };
        let tuning = self.config.bind().tuning();
        let rules = rules_of(&tuning);
        let attacker = Attacker {
            feet: to_vec3(attacker_feet),
            chest: to_vec3(attacker_chest),
            look: to_vec3(victim_chest - attacker_chest),
            sliding,
        };
        let victim = Victim {
            id: 0,
            feet: to_vec3(victim_feet),
            chest: to_vec3(victim_chest),
            forward: to_vec3(victim_forward),
            state,
        };
        match takedown::check(&space, &rules, &attacker, &victim) {
            Ok(_) => Self::ALLOWED,
            Err(block) => block.code(),
        }
    }
}

/// Правило тихого убийства по настройкам (ядро, `takedown::player_rules`).
fn rules_of(tuning: &stealth_core::GameTuning) -> takedown::TakedownRules<'_> {
    takedown::player_rules(tuning)
}
