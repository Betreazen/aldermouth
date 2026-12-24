//! Мир в ядре: такт и время, потоки ГСЧ, агенты, входящие команды
//! и исходящие события, сериализация.
//!
//! Порядок всегда «пакет поз → команды → такт → события»: Godot присылает позы агентов и точки
//! целей (`report_agent_pose`, `report_target`), `push` кладёт команду во входящую очередь, `tick`
//! двигает часы, применяет очередь, считает восприятие и мозг охраны и пишет каждому живому агенту
//! команду на кадр (`Agent::command`), `drain_events` отдаёт события такта. К игре мир подключает
//! узел gdext `WorldHost`.
//!
//! Порядок такта повторяет прежний кадр директора и охраны, поэтому поведение то же:
//! 1. крики прошлого такта (союзники слышат их на такт позже, как прежде);
//! 2. команды по порядку: шумы, устранения (агент уходит из наблюдателей до восприятия), открытие
//!    дверей; затем действия игрока;
//! 3. автозакрытие дверей (`doors`): событие `DoorStateChanged`, створку Godot переключит
//!    после такта — лучи этого такта видят створку такой, какой её оставил прошлый кадр;
//! 4. восприятие (`PerceptionSystem::step`): наблюдатели — живые агенты по порядку появления, цели —
//!    игрок, затем тела по порядку устранения;
//! 5. мозг каждого живого агента — каждый такт, с частотой физики; крик — событие и шум
//!    следующего такта.
//! 6. миссия (`mission_step`, М17), если начата: триггеры по событиям этого такта, цели по
//!    состоянию мира на его конец (устранение — жизнь агента-цели, «дойти» — тело игрока из отчёта
//!    этого кадра), итог; её события идут последними в такте. У испытания перед шагом
//!    миссии — проверка провала, после него — успех; `ChallengeFinished` — последнее событие такта.

pub mod agent_command;
pub mod agent_steps;
pub mod agents;
pub mod clock;
pub mod command;
mod door_rules;
pub mod doors;
pub mod error;
pub mod event;
pub mod hud;
pub mod ids;
pub mod interact;
mod mission_step;
pub mod perception_input;
pub mod player;
pub mod rng_streams;

use std::fmt;
use std::sync::Arc;

use glam::Vec3;
use serde::Serialize;

pub use agent_command::{AgentCommand, AgentDisplay};
pub use agents::{Actor, Agent, AgentStore, DownCause, DownKind, Life, Pose};
pub use clock::{SimClock, Tick, TickDelta, TickDeltaError};
pub use command::Command;
pub use doors::{DoorState, DoorStatus, DoorStore, DoorSwing, DoorZone};
pub use error::WorldError;
pub use event::{EventQueue, EventRecord, WorldEvent};
pub use hud::{AlertSource, HudSnapshot, Suspect};
pub use ids::{AgentIndex, ArchetypeId, ContentId};
pub use interact::{InteractAnswer, InteractKind, InteractRefusal, InteractTarget, InteractVerb};
pub use perception_input::{AgentPose, TargetKey};
pub use player::{
    PlayerAction, PlayerBody, PlayerCues, PlayerIntent, PlayerMode, PlayerMotion, PlayerPose,
    PlayerReport, PlayerState, PlayerStep, TakedownView, TraversePath,
};
pub use rng_streams::{RngStreams, RunSeed, WorldStream};

use self::perception_input::{
    ReportedTargets, agent_of, body_of, finite_points, missing_body_point, observer_id,
};
use crate::GameTuning;
use crate::ai::brain::{BrainInput, PatrolPoint};
use crate::awareness::AwarenessSnapshot;
use crate::challenge::{ChallengeState, PlayerSupport};
use crate::mission::{MissionState, PlayerCapsule};
use crate::noise::{Noise, NoiseEvent, NoiseMeaning};
use crate::perception::system::{
    BodyFinding, HeardNoise, Observer, PerceptionInput, PerceptionProblem, PerceptionStats,
    PerceptionSystem, PerceptionTarget,
};
use crate::traversal::SpatialQuery;

