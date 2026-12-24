//! Пакет поз от Godot («Такт»): позы и глаза агентов, «дошёл до цели», точки целей
//! восприятия — игрока и тел, которые двигает физика и анимация. Godot отдаёт пакет в начале кадра,
//! до такта; мир хранит последнее присланное.

use std::collections::BTreeMap;

use glam::Vec3;

use super::agents::Pose;
use super::ids::AgentIndex;
use crate::config::{TargetKind, TargetProfile};
use crate::perception::system::{ObserverId, PerceptionTarget, TargetId};
use crate::vision::Eye;

/// Поза агента из Godot на начало кадра.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AgentPose {
    /// Ступни и горизонтальный взгляд тела.
    pub pose: Pose,
    /// Глаза: откуда агент смотрит и слышит, откуда кричит.
    pub eye: Eye,
    /// Грудь: цель луча «грудь — грудь» тихого убийства.
    pub chest: Vec3,
    /// Навигация дошла до цели прошлой команды (или до ближайшей достижимой к ней точки).
    pub reached: bool,
}

impl AgentPose {
    pub(super) fn is_finite(&self) -> bool {
        [
            self.pose.position,
            self.pose.forward,
            self.eye.position,
            self.eye.forward,
            self.chest,
        ]
        .iter()
        .all(|v| v.is_finite())
    }
}

/// Чья это цель восприятия.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetKey {
    Player,
    /// Тело агента. Точку тела охранник отдаёт всегда, целью она становится после `AgentDown`.
    Body(AgentIndex),
}

impl TargetKey {
    pub(super) fn target_id(self) -> TargetId {
        match self {
            Self::Player => TargetId(-1),
            Self::Body(agent) => TargetId(i64::from(agent.get())),
        }
    }
}

/// Агент, чьё это тело; `None` — цель игрока.
pub(super) fn body_of(id: TargetId) -> Option<AgentIndex> {
    u32::try_from(id.0).ok().map(AgentIndex::new)
}

/// Наблюдатель агента: его индекс в `World`.
pub(super) fn observer_id(agent: AgentIndex) -> ObserverId {
    ObserverId(u64::from(agent.get()))
}

/// Агент наблюдателя. Наблюдателей создаёт только мир из индексов агентов, поэтому число всегда
/// помещается в `u32`; иное значение даёт индекс, которого нет в мире.
pub(super) fn agent_of(id: ObserverId) -> AgentIndex {
    AgentIndex::new(u32::try_from(id.0).unwrap_or(u32::MAX))
}

/// Последние присланные цели. Не сохраняются: Godot присылает их каждый кадр.
///
/// Цели такта лежат сразу в порядке восприятия, поэтому такт берёт срез без копий: игрок первым,
/// затем тела в порядке, в котором тело стало целью, — в такте устранения, если его точки уже
/// присланы (`Guard` присылает их каждый кадр, поэтому в игре это порядок устранения, как у
/// директора), иначе при первой присылке после устранения. В этом порядке раздражители
/// попадают в модель осведомлённости.
#[derive(Debug, Clone, Default)]
pub(super) struct ReportedTargets {
    frame: Vec<PerceptionTarget>,
    keys: Vec<TargetKey>,
    /// Точки тел живых агентов: целью тело становится при устранении.
    standing: BTreeMap<AgentIndex, PerceptionTarget>,
}

impl ReportedTargets {
    /// Новая присланная цель. `down` — тело агента, уже выведенного из строя.
    pub(super) fn set(&mut self, key: TargetKey, target: PerceptionTarget, down: bool) {
        if let Some(i) = self.keys.iter().position(|k| *k == key) {
            self.frame[i] = target;
            return;
        }
        match key {
            TargetKey::Player => {
                self.keys.insert(0, key);
                self.frame.insert(0, target);
            }
            TargetKey::Body(_) if down => {
                self.keys.push(key);
                self.frame.push(target);
            }
            TargetKey::Body(agent) => {
                self.standing.insert(agent, target);
            }
        }
    }

    /// Агент выведен из строя: его тело (если точки уже присланы) — последняя цель такта.
    pub(super) fn body_down(&mut self, agent: AgentIndex) {
        if let Some(target) = self.standing.remove(&agent) {
            self.keys.push(TargetKey::Body(agent));
            self.frame.push(target);
        }
    }

    pub(super) fn frame(&self) -> &[PerceptionTarget] {
        &self.frame
    }

    /// Где тело агента по последней присланной цели восприятия; `None` — тело ещё не цель.
    pub(super) fn body_origin(&self, agent: AgentIndex) -> Option<Vec3> {
        let i = self
            .keys
            .iter()
            .position(|k| *k == TargetKey::Body(agent))?;
        Some(self.frame[i].origin)
    }

    /// Где игрок по последней присланной цели восприятия; `None` — ещё не присылал.
    pub(super) fn player_origin(&self) -> Option<Vec3> {
        (self.keys.first() == Some(&TargetKey::Player)).then(|| self.frame[0].origin)
    }
}

/// Первая точка профиля тела, которой нет среди присланных (у тела три точки). Тело без
/// точки было бы видно «наполовину» молча. У прочих целей недостающая точка просто не видна.
pub(super) fn missing_body_point<'p, S: AsRef<str>>(
    profile: &'p TargetProfile,
    points: &[(S, Vec3)],
) -> Option<&'p str> {
    if profile.kind != TargetKind::Body {
        return None;
    }
    profile
        .samples
        .keys()
        .map(String::as_str)
        .find(|name| !points.iter().any(|(n, _)| n.as_ref() == *name))
}

/// Точки цели конечны: `NaN` из движка испортил бы восприятие всем наблюдателям.
pub(super) fn finite_points<S>(origin: Vec3, exposure: f32, points: &[(S, Vec3)]) -> bool {
    origin.is_finite() && exposure.is_finite() && points.iter().all(|(_, p)| p.is_finite())
}
