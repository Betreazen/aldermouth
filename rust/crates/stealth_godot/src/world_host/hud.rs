//! Снимок HUD для Godot (п. 3): состав собирает ядро (`World::hud_snapshot`), здесь
//! только перевод в словарь. HUD читает его раз в кадр.

use godot::prelude::*;
use stealth_core::awareness::AwarenessState;
use stealth_core::world::HudSnapshot;

use super::WorldHost;
use super::dict::nil_or;

/// Имена полей словаря снимка.
mod keys {
    pub const ALERT: &str = "alert";
    pub const ALERT_AGENT: &str = "alert_agent";
    pub const SUSPECT_AGENT: &str = "suspect_agent";
    pub const SUSPECT_DISTANCE: &str = "suspect_distance";
    pub const BLINK_COOLDOWN: &str = "blink_cooldown";
}

/// Снимок мира без мира (до `setup`): тревоги нет, телепорт готов.
const EMPTY: HudSnapshot = HudSnapshot {
    alert: None,
    suspect: None,
    blink_cooldown: 0.0,
};

#[godot_api(secondary)]
impl WorldHost {
    /// Снимок HUD на конец последнего такта: `alert` (`AWARENESS_*`, `AWARENESS_UNAWARE` — тревоги
    /// нет), `alert_agent` (индекс или `null`), `suspect_agent` и `suspect_distance` (ближайший
    /// подозревающий и расстояние до него, м, или `null`), `blink_cooldown` (доля перезарядки
    /// телепорта: 1 — только что, 0 — готов). Мир не меняет. До `setup` — тот же состав, пустой.
    #[func]
    fn hud_snapshot(&self) -> VarDictionary {
        let snapshot = self.world.as_ref().map_or(EMPTY, |w| w.hud_snapshot());
        hud_to_dictionary(&snapshot)
    }
}

fn hud_to_dictionary(snapshot: &HudSnapshot) -> VarDictionary {
    let alert = snapshot.alert;
    let suspect = snapshot.suspect;
    let mut dict = VarDictionary::new();
    dict.set(
        keys::ALERT,
        alert.map_or(AwarenessState::Unaware, |a| a.state).code(),
    );
    dict.set(
        keys::ALERT_AGENT,
        &nil_or(alert.map(|a| i64::from(a.agent.get()))),
    );
    dict.set(
        keys::SUSPECT_AGENT,
        &nil_or(suspect.map(|s| i64::from(s.agent.get()))),
    );
    dict.set(keys::SUSPECT_DISTANCE, &nil_or(suspect.map(|s| s.distance)));
    dict.set(keys::BLINK_COOLDOWN, snapshot.blink_cooldown);
    dict
}