/// Состояние мира. Сериализуется целиком, кроме неизменных настроек (их узнают по хешу)
/// и последних присланных целей (Godot присылает их каждый кадр). Новое поле попадает в сохранение
/// само, если его тип выводит `Serialize`.
#[derive(Debug, Serialize)]
pub struct World {
    #[serde(skip)]
    tuning: Arc<GameTuning>,
    clock: SimClock,
    rng: RngStreams,
    agents: AgentStore,
    /// Восприятие живых агентов по порядку появления: память, глаза, архетип. Выведенный из строя
    /// уходит отсюда, оставаясь в `agents`; порядок задаёт круг планировщика.
    observers: Vec<Observer>,
    perception: PerceptionSystem,
    /// Крики прошлого такта: союзники слышат их в следующем. Здесь только `NoiseMeaning::Alarm`
    /// (кладёт `shout`): вид шума у `Suspicious` в сохранение не попадает.
    pending_alarms: Vec<HeardNoise>,
    /// Выведенные из строя по порядку: в этом порядке их тела — цели восприятия.
    downed: Vec<AgentIndex>,
    #[serde(skip)]
    targets: ReportedTargets,
    /// Двери по `ContentId`: «открыта / закрыта / заперта» и таймер автозакрытия.
    doors: DoorStore,
    inbox: Vec<Command>,
    /// Игрок: режим, модель передвижения, способности.
    player: PlayerState,
    /// Что игрок сделал за свой кадр: применяется в такте этого же кадра после команд Godot.
    player_actions: Vec<PlayerAction>,
    /// Шаг игрока был, а такта после него ещё нет: следующий шаг сбросит несъеденные действия.
    #[serde(skip)]
    player_awaiting_tick: bool,
    /// Миссия уровня: `None`, пока Godot её не начал (`start_mission`); без неё в
    /// сохранении поля нет.
    #[serde(skip_serializing_if = "Option::is_none")]
    mission: Option<MissionState>,
    /// Испытание: `None` — обычная миссия или миссии нет.
    #[serde(skip_serializing_if = "Option::is_none")]
    challenge: Option<ChallengeState>,
    /// Капсула игрока из последнего отчёта тела (ступни и рост стойки того кадра): цель «дойти»
    #[serde(skip)]
    player_body: Option<PlayerCapsule>,
    /// Опора игрока из шага этого кадра (высота ступней, на полу ли): условие испытания `landed_low`
    /// Разовая, как `player_body`: шаг испытания её забирает.
    #[serde(skip)]
    player_support: Option<PlayerSupport>,
    events: EventQueue,
    /// Проблемы такта, найденные при применении команд; уходят в `TickReport`.
    #[serde(skip)]
    problems: Vec<TickProblem>,
}

/// Проблема такта. Правила не пишут в журнал: пишет слой движка, о каждой один раз.
#[derive(Debug, Clone, PartialEq)]
pub enum TickProblem {
    /// Предохранители и профили восприятия.
    Perception(PerceptionProblem),
    /// Нет профиля поведения для архетипа: агент стоит на месте.
    Behaviour { agent: AgentIndex, message: String },
    /// У шума нет радиуса или класса угрозы в настройках: шум не прозвучал.
    NoiseWithoutTuning(NoiseEvent),
    /// Агент без ключа просил открыть запертую дверь: дверь закрыта. Охрана без ключа путь через
    /// запертую дверь не строит (слой навигации ключа), так что это ошибка уровня или навигации.
    DoorLocked { agent: AgentIndex, door: ContentId },
}

impl fmt::Display for TickProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Perception(problem) => write!(f, "восприятие: {problem}"),
            Self::Behaviour { agent, message } => write!(f, "мозг агента {agent}: {message}"),
            Self::NoiseWithoutTuning(event) => write!(
                f,
                "шум «{}» не прозвучал: нет радиуса или класса в noise.toml",
                event.key()
            ),
            Self::DoorLocked { agent, door } => {
                write!(f, "агент {agent} без ключа у запертой двери «{door}»")
            }
        }
    }
}

/// Как агент выведен из строя: вид, причина и кто (`AgentDown`).
#[derive(Debug, Clone, Copy)]
struct Down {
    kind: DownKind,
    cause: DownCause,
    by: Option<Actor>,
}

impl Down {
    fn event(self, agent: AgentIndex) -> WorldEvent {
        WorldEvent::AgentDown {
            agent,
            kind: self.kind,
            cause: self.cause,
            by: self.by,
        }
    }
}

/// Итог такта.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TickReport {
    pub problems: Vec<TickProblem>,
}

