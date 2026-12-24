//! Снимок для HUD, музыки и звука (п. 3): непрерывное, что ядро уже знает. Читается
//! раз в кадр после такта и мир не меняет.
//!
//! Состав сейчас: наивысшая тревога охраны и её источник, ближайший подозревающий и расстояние до
//! него, доля перезарядки телепорта. Освещённости игрока, запаса сил, здоровья, флаконов,
//! тревоги района, следа ищущих и масштаба времени в ядре ещё нет — они войдут в снимок вместе с
//! правилами, которые их ведут.

use glam::Vec3;

use super::{AgentIndex, World};
use crate::abilities::AbilityId;
use crate::awareness::AwarenessState;

/// Снимок кадра.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudSnapshot {
    /// Наивысшая тревога охраны и кто её держит; `None` — вся охрана спокойна (или её нет).
    pub alert: Option<AlertSource>,
    /// Ближайший к игроку подозревающий; `None` — подозревающих нет или игрок ещё не прислан.
    pub suspect: Option<Suspect>,
    /// Доля оставшейся перезарядки телепорта: 1 — только что использован, 0 — готов.
    pub blink_cooldown: f64,
}

/// Источник наивысшей тревоги.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertSource {
    /// Агент с наивысшей тревогой (при равенстве — меньший индекс).
    pub agent: AgentIndex,
    /// Его осведомлённость; никогда не `Unaware`.
    pub state: AwarenessState,
}

/// Ближайший подозревающий и расстояние от игрока до него, м.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Suspect {
    /// Ближайший агент в `Suspicious` (при равенстве — меньший индекс).
    pub agent: AgentIndex,
    /// От цели восприятия игрока до ступней агента, м.
    pub distance: f32,
}

/// Живой агент с восприятием глазами снимка: кто, что знает, где стоит.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Watcher {
    /// Чей это наблюдатель.
    pub(crate) agent: AgentIndex,
    /// Осведомлённость на конец последнего такта.
    pub(crate) state: AwarenessState,
    /// Где стоит (поза агента).
    pub(crate) position: Vec3,
}

/// Сила тревоги для HUD и музыки: подозрение < поиск < тревога. Порядок вариантов
/// `AwarenessState` (коды Godot) другой, поэтому — отдельная шкала.
pub const fn alert_rank(state: AwarenessState) -> u8 {
    match state {
        AwarenessState::Unaware => 0,
        AwarenessState::Suspicious => 1,
        AwarenessState::Searching => 2,
        AwarenessState::Alerted => 3,
    }
}

/// Состав снимка. При равенстве тревоги или расстояния — агент с меньшим индексом (порядок
/// появления): снимок от порядка обхода не зависит.
#[must_use]
pub(crate) fn compose(
    watchers: impl IntoIterator<Item = Watcher>,
    player: Option<Vec3>,
    blink_cooldown: f64,
) -> HudSnapshot {
    let mut alert: Option<AlertSource> = None;
    let mut suspect: Option<Suspect> = None;
    for w in watchers {
        if alert_rank(w.state) > 0 && alert.is_none_or(|a| outranks(&w, &a)) {
            alert = Some(AlertSource {
                agent: w.agent,
                state: w.state,
            });
        }
        let Some(player) = player.filter(|_| w.state == AwarenessState::Suspicious) else {
            continue;
        };
        let distance = player.distance(w.position);
        if suspect.is_none_or(|s| closer(distance, w.agent, &s)) {
            suspect = Some(Suspect {
                agent: w.agent,
                distance,
            });
        }
    }
    HudSnapshot {
        alert,
        suspect,
        blink_cooldown,
    }
}

fn outranks(w: &Watcher, current: &AlertSource) -> bool {
    let (rank, held) = (alert_rank(w.state), alert_rank(current.state));
    rank > held || (rank == held && w.agent < current.agent)
}

fn closer(distance: f32, agent: AgentIndex, current: &Suspect) -> bool {
    distance
        .total_cmp(&current.distance)
        .then(agent.cmp(&current.agent))
        .is_lt()
}

