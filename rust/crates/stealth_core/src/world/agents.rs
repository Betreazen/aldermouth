//! Агенты мира и их хранилище.
//!
//! Агент — охранник: id, архетип, поза из Godot, поток ГСЧ, жизнь, мозг и команда на кадр.
//! Память восприятия живого агента — у его наблюдателя (`World::observers`). Здоровье и уровень
//! симуляции (`Active | Dormant`) добавляют следующие шаги.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::agent_command::AgentCommand;
use super::error::WorldError;
use super::ids::{AgentIndex, ArchetypeId, ContentId};
use crate::ai::brain::{GuardBrain, PatrolPoint};
use crate::rng::Pcg32;
use crate::vision::Eye;

/// Поза агента: где стоит и куда смотрит (горизонтальный единичный вектор).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub position: Vec3,
    pub forward: Vec3,
}

/// Почему агент выведен из строя (`AgentDown`). Коды — для Godot, порядок стабилен.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownCause {
    /// Тихое убийство игрока.
    Takedown,
    /// Сценарий стенда или отладка: без правила устранения и без его шума.
    Scripted,
}

impl DownCause {
    pub const fn code(self) -> i64 {
        match self {
            Self::Takedown => 0,
            Self::Scripted => 1,
        }
    }
}

/// Вид выведения из строя (`AgentDown`): убит или оглушён. Коды — для Godot, порядок
/// стабилен.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownKind {
    Kill,
    KnockOut,
}

impl DownKind {
    pub const fn code(self) -> i64 {
        match self {
            Self::Kill => 0,
            Self::KnockOut => 1,
        }
    }

    /// Вид по коду из Godot. `None` — неизвестный код.
    pub const fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Kill),
            1 => Some(Self::KnockOut),
            _ => None,
        }
    }
}

/// Кто вывел агента из строя («кто» в `AgentDown`). Пока выводит из строя только игрок;
/// охранник (бой) добавит свой вариант с индексом агента.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    Player,
}

/// Жив ли агент. Выведенный из строя остаётся в мире до конца миссии.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Life {
    Active,
    Down { kind: DownKind, cause: DownCause },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    content: ContentId,
    archetype: ArchetypeId,
    pose: Pose,
    /// Глаза из пакета поз: отсюда агент видит, слышит и кричит.
    eye: Eye,
    /// Грудь из пакета поз: от неё игрок проверяет, что между ними нет стены (тихое убийство).
    chest: Vec3,
    /// Навигация дошла до цели прошлой команды (пакет поз).
    reached: bool,
    life: Life,
    brain: GuardBrain,
    command: AgentCommand,
    /// Ключ на поясе; `None` — без ключа.
    key: Option<ContentId>,
    rng: Pcg32,
}

impl Agent {
    /// Создаёт агента. Поток ГСЧ выдаёт `RngStreams::agent_stream`, поэтому агентов создаёт
    /// только мир (`World::spawn_agent`). Зерно мозга берётся из потока агента: поиск повторяем
    /// при том же зерне забега и том же `ContentId`. Дом мозга — поза появления, глаза до первого
    /// пакета поз — на ступнях.
    pub(crate) fn new(
        content: ContentId,
        archetype: ArchetypeId,
        pose: Pose,
        route: Vec<PatrolPoint>,
        mut rng: Pcg32,
    ) -> Self {
        let seed = (u64::from(rng.next_u32()) << 32) | u64::from(rng.next_u32());
        Self {
            content,
            archetype,
            pose,
            eye: Eye {
                position: pose.position,
                forward: pose.forward,
            },
            chest: pose.position,
            reached: false,
            life: Life::Active,
            brain: GuardBrain::new(route, pose.position, seed),
            command: AgentCommand::default(),
            key: None,
            rng,
        }
    }

    pub fn content(&self) -> &ContentId {
        &self.content
    }

    pub fn archetype(&self) -> &ArchetypeId {
        &self.archetype
    }

    pub fn pose(&self) -> Pose {
        self.pose
    }

    pub fn eye(&self) -> Eye {
        self.eye
    }

    /// Грудь из последнего пакета поз; до первого пакета — ступни.
    pub fn chest(&self) -> Vec3 {
        self.chest
    }

    pub fn life(&self) -> Life {
        self.life
    }

    pub fn is_active(&self) -> bool {
        self.life == Life::Active
    }

    /// Ключ на поясе (`placement.toml [[keys]]`): им агент открывает запертую дверь.
    pub fn key(&self) -> Option<&ContentId> {
        self.key.as_ref()
    }