impl World {
    pub fn new(tuning: Arc<GameTuning>, seed: RunSeed) -> Self {
        Self {
            tuning,
            clock: SimClock::default(),
            rng: RngStreams::new(seed),
            agents: AgentStore::default(),
            observers: Vec::new(),
            perception: PerceptionSystem::new(),
            pending_alarms: Vec::new(),
            downed: Vec::new(),
            targets: ReportedTargets::default(),
            doors: DoorStore::default(),
            inbox: Vec::new(),
            player: PlayerState::default(),
            player_actions: Vec::new(),
            player_awaiting_tick: false,
            mission: None,
            challenge: None,
            player_body: None,
            player_support: None,
            events: EventQueue::default(),
            problems: Vec::new(),
        }
    }

    /// Создаёт агента и пишет событие `AgentSpawned`. Так работают старт миссии, подкрепления и
    /// загрузка. Поток ГСЧ агента зависит только от зерна и `content`. `route` — маршрут
    /// патруля; пустой — агент стоит в точке появления.
    pub fn spawn_agent(
        &mut self,
        content: ContentId,
        archetype: ArchetypeId,
        pose: Pose,
        route: Vec<PatrolPoint>,
    ) -> Result<AgentIndex, WorldError> {
        if self.tuning.archetype(archetype.as_str()).is_err() {
            return Err(WorldError::UnknownArchetype { content, archetype });
        }
        if !(pose.position.is_finite() && pose.forward.is_finite()) {
            return Err(WorldError::NonFinite {
                what: "поза появления",
            });
        }
        let rng = self.rng.agent_stream(&content);
        let agent = Agent::new(content.clone(), archetype.clone(), pose, route, rng);
        let eye = agent.eye();
        let index = self.agents.insert(agent)?;
        self.observers
            .push(Observer::new(observer_id(index), archetype.clone(), eye));
        let event = WorldEvent::AgentSpawned {
            agent: index,
            content,
            archetype,
            pose,
        };
        self.events.push(self.clock.tick(), event);
        Ok(index)
    }

    /// Поза агента на начало кадра (пакет поз). Выведенному из строя поза больше не нужна, но
    /// принимается: Godot не обязан знать, когда ядро применило устранение.
    pub fn report_agent_pose(
        &mut self,
        agent: AgentIndex,
        pose: AgentPose,
    ) -> Result<(), WorldError> {
        if !pose.is_finite() {
            return Err(WorldError::NonFinite {
                what: "поза агента",
            });
        }
        let found = self
            .agents
            .get_mut(agent)
            .ok_or(WorldError::UnknownAgent(agent))?;
        found.set_pose(
            Pose {
                position: pose.pose.position,
                forward: pose.pose.forward.normalize_or_zero(),
            },
            crate::vision::Eye {
                position: pose.eye.position,
                forward: pose.eye.forward.normalize_or_zero(),
            },
            pose.chest,
            pose.reached,
        );
        Ok(())
    }

    /// Точки цели восприятия на начало кадра: имя точки-метки и мировая позиция. Веса — из профиля
    /// `perception.toml [targets.<profile>]`; точки с именами вне профиля не учитываются. Тело без любой
    /// точки профиля отвергается (`MissingTargetPoint`).
    pub fn report_target<S: AsRef<str>>(
        &mut self,
        key: TargetKey,
        profile: &str,
        origin: Vec3,
        exposure: f32,
        points: impl IntoIterator<Item = (S, Vec3)>,
    ) -> Result<(), WorldError> {
        if let TargetKey::Body(agent) = key
            && !self.agents.contains(agent)
        {
            return Err(WorldError::UnknownAgent(agent));
        }
        let profile_name = profile;
        let profile = self
            .tuning
            .target_profile(profile_name)
            .map_err(|_| WorldError::UnknownTargetProfile(profile_name.to_owned()))?;
        let points: Vec<(S, Vec3)> = points.into_iter().collect();
        if let Some(point) = missing_body_point(profile, &points) {
            return Err(WorldError::MissingTargetPoint {
                profile: profile_name.to_owned(),
                point: point.to_owned(),
            });
        }
        if !finite_points(origin, exposure, &points) {
            return Err(WorldError::NonFinite {
                what: "точки цели восприятия",
            });
        }
        let target = PerceptionTarget::new(key.target_id(), profile, origin, exposure, points);
        let down =
            matches!(key, TargetKey::Body(a) if self.agents.get(a).is_some_and(|a| !a.is_active()));
        self.targets.set(key, target, down);
        Ok(())
    }

