//! Сборка [`Mission`] из проверенных данных уровня: ссылки уже проверены (`level::validate`),
//! поэтому отказ здесь — данные, не прошедшие проверку, и он описан словами, без паники.

use glam::Vec3;

use super::{Area, Goal, Mission, MissionAction, ObjectiveDef, TriggerDef, TriggerEvent};
use crate::level::{
    EXTRACTION_AREA, LevelData, Objective, ObjectiveKind, Point, Trigger, TriggerAction, TriggerOn,
};
use crate::world::{ContentId, WorldError};

impl Mission {
    /// Миссия уровня из `mission.toml`; область `extraction` — коробка `level.toml extraction`.
    pub fn from_level(level: &LevelData) -> Result<Self, WorldError> {
        let file = &level.raw().mission;
        Self::from_parts(
            &file.id,
            &file.objectives,
            &file.triggers,
            &[extraction(level)],
        )
    }

    /// Миссия из целей и триггеров данных: так её собирают и `mission.toml`, и испытание.
    /// `areas` — области, до которых может вести цель `reach`.
    pub(crate) fn from_parts(
        id: &str,
        objectives: &[Objective],
        triggers: &[Trigger],
        areas: &[Area],
    ) -> Result<Self, WorldError> {
        let mut defs = Vec::with_capacity(objectives.len());
        for (i, o) in objectives.iter().enumerate() {
            defs.push(ObjectiveDef {
                id: ContentId::new(o.id.as_str()),
                required: o.required,
                requires: requires(&objectives[..i], o)?,
                goal: goal(o, areas)?,
            });
        }
        Ok(Self {
            id: ContentId::new(id),
            objectives: defs,
            triggers: triggers.iter().map(trigger).collect(),
        })
    }
}

/// Область `extraction`: коробка `level.toml extraction`.
pub(crate) fn extraction(level: &LevelData) -> Area {
    let raw = level.raw();
    area(
        EXTRACTION_AREA,
        raw.level.extraction.min,
        raw.level.extraction.max,
    )
}

/// Область по id и углам из данных.
pub(crate) fn area(id: &str, min: Point, max: Point) -> Area {
    Area {
        id: ContentId::new(id),
        min: Vec3::from_array(min),
        max: Vec3::from_array(max),
    }
}

fn bad(o: &Objective, what: &str) -> WorldError {
    WorldError::BadMission(format!("цель «{}»: {what}", o.id))
}

fn requires(above: &[Objective], o: &Objective) -> Result<Vec<usize>, WorldError> {
    o.requires
        .iter()
        .map(|id| {
            above
                .iter()
                .position(|a| &a.id == id)
                .ok_or_else(|| bad(o, &format!("требуемой цели «{id}» нет выше по файлу")))
        })
        .collect()
}

fn goal(o: &Objective, areas: &[Area]) -> Result<Goal, WorldError> {
    match (o.kind, &o.target, &o.area) {
        (ObjectiveKind::Eliminate, Some(target), _) => Ok(Goal::Eliminate {
            target: ContentId::new(target.as_str()),
        }),
        (ObjectiveKind::Reach, _, Some(id)) => areas
            .iter()
            .find(|a| a.id.as_str() == id)
            .map(|a| Goal::Reach { area: a.clone() })
            .ok_or_else(|| bad(o, &format!("нет области «{id}»"))),
        (ObjectiveKind::Collect, ..) => Err(bad(o, "вид collect ядро ещё не исполняет")),
        _ => Err(bad(o, "нет цели или области нужного вида")),
    }
}

fn trigger(t: &Trigger) -> TriggerDef {
    let on = match &t.on {
        TriggerOn::AgentDown { id } => TriggerEvent::AgentDown {
            agent: ContentId::new(id.as_str()),
        },
    };
    let actions = t
        .actions
        .iter()
        .map(|a| match a {
            TriggerAction::SetFlag { flag } => MissionAction::SetFlag(flag.clone()),
        })
        .collect();
    TriggerDef { on, actions }
}