impl World {
    /// Снимок HUD на конец последнего такта (п. 3). Только чтение: мир и потоки ГСЧ не
    /// меняются, поэтому вызов в любой момент не влияет на детерминизм.
    #[must_use]
    pub fn hud_snapshot(&self) -> HudSnapshot {
        let watchers = self.observers.iter().filter_map(|o| {
            let agent = super::agent_of(o.id);
            Some(Watcher {
                agent,
                state: o.mind.snapshot().state,
                position: self.agents.get(agent)?.pose().position,
            })
        });
        let cooldown = self.tuning.abilities.blink.cooldown;
        compose(
            watchers,
            self.targets.player_origin(),
            self.player.cooldown_ratio(AbilityId::Blink, cooldown),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watcher(agent: u32, state: AwarenessState, x: f32) -> Watcher {
        Watcher {
            agent: AgentIndex::new(agent),
            state,
            position: Vec3::new(x, 0.0, 0.0),
        }
    }

    #[test]
    fn calm_or_empty_world_has_no_alert_and_no_suspect() {
        let calm = compose(
            [watcher(0, AwarenessState::Unaware, 1.0)],
            Some(Vec3::ZERO),
            0.0,
        );
        assert_eq!(calm.alert, None);
        assert_eq!(calm.suspect, None);
        assert_eq!(compose([], Some(Vec3::ZERO), 0.25).blink_cooldown, 0.25);
    }

    #[test]
    fn highest_alert_wins_and_names_its_agent() {
        let snap = compose(
            [
                watcher(0, AwarenessState::Suspicious, 1.0),
                watcher(1, AwarenessState::Alerted, 40.0),
                watcher(2, AwarenessState::Searching, 2.0),
            ],
            Some(Vec3::ZERO),
            0.0,
        );
        assert_eq!(
            snap.alert,
            Some(AlertSource {
                agent: AgentIndex::new(1),
                state: AwarenessState::Alerted,
            })
        );
    }

    #[test]
    fn alert_rank_is_suspicion_then_search_then_alarm() {
        let order = [
            AwarenessState::Unaware,
            AwarenessState::Suspicious,
            AwarenessState::Searching,
            AwarenessState::Alerted,
        ];
        for pair in order.windows(2) {
            assert!(alert_rank(pair[0]) < alert_rank(pair[1]), "{pair:?}");
        }
    }

    #[test]
    fn equal_alert_and_distance_pick_lower_index_in_any_order() {
        let a = watcher(3, AwarenessState::Suspicious, 5.0);
        let b = watcher(1, AwarenessState::Suspicious, -5.0);
        for watchers in [[a, b], [b, a]] {
            let snap = compose(watchers, Some(Vec3::ZERO), 0.0);
            assert_eq!(snap.alert.map(|s| s.agent), Some(AgentIndex::new(1)));
            assert_eq!(snap.suspect.map(|s| s.agent), Some(AgentIndex::new(1)));
        }
    }

    #[test]
    fn nearest_suspect_counts_only_suspicious_guards() {
        let snap = compose(
            [
                watcher(0, AwarenessState::Alerted, 1.0),
                watcher(1, AwarenessState::Searching, 2.0),
                watcher(2, AwarenessState::Suspicious, 12.0),
                watcher(3, AwarenessState::Suspicious, -8.0),
                watcher(4, AwarenessState::Unaware, 0.5),
            ],
            Some(Vec3::ZERO),
            0.0,
        );
        assert_eq!(
            snap.suspect,
            Some(Suspect {
                agent: AgentIndex::new(3),
                distance: 8.0,
            })
        );
    }

    #[test]
    fn no_suspect_until_player_is_reported() {
        let snap = compose([watcher(0, AwarenessState::Suspicious, 1.0)], None, 0.0);
        assert_eq!(snap.suspect, None);
        assert_eq!(
            snap.alert.map(|a| a.state),
            Some(AwarenessState::Suspicious)
        );
    }
}