    /// Кладёт команду в очередь следующего такта. Неверная команда отвергается сразу, чтобы
    /// движок сообщил о ней там, где её отдал.
    pub fn push(&mut self, command: Command) -> Result<(), WorldError> {
        self.validate(&command)?;
        self.inbox.push(command);
        Ok(())
    }

    /// Такт мира: часы, команды по порядку, восприятие, мозг охраны. `space` — лучи зрения и
    /// глушения (`SpatialQuery::line_blocked`).
    pub fn tick(&mut self, delta: TickDelta, space: &impl SpatialQuery) -> TickReport {
        self.clock.advance(delta);
        let first_event = self.events.pending_len();
        let mut heard = std::mem::take(&mut self.pending_alarms);
        for command in std::mem::take(&mut self.inbox) {
            self.apply(command, &mut heard);
        }
        self.apply_player_actions(&mut heard);
        self.player_awaiting_tick = false;
        self.close_doors();
        let mut problems = std::mem::take(&mut self.problems);
        self.perceive(delta, &heard, space, &mut problems);
        self.think(delta, &mut problems);
        self.step_mission(first_event);
        TickReport { problems }
    }

    /// События с прошлой выдачи, по порядку `seq`.
    pub fn drain_events(&mut self) -> Vec<EventRecord> {
        self.events.drain()
    }

    pub fn clock(&self) -> &SimClock {
        &self.clock
    }

    pub fn agents(&self) -> &AgentStore {
        &self.agents
    }

    /// Живых агентов с восприятием.
    pub fn observer_count(&self) -> usize {
        self.observers.len()
    }

    /// Осведомлённость живого агента (отладка, тесты); у выведенного из строя — `None`.
    pub fn agent_awareness(&self, agent: AgentIndex) -> Option<AwarenessSnapshot> {
        // Наблюдатели идут по возрастанию индекса агента: порядок появления, `retain` его хранит.
        let id = observer_id(agent);
        self.observers
            .binary_search_by_key(&id, |o| o.id)
            .ok()
            .map(|i| self.observers[i].mind.snapshot())
    }

    /// Счётчики восприятия для телеметрии стенда.
    pub fn perception_stats(&self) -> &PerceptionStats {
        self.perception.stats()
    }

    pub fn seed(&self) -> RunSeed {
        self.rng.seed()
    }

    /// Заменяет настройки. Только для отладочного перечитывания TOML на лету: обычно настройки
    /// мира неизменны и узнаются по хешу.
    pub fn retune(&mut self, tuning: Arc<GameTuning>) {
        self.tuning = tuning;
    }

    pub fn tuning(&self) -> &Arc<GameTuning> {
        &self.tuning
    }

    fn validate(&self, command: &Command) -> Result<(), WorldError> {
        match *command {
            Command::EmitNoise {
                event,
                position,
                radius,
                source,
            } => {
                if let Some(agent) = source {
                    self.known_agent(agent)?;
                }
                self.validate_noise(event, position, radius)
            }
            Command::Takedown { victim, .. } => self.known_agent(victim),
            Command::Incapacitate { agent } => self.known_agent(agent),
            Command::RaiseAlarm { agent, intruder_at } => {
                self.known_agent(agent)?;
                if intruder_at.is_finite() {
                    Ok(())
                } else {
                    Err(WorldError::NonFinite {
                        what: "место нарушителя в крике",
                    })
                }
            }
            Command::OpenDoor { agent, ref door } => {
                self.known_agent(agent)?;
                self.known_door(door)
            }
            Command::Interact { ref target } => self.known_interact(target),
            Command::EndChallenge { .. } if self.challenge.is_none() => {
                Err(WorldError::NoChallenge)
            }
            Command::EndChallenge { .. } => Ok(()),
        }
    }

    fn known_agent(&self, agent: AgentIndex) -> Result<(), WorldError> {
        if self.agents.contains(agent) {
            Ok(())
        } else {
            Err(WorldError::UnknownAgent(agent))
        }
    }

    /// Шум из Godot: подозрительный вид, конечная позиция, радиус и класс есть.
    fn validate_noise(
        &self,
        event: NoiseEvent,
        position: Vec3,
        radius: Option<f32>,
    ) -> Result<(), WorldError> {
        if !event.is_suspicious() {
            return Err(WorldError::CoreOnlyNoise(event));
        }
        if !position.is_finite() {
            return Err(WorldError::InvalidNoisePosition { event, position });
        }
        match radius {
            Some(r) if !(r.is_finite() && r >= 0.0) => {
                return Err(WorldError::InvalidNoiseRadius { event, radius: r });
            }
            Some(_) => {}
            None if self.tuning.noise.event_radius(event).is_none() => {
                return Err(WorldError::NoiseWithoutRadius(event));
            }
            None => {}
        }
        if self.tuning.noise.threat_of(event).is_none() {
            return Err(WorldError::NoiseWithoutThreat(event));
        }
        Ok(())
    }

