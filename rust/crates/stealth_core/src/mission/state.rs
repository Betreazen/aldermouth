//! Состояние миссии в `World`: состояния целей, флаги, итог. Меняется только в
//! такте мира: [`MissionState::step`] получает события такта и состояние мира и возвращает события
//! миссии.

use std::collections::BTreeSet;

use serde::Serialize;

use super::{Goal, Mission, MissionAction, ObjectiveStatus, PlayerCapsule, TriggerEvent};
use crate::world::{
    AgentIndex, AgentStore, ContentId, DownKind, EventRecord, Life, WorldError, WorldEvent,
};

/// Что видит миссия в мире на конец такта.
#[derive(Clone, Copy)]
pub(crate) struct MissionView<'a> {
    pub agents: &'a AgentStore,
    /// Тело игрока из последнего отчёта; `None` — отчёта ещё не было.
    pub player: Option<PlayerCapsule>,
}

/// Состояние миссии. Определение — данные уровня: в сохранение не пишется (узнаётся по хешу
/// данных).
#[derive(Debug, Clone, Serialize)]
pub struct MissionState {
    #[serde(skip)]
    mission: Mission,
    id: ContentId,
    /// Состояние каждой цели — по порядку целей миссии.
    objectives: Vec<ObjectiveStatus>,
    /// Агент-цель для `Eliminate` — по порядку целей; у других видов `None`.
    #[serde(skip)]
    targets: Vec<Option<AgentIndex>>,
    flags: BTreeSet<String>,
    completed: bool,
}

impl MissionState {
    /// Состояние на старте: все цели закрыты, агенты-цели найдены в мире. Открывает их
    /// [`Self::step`] того же вызова `World::start_mission`.
    /// Агент-цель ищется по `ContentId`; id агентов в мире уникальны (`spawn_agent` отвергает
    /// повтор), так что цель однозначна.
    pub(crate) fn new(mission: Mission, agents: &AgentStore) -> Result<Self, WorldError> {
        let mut targets = Vec::with_capacity(mission.objectives.len());
        for o in &mission.objectives {
            targets.push(match &o.goal {
                Goal::Eliminate { target } => {
                    Some(
                        agents
                            .find(target)
                            .ok_or_else(|| WorldError::UnknownMissionTarget {
                                objective: o.id.clone(),
                                target: target.clone(),
                            })?,
                    )
                }
                Goal::Reach { .. } => None,
            });
        }
        Ok(Self {
            id: mission.id.clone(),
            objectives: vec![ObjectiveStatus::Locked; mission.objectives.len()],
            targets,
            flags: BTreeSet::new(),
            completed: false,
            mission,
        })
    }

    pub fn id(&self) -> &ContentId {
        &self.id
    }

    /// Состояние цели; нет такой цели — `None`.
    pub fn status(&self, objective: &ContentId) -> Option<ObjectiveStatus> {
        let i = self
            .mission
            .objectives
            .iter()
            .position(|o| &o.id == objective)?;
        self.objectives.get(i).copied()
    }

    pub fn has_flag(&self, flag: &str) -> bool {
        self.flags.contains(flag)
    }

    /// Все обязательные цели выполнены.
    pub fn is_completed(&self) -> bool {
        self.completed
    }

    /// Шаг миссии в конце такта: триггеры по событиям такта, затем цели, затем итог. Возвращает
    /// события миссии по порядку. После итога цели больше не меняются: побочная засчитывается, только
    /// пока миссия не кончилась; триггеры работают.
    pub(crate) fn step(
        &mut self,
        events: &[EventRecord],
        view: MissionView<'_>,
    ) -> Vec<WorldEvent> {
        self.run_triggers(events, view.agents);
        let mut out = Vec::new();
        if self.completed {
            return out;
        }
        self.advance(view, &mut out);
        if self
            .mission
            .objectives
            .iter()
            .zip(&self.objectives)
            .all(|(o, s)| !o.required || *s == ObjectiveStatus::Done)
        {
            self.completed = true;
            out.push(WorldEvent::MissionCompleted {
                mission: self.id.clone(),
            });
        }
        out
    }

    /// Триггеры по событиям такта. Видят только события тактов после старта миссии: агент, упавший
    /// до `World::start_mission`, триггер `agent_down` не запускает (а цель-устранение по нему
    /// закрывается — цели решаются по состоянию мира).
    fn run_triggers(&mut self, events: &[EventRecord], agents: &AgentStore) {
        for record in events {
            if let WorldEvent::AgentDown { agent, .. } = record.event
                && let Some(found) = agents.get(agent)
            {
                self.fire_agent_down(found.content());
            }
        }
    }

    /// Триггеры `agent_down` с этим агентом — их действия по порядку файла.
    fn fire_agent_down(&mut self, content: &ContentId) {
        for trigger in &self.mission.triggers {
            let TriggerEvent::AgentDown { agent } = &trigger.on;
            if agent != content {
                continue;
            }
            for action in &trigger.actions {
                match action {
                    MissionAction::SetFlag(flag) => {
                        self.flags.insert(flag.clone());
                    }
                }
            }
        }
    }

    /// Проходы по целям, пока что-то меняется: цель, открытая выполненной, проверяется в этом же
    /// такте. Проходов не больше числа целей плюс один: каждый меняет хотя бы одну цель вперёд.
    fn advance(&mut self, view: MissionView<'_>, out: &mut Vec<WorldEvent>) {
        loop {
            let mut changed = false;
            for i in 0..self.objectives.len() {
                let next = match self.objectives[i] {
                    ObjectiveStatus::Locked if self.unlocked(i) => ObjectiveStatus::Active,
                    ObjectiveStatus::Active if self.satisfied(i, view) => ObjectiveStatus::Done,
                    _ => continue,
                };
                self.objectives[i] = next;
                changed = true;
                out.push(WorldEvent::ObjectiveChanged {
                    objective: self.mission.objectives[i].id.clone(),
                    status: next,
                });
            }
            if !changed {
                return;
            }
        }
    }

    fn unlocked(&self, i: usize) -> bool {
        self.mission.objectives[i]
            .requires
            .iter()
            .all(|&r| self.objectives.get(r) == Some(&ObjectiveStatus::Done))
    }

    fn satisfied(&self, i: usize, view: MissionView<'_>) -> bool {
        match &self.mission.objectives[i].goal {
            Goal::Eliminate { .. } => self
                .targets
                .get(i)
                .copied()
                .flatten()
                .and_then(|agent| view.agents.get(agent))
                .is_some_and(|a| {
                    matches!(
                        a.life(),
                        Life::Down {
                            kind: DownKind::Kill,
                            ..
                        }
                    )
                }),
            Goal::Reach { area } => view
                .player
                .is_some_and(|body| body.touches(area.min, area.max)),
        }
    }
}