    pub(crate) fn set_key(&mut self, key: ContentId) {
        self.key = Some(key);
    }

    /// Команда последнего такта.
    pub fn command(&self) -> &AgentCommand {
        &self.command
    }

    pub(crate) fn set_pose(&mut self, pose: Pose, eye: Eye, chest: Vec3, reached: bool) {
        self.pose = pose;
        self.eye = eye;
        self.chest = chest;
        self.reached = reached;
    }

    pub(crate) fn reached(&self) -> bool {
        self.reached
    }

    pub(crate) fn set_life(&mut self, life: Life) {
        self.life = life;
    }

    pub(crate) fn brain_mut(&mut self) -> &mut GuardBrain {
        &mut self.brain
    }

    pub(crate) fn set_command(&mut self, command: AgentCommand) {
        self.command = command;
    }
}

/// Агенты по порядку появления. Только добавление: убитый и оглушённый остаются в мире, поэтому
/// индекс агента не меняется до конца миссии. Порядок сериализуется, так что после загрузки
/// индексы те же.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AgentStore {
    agents: Vec<Agent>,
}

impl AgentStore {
    /// Добавляет агента. `ContentId` в мире уникален: на него ссылаются сохранения и трек.
    pub(crate) fn insert(&mut self, agent: Agent) -> Result<AgentIndex, WorldError> {
        if self.find(agent.content()).is_some() {
            return Err(WorldError::DuplicateContent(agent.content));
        }
        let index = u32::try_from(self.agents.len()).map_err(|_| WorldError::TooManyAgents)?;
        self.agents.push(agent);
        Ok(AgentIndex::new(index))
    }

    pub fn get(&self, index: AgentIndex) -> Option<&Agent> {
        self.agents.get(slot(index))
    }

    pub(crate) fn get_mut(&mut self, index: AgentIndex) -> Option<&mut Agent> {
        self.agents.get_mut(slot(index))
    }

    pub fn contains(&self, index: AgentIndex) -> bool {
        slot(index) < self.agents.len()
    }

    /// Индекс агента по `ContentId`. Линейный поиск: агентов в районе — сотни, ищут редко.
    pub fn find(&self, content: &ContentId) -> Option<AgentIndex> {
        self.iter()
            .find_map(|(index, agent)| (agent.content() == content).then_some(index))
    }

    pub fn iter(&self) -> impl Iterator<Item = (AgentIndex, &Agent)> {
        // Индексы помещаются в u32: `insert` не пускает больше.
        (0u32..).map(AgentIndex::new).zip(&self.agents)
    }

    pub fn len(&self) -> usize {
        self.agents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.agents.is_empty()
    }
}

/// Место агента в векторе: `u32` всегда помещается в `usize` на целевых платформах (64 бита).
fn slot(index: AgentIndex) -> usize {
    index.get() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(content: &str) -> Agent {
        Agent::new(
            ContentId::new(content),
            ArchetypeId::new("watchman"),
            Pose {
                position: Vec3::new(1.0, 0.0, 2.0),
                forward: Vec3::NEG_Z,
            },
            Vec::new(),
            Pcg32::new(1, 1),
        )
    }

    #[test]
    fn store_hands_out_indices_in_order_and_finds_by_content() {
        let mut store = AgentStore::default();
        assert!(store.is_empty());
        let first = store.insert(agent("sergeant")).expect("первый агент");
        let second = store.insert(agent("watchman.2")).expect("второй агент");
        assert_eq!((first, second), (AgentIndex::new(0), AgentIndex::new(1)));
        assert_eq!(store.len(), 2);
        assert_eq!(store.find(&ContentId::new("watchman.2")), Some(second));
        assert_eq!(store.find(&ContentId::new("nobody")), None);
        let found = store.get(first).expect("агент по индексу");
        assert_eq!(found.content().as_str(), "sergeant");
        assert_eq!(found.archetype().as_str(), "watchman");
        assert_eq!(found.pose().forward, Vec3::NEG_Z);
        assert!(store.get(AgentIndex::new(2)).is_none());
        let order: Vec<_> = store
            .iter()
            .map(|(i, a)| (i, a.content().as_str()))
            .collect();
        assert_eq!(order, [(first, "sergeant"), (second, "watchman.2")]);
    }

    #[test]
    fn duplicate_content_is_rejected() {
        let mut store = AgentStore::default();
        store.insert(agent("sergeant")).expect("первый агент");
        assert_eq!(
            store.insert(agent("sergeant")),
            Err(WorldError::DuplicateContent(ContentId::new("sergeant")))
        );
        assert_eq!(store.len(), 1);
    }
}