    /// Применяет команду, уже проверенную в `push`. Шумы такта копятся в `heard`.
    fn apply(&mut self, command: Command, heard: &mut Vec<HeardNoise>) {
        match command {
            Command::EmitNoise {
                event,
                position,
                radius,
                source,
            } => self.emit_noise(event, position, radius, source, heard),
            Command::Takedown { victim, kind } => self.take_down(victim, kind, heard),
            Command::Incapacitate { agent } => {
                let down = Down {
                    kind: DownKind::Kill,
                    cause: DownCause::Scripted,
                    by: None,
                };
                self.bring_down(agent, down, heard);
            }
            Command::RaiseAlarm { agent, intruder_at } => {
                if self.agents.get(agent).is_some_and(Agent::is_active) {
                    self.shout(agent, intruder_at, heard);
                }
            }
            Command::OpenDoor { agent, door } => self.open_door(agent, &door),
            Command::Interact { target } => self.interact(target, heard),
            Command::EndChallenge { reason } => {
                if let Some(challenge) = self.challenge.as_mut() {
                    challenge.request_end(reason);
                }
            }
        }
    }

    /// Тихое убийство игроком: `AgentDown`, шумы падения тела и устранения на позе жертвы. Жертва
    /// уже не жива (двойное нажатие, сценарий раньше) — ничего: исход один, событие о нём было.
    fn take_down(&mut self, victim: AgentIndex, kind: DownKind, heard: &mut Vec<HeardNoise>) {
        let down = Down {
            kind,
            cause: DownCause::Takedown,
            by: Some(Actor::Player),
        };
        if let Some(at) = self.bring_down(victim, down, heard) {
            self.emit_noise(NoiseEvent::Takedown, at, None, None, heard);
        }
    }

    /// Выводит живого агента из строя: `AgentDown`, шум падения тела на его позе; агент уходит из
    /// наблюдателей, его тело становится целью. Возвращает позу падения; `None` — агент уже не жив.
    fn bring_down(
        &mut self,
        agent: AgentIndex,
        down: Down,
        heard: &mut Vec<HeardNoise>,
    ) -> Option<Vec3> {
        let found = self.agents.get_mut(agent).filter(|a| a.is_active())?;
        found.set_life(Life::Down {
            kind: down.kind,
            cause: down.cause,
        });
        let at = found.pose().position;
        let id = observer_id(agent);
        self.observers.retain(|o| o.id != id);
        self.downed.push(agent);
        self.targets.body_down(agent);
        self.events.push(self.clock.tick(), down.event(agent));
        self.emit_noise(NoiseEvent::BodyFall, at, None, None, heard);
        Some(at)
    }

    fn emit_noise(
        &mut self,
        event: NoiseEvent,
        position: Vec3,
        radius: Option<f32>,
        source: Option<AgentIndex>,
        heard: &mut Vec<HeardNoise>,
    ) {
        // Радиус и класс проверены в `push`, а проверенные настройки дают их каждому виду. Без них
        // (настройки на ходу без проверки) шум не звучит, о чём такт сообщает: правила не паникуют.
        let noise = &self.tuning.noise;
        let (Some(radius), Some(threat)) = (
            radius.or_else(|| noise.event_radius(event)),
            noise.threat_of(event),
        ) else {
            self.problems.push(TickProblem::NoiseWithoutTuning(event));
            return;
        };
        heard.push(HeardNoise {
            noise: Noise {
                position,
                radius,
                meaning: NoiseMeaning::Suspicious { threat, event },
            },
            source: source.map(observer_id),
        });
        let noise = WorldEvent::Noise {
            event,
            position,
            radius,
            threat: Some(threat),
            source,
        };
        self.events.push(self.clock.tick(), noise);
    }

    /// Крик тревоги из глаз агента: событие сейчас, союзники слышат его в `heard` (свой крик
    /// кричавший не слышит).
    fn shout(&mut self, agent: AgentIndex, intruder_at: Vec3, heard: &mut Vec<HeardNoise>) {
        // Радиус крика задан в проверенных настройках (`noise.toml [events] shout`); без него крик
        // не звучит, и такт сообщает об этом.
        let Some(radius) = self.tuning.noise.event_radius(NoiseEvent::Shout) else {
            self.problems
                .push(TickProblem::NoiseWithoutTuning(NoiseEvent::Shout));
            return;
        };
        let Some(found) = self.agents.get(agent) else {
            return;
        };
        let position = found.eye().position;
        heard.push(HeardNoise {
            noise: Noise {
                position,
                radius,
                meaning: NoiseMeaning::Alarm { intruder_at },
            },
            source: Some(observer_id(agent)),
        });
        let event = WorldEvent::Noise {
            event: NoiseEvent::Shout,
            position,
            radius,
            threat: None,
            source: Some(agent),
        };
        self.events.push(self.clock.tick(), event);
    }

    fn perceive(
        &mut self,
        delta: TickDelta,
        heard: &[HeardNoise],
        space: &impl SpatialQuery,
        problems: &mut Vec<TickProblem>,
    ) {
        for observer in &mut self.observers {
            if let Some(agent) = self.agents.get(agent_of(observer.id)) {
                observer.eye = agent.eye();
            }
        }
        let input = PerceptionInput {
            now: self.clock.world_time(),
            dt: delta.world_f32(),
            targets: self.targets.frame(),
            noises: heard,
        };
        let report = self
            .perception
            .step(&self.tuning, &mut self.observers, &input, space);
        for finding in &report.found {
            self.report_body_found(finding);
        }
        problems.extend(report.problems.into_iter().map(TickProblem::Perception));
    }

    /// Находка тела — событие `BodyFound` с видом тела. Наблюдатель — из этого такта, а целью
    /// тело становится только после `AgentDown`, поэтому всё нужное есть всегда. Иначе это дефект
    /// мира: в отладке — паника, в игре — без события.
    fn report_body_found(&mut self, finding: &BodyFinding) {
        let agent = self.observers.get(finding.observer).map(|o| agent_of(o.id));
        let body = body_of(finding.body);
        let kind = body
            .and_then(|b| self.agents.get(b))
            .and_then(|a| match a.life() {
                Life::Down { kind, .. } => Some(kind),
                Life::Active => None,
            });
        let found = agent.zip(body).zip(kind);
        debug_assert!(
            found.is_some(),
            "находка тела без наблюдателя или без выведенного агента: {finding:?}"
        );
        let Some(((agent, body), kind)) = found else {
            return;
        };
        self.events.push(
            self.clock.tick(),
            WorldEvent::BodyFound { agent, body, kind },
        );
    }

    /// Мозг каждого живого агента по порядку появления — каждый такт (частота мозга = частота
    /// физики). Крик — в очередь следующего такта.
    fn think(&mut self, delta: TickDelta, problems: &mut Vec<TickProblem>) {
        let dt = delta.world_f32();
        let mut alarms = Vec::new();
        for observer in &self.observers {
            let index = agent_of(observer.id);
            let Some(agent) = self.agents.get_mut(index) else {
                continue;
            };
            let awareness = observer.mind.snapshot();
            let display = AgentDisplay::of(&awareness);
            let behaviour = self
                .tuning
                .archetype(agent.archetype().as_str())
                .and_then(|a| self.tuning.behaviour_profile(&a.behaviour));
            let behaviour = match behaviour {
                Ok(b) => b,
                Err(e) => {
                    agent.set_command(AgentCommand::idle(display));
                    problems.push(TickProblem::Behaviour {
                        agent: index,
                        message: e.to_string(),
                    });
                    continue;
                }
            };
            let input = BrainInput {
                awareness,
                position: agent.pose().position,
                reached_target: agent.reached(),
                dt,
            };
            let intent = agent.brain_mut().think(behaviour, &input);
            agent.set_command(AgentCommand::from_intent(&intent, display));
            if intent.shout {
                let intruder_at = awareness.focus.unwrap_or(input.position);
                alarms.push((index, intruder_at));
            }
        }
        let mut next = Vec::with_capacity(alarms.len());
        for (agent, intruder_at) in alarms {
            self.shout(agent, intruder_at, &mut next);
        }
        self.pending_alarms = next;
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tick_tests;

#[cfg(test)]
mod door_tests;

#[cfg(test)]
mod interact_tests;

#[cfg(test)]
mod mission_tests;

#[cfg(test)]
mod challenge_tests;
