//! Словари Godot ↔ ядро для `WorldHost`: команды, события, команда агенту, снимок осведомлённости.
//! Только перевод типов; поле `kind` — константа класса (`CMD_*`, `EV_*`).

use godot::prelude::*;
use stealth_core::awareness::AwarenessSnapshot;
use stealth_core::challenge::{ChallengeEnd, ChallengeMetrics, DirectorEnd};
use stealth_core::noise::NoiseEvent;
use stealth_core::world::{
    Actor, AgentCommand, AgentIndex, Command, ContentId, DownKind, EventRecord, InteractKind,
    InteractTarget, WorldError, WorldEvent,
};

use crate::convert::{to_vec3, to_vector3};

/// Коды видов команд и событий для Godot. Порядок стабилен: на него опираются скрипты.
pub(super) mod codes {
    pub const CMD_EMIT_NOISE: i64 = 0;
    pub const CMD_TAKEDOWN: i64 = 1;
    // 2 — бывшая команда отказа устранения (до): номер не переиспользуется.
    pub const CMD_INCAPACITATE: i64 = 3;
    pub const CMD_RAISE_ALARM: i64 = 4;
    pub const CMD_OPEN_DOOR: i64 = 5;
    pub const CMD_END_CHALLENGE: i64 = 6;
    pub const CMD_INTERACT: i64 = 7;
    pub const EV_AGENT_SPAWNED: i64 = 0;
    pub const EV_NOISE: i64 = 1;
    pub const EV_AGENT_DOWN: i64 = 2;
    pub const EV_TAKEDOWN_REFUSED: i64 = 3;
    pub const EV_BLINK_FINISHED: i64 = 4;
    pub const EV_DOOR_STATE_CHANGED: i64 = 5;
    pub const EV_OBJECTIVE_CHANGED: i64 = 6;
    pub const EV_MISSION_COMPLETED: i64 = 7;
    pub const EV_CHALLENGE_FINISHED: i64 = 8;
    pub const EV_INTERACT_REFUSED: i64 = 9;
    pub const EV_BODY_FOUND: i64 = 10;
    /// `by` в `AgentDown`: игрок (неотрицательное число займёт индекс агента, когда охрана сможет
    /// выводить из строя).
    pub const BY_PLAYER: i64 = -1;
    /// `by` в `AgentDown`: никто (сценарий стенда, отладка).
    pub const BY_NONE: i64 = -2;
}

/// Имена полей словарей.
pub(super) mod keys {
    pub const KIND: &str = "kind";
    pub const SEQ: &str = "seq";
    pub const TICK: &str = "tick";
    pub const EVENT: &str = "event";
    pub const POSITION: &str = "position";
    pub const FORWARD: &str = "forward";
    pub const RADIUS: &str = "radius";
    pub const THREAT: &str = "threat";
    pub const SOURCE: &str = "source";
    pub const AGENT: &str = "agent";
    pub const CONTENT: &str = "content";
    pub const ARCHETYPE: &str = "archetype";
    pub const CAUSE: &str = "cause";
    pub const DOWN_KIND: &str = "down_kind";
    pub const BY: &str = "by";
    pub const VICTIM: &str = "victim";
    pub const BODY: &str = "body";
    pub const REASON: &str = "reason";
    pub const OUTCOME: &str = "outcome";
    pub const FEET: &str = "feet";
    pub const INTRUDER_AT: &str = "intruder_at";
    pub const MOVE_TO: &str = "move_to";
    pub const SPEED: &str = "speed";
    pub const LOOK_AT: &str = "look_at";
    pub const TURN_SPEED: &str = "turn_speed";
    pub const CATCH: &str = "catch";
    pub const AWARENESS: &str = "awareness";
    pub const SUSPICION: &str = "suspicion";
    pub const FOCUS: &str = "focus";
    pub const SEES_INTRUDER: &str = "sees_intruder";
    pub const DOOR: &str = "door";
    pub const OPEN: &str = "open";
    pub const LOCKED: &str = "locked";
    pub const SWING: &str = "swing";
    pub const TARGET: &str = "target";
    pub const TARGET_KIND: &str = "target_kind";
    pub const REFUSAL: &str = "refusal";
    pub const ALLOWED: &str = "allowed";
    pub const VERB: &str = "verb";
    pub const OBJECTIVE: &str = "objective";
    pub const STATUS: &str = "status";
    pub const MISSION: &str = "mission";
    pub const CHALLENGE: &str = "challenge";
    pub const SUCCESS: &str = "success";
    pub const REASON_AGENT: &str = "reason_agent";
    pub const TIME_S: &str = "time_s";
    pub const SCORE: &str = "score";
    pub const METRICS: &str = "metrics";
}

/// Отказ: `kind` — вид ошибки (о каждом лог пишет один раз), `message` — подробности.
pub(super) struct Refusal {
    pub kind: String,
    pub message: String,
}

impl Refusal {
    fn new(kind: impl Into<String>, message: String) -> Self {
        Self {
            kind: kind.into(),
            message,
        }
    }

    pub fn before_setup() -> Self {
        Self::new("before_setup", "вызов до setup".to_owned())
    }

    /// Данные уровня не загрузились: миссии не из чего начаться.
    pub fn level_not_loaded() -> Self {
        Self::new(
            "level_not_loaded",
            "данные уровня не загрузились (LevelData.errors())".to_owned(),
        )
    }

    /// Шаг игрока до `bind_player`.
    pub fn player_unbound() -> Self {
        Self::new(
            "player_unbound",
            "тело игрока не связано (bind_player)".to_owned(),
        )
    }

    /// Узел игрока освобождён, а мир жив (смена сцены).
    pub fn player_freed() -> Self {
        Self::new(
            "player_freed",
            "узел игрока освобождён (bind_player заново)".to_owned(),
        )
    }

    /// Нет пространства физики (узел игрока вне дерева 3D).
    pub fn no_space() -> Self {
        Self::new(
            "no_space",
            "нет пространства физики (узел игрока вне дерева 3D)".to_owned(),
        )
    }

    /// Параллельные массивы разной длины.
    pub fn mismatch(what: &str) -> Self {
        Self::new("length_mismatch", format!("{what}: разное число элементов"))
    }
}

impl From<WorldError> for Refusal {
    fn from(e: WorldError) -> Self {
        let kind = match &e {
            WorldError::UnknownArchetype { .. } => "unknown_archetype",
            WorldError::DuplicateContent(_) => "duplicate_content",
            WorldError::TooManyAgents => "too_many_agents",
            WorldError::UnknownAgent(_) => "unknown_agent",
            WorldError::CoreOnlyNoise(_) => "core_only_noise",
            WorldError::NoiseWithoutRadius(_) => "noise_without_radius",
            WorldError::InvalidNoiseRadius { .. } => "invalid_noise_radius",
            WorldError::InvalidNoisePosition { .. } => "invalid_noise_position",
            WorldError::NoiseWithoutThreat(_) => "noise_without_threat",
            WorldError::UnknownTargetProfile(_) => "unknown_target_profile",
            WorldError::MissingTargetPoint { .. } => "missing_target_point",
            WorldError::NonFinite { .. } => "non_finite",
            WorldError::PlayerNotStepped => "player_not_stepped",
            WorldError::NegativeDelta { .. } => "negative_delta",
            WorldError::UnknownDoor(_) => "unknown_door",
            WorldError::DuplicateDoor(_) => "duplicate_door",
            WorldError::BlankId { .. } => "blank_id",
            WorldError::BadDoorZone { .. } => "bad_door_zone",
            WorldError::MissionAlreadyStarted => "mission_already_started",
            WorldError::UnknownMissionTarget { .. } => "unknown_mission_target",
            WorldError::BadMission(_) => "bad_mission",
            WorldError::NoChallenge => "no_challenge",
            WorldError::UnknownChallenge(_) => "unknown_challenge",
            WorldError::ChallengeSeedMismatch { .. } => "challenge_seed_mismatch",
        };
        Self::new(kind, e.to_string())
    }
}

/// Индекс агента из числа Godot; вне `u32` — отказ.
pub(super) fn agent_index(i: i64) -> Result<AgentIndex, Refusal> {
    u32::try_from(i)
        .map(AgentIndex::new)
        .map_err(|_| Refusal::new("bad_agent_index", format!("неверный индекс агента {i}")))
}

pub(super) fn parse_command(dict: &VarDictionary) -> Result<Command, Refusal> {
    let agent = |key: &str| field::<i64>(dict, key).and_then(agent_index);
    match field::<i64>(dict, keys::KIND)? {
        codes::CMD_EMIT_NOISE => {
            let code = field::<i64>(dict, keys::EVENT)?;
            let event = NoiseEvent::from_code(code).ok_or_else(|| {
                Refusal::new("unknown_noise", format!("неизвестный вид шума {code}"))
            })?;
            let source = optional::<i64>(dict, keys::SOURCE)?
                .map(agent_index)
                .transpose()?;
            Ok(Command::EmitNoise {
                event,
                position: to_vec3(field::<Vector3>(dict, keys::POSITION)?),
                radius: optional::<f32>(dict, keys::RADIUS)?,
                source,
            })
        }
        codes::CMD_TAKEDOWN => {
            let code = field::<i64>(dict, keys::DOWN_KIND)?;
            let kind = DownKind::from_code(code).ok_or_else(|| {
                Refusal::new(
                    "unknown_down_kind",
                    format!("неизвестный вид устранения {code}"),
                )
            })?;
            Ok(Command::Takedown {
                victim: agent(keys::VICTIM)?,
                kind,
            })
        }
        codes::CMD_INCAPACITATE => Ok(Command::Incapacitate {
            agent: agent(keys::AGENT)?,
        }),
        codes::CMD_RAISE_ALARM => Ok(Command::RaiseAlarm {
            agent: agent(keys::AGENT)?,
            intruder_at: to_vec3(field::<Vector3>(dict, keys::INTRUDER_AT)?),
        }),
        codes::CMD_OPEN_DOOR => Ok(Command::OpenDoor {
            agent: agent(keys::AGENT)?,
            door: ContentId::new(field::<GString>(dict, keys::DOOR)?.to_string()),
        }),
        codes::CMD_INTERACT => Ok(Command::Interact {
            target: interact_target(dict)?,
        }),
        codes::CMD_END_CHALLENGE => {
            let code = field::<i64>(dict, keys::REASON)?;
            let reason = DirectorEnd::from_code(code).ok_or_else(|| {
                Refusal::new(
                    "unknown_challenge_end",
                    format!("неизвестная причина конца испытания {code}"),
                )
            })?;
            Ok(Command::EndChallenge { reason })
        }
        other => Err(Refusal::new(
            "unknown_command",
            format!("неизвестный вид команды {other}"),
        )),
    }
}

/// Объект взаимодействия команды: `target_kind` (`WorldHost.INTERACT_*`) и `target` (id).
pub(super) fn interact_target(dict: &VarDictionary) -> Result<InteractTarget, Refusal> {
    let code = field::<i64>(dict, keys::TARGET_KIND)?;
    interact_target_of(code, &field::<GString>(dict, keys::TARGET)?)
}

/// Объект взаимодействия по коду вида (`WorldHost.INTERACT_*`) и id.
pub(super) fn interact_target_of(code: i64, id: &GString) -> Result<InteractTarget, Refusal> {
    let kind = InteractKind::from_code(code).ok_or_else(|| {
        Refusal::new(
            "unknown_interact_kind",
            format!("неизвестный вид взаимодействия {code}"),
        )
    })?;
    let id = ContentId::new(id.to_string());
    Ok(InteractTarget { kind, id })
}

fn field<T: FromGodot>(dict: &VarDictionary, key: &str) -> Result<T, Refusal> {
    optional(dict, key)?
        .ok_or_else(|| Refusal::new(format!("missing:{key}"), format!("нет поля «{key}»")))
}

/// Поле, которого может не быть: отсутствие и `null` — `None`.
fn optional<T: FromGodot>(dict: &VarDictionary, key: &str) -> Result<Option<T>, Refusal> {
    match dict.get(key) {
        Some(value) if !value.is_nil() => value
            .try_to::<T>()
            .map(Some)
            .map_err(|e| Refusal::new(format!("type:{key}"), format!("поле «{key}»: {e}"))),
        _ => Ok(None),
    }
}

pub(super) fn nil_or<T: ToGodot>(value: Option<T>) -> Variant {
    value.map_or(Variant::nil(), |v| v.to_variant())
}

pub(super) fn record_to_dictionary(record: &EventRecord) -> VarDictionary {
    let mut dict = VarDictionary::new();
    dict.set(keys::SEQ, saturating_i64(record.seq));
    dict.set(keys::TICK, saturating_i64(record.tick.0));
    match &record.event {
        WorldEvent::AgentSpawned {
            agent,
            content,
            archetype,
            pose,
        } => {
            dict.set(keys::KIND, codes::EV_AGENT_SPAWNED);
            dict.set(keys::AGENT, i64::from(agent.get()));
            dict.set(keys::CONTENT, content.as_str());
            dict.set(keys::ARCHETYPE, archetype.as_str());
            dict.set(keys::POSITION, to_vector3(pose.position));
            dict.set(keys::FORWARD, to_vector3(pose.forward));
        }
        WorldEvent::Noise {
            event,
            position,
            radius,
            threat,
            source,
        } => {
            dict.set(keys::KIND, codes::EV_NOISE);
            dict.set(keys::EVENT, event.code());
            dict.set(keys::POSITION, to_vector3(*position));
            dict.set(keys::RADIUS, *radius);
            dict.set(keys::THREAT, &nil_or(threat.map(|t| t.code())));
            dict.set(keys::SOURCE, &nil_or(source.map(|a| i64::from(a.get()))));
        }
        WorldEvent::AgentDown {
            agent,
            kind,
            cause,
            by,
        } => {
            dict.set(keys::KIND, codes::EV_AGENT_DOWN);
            dict.set(keys::AGENT, i64::from(agent.get()));
            dict.set(keys::DOWN_KIND, kind.code());
            dict.set(keys::CAUSE, cause.code());
            dict.set(keys::BY, actor_code(*by));
        }
        WorldEvent::BodyFound { agent, body, kind } => {
            dict.set(keys::KIND, codes::EV_BODY_FOUND);
            dict.set(keys::AGENT, i64::from(agent.get()));
            dict.set(keys::BODY, i64::from(body.get()));
            dict.set(keys::DOWN_KIND, kind.code());
        }
        WorldEvent::TakedownRefused { victim, reason } => {
            dict.set(keys::KIND, codes::EV_TAKEDOWN_REFUSED);
            dict.set(keys::VICTIM, i64::from(victim.get()));
            dict.set(keys::REASON, reason.code());
        }
        WorldEvent::BlinkFinished { outcome, feet } => {
            dict.set(keys::KIND, codes::EV_BLINK_FINISHED);
            dict.set(keys::OUTCOME, outcome.code());
            dict.set(keys::FEET, to_vector3(*feet));
        }
        WorldEvent::DoorStateChanged {
            door,
            open,
            locked,
            swing,
        } => {
            dict.set(keys::KIND, codes::EV_DOOR_STATE_CHANGED);
            dict.set(keys::DOOR, door.as_str());
            dict.set(keys::OPEN, *open);
            dict.set(keys::LOCKED, *locked);
            dict.set(keys::SWING, swing.code());
        }
        WorldEvent::InteractRefused { target, refusal } => {
            dict.set(keys::KIND, codes::EV_INTERACT_REFUSED);
            dict.set(keys::TARGET_KIND, target.kind.code());
            dict.set(keys::TARGET, target.id.as_str());
            dict.set(keys::REFUSAL, refusal.code());
        }
        WorldEvent::ObjectiveChanged { objective, status } => {
            dict.set(keys::KIND, codes::EV_OBJECTIVE_CHANGED);
            dict.set(keys::OBJECTIVE, objective.as_str());
            dict.set(keys::STATUS, status.code());
        }
        WorldEvent::MissionCompleted { mission } => {
            dict.set(keys::KIND, codes::EV_MISSION_COMPLETED);
            dict.set(keys::MISSION, mission.as_str());
        }
        WorldEvent::ChallengeFinished { .. } => challenge_fields(&mut dict, &record.event),
    }
    dict
}

/// Итог испытания: `challenge` (id), `success`, `reason` — ключ причины (`completed`, `time_up`,
/// `limit_blinks`, `awareness_suspicious`, `blink_fall` …), `reason_agent` — id агента у причины
/// «внимание» (иначе пусто), `time_s`, `score`, `metrics` — словарь метрик ядра (`blinks`,
/// `blink_outcomes`, `wasted_presses`, `wasted_by_reason`, `takedowns`).
fn challenge_fields(dict: &mut VarDictionary, event: &WorldEvent) {
    let WorldEvent::ChallengeFinished {
        challenge,
        success,
        end,
        time_s,
        score,
        metrics,
    } = event
    else {
        return;
    };
    let agent = match end {
        ChallengeEnd::Awareness { agent, .. } => agent.as_str(),
        _ => "",
    };
    dict.set(keys::KIND, codes::EV_CHALLENGE_FINISHED);
    dict.set(keys::CHALLENGE, challenge.as_str());
    dict.set(keys::SUCCESS, *success);
    dict.set(keys::REASON, end.key().as_str());
    dict.set(keys::REASON_AGENT, agent);
    dict.set(keys::TIME_S, *time_s);
    dict.set(keys::SCORE, *score);
    dict.set(keys::METRICS, &metrics_to_dictionary(metrics));
}

/// Метрики испытания — словарь с целыми числами; контракт ключей строки итога JSONL:
/// `blinks`, `blink_outcomes` (`stand`, `hang`, `fall`), `wasted_presses`, `wasted_by_reason`
/// (`too_far`, `height_gap`, `not_behind`, `victim_alerted`, `obstructed`, `no_room`), `takedowns`,
/// `mantles` и `climb_height_m` (число, м).
pub(super) fn metrics_to_dictionary(m: &ChallengeMetrics) -> VarDictionary {
    let o = &m.blink_outcomes;
    let r = &m.wasted_by_reason;
    let outcomes = counts(&[("stand", o.stand), ("hang", o.hang), ("fall", o.fall)]);
    let reasons = counts(&[
        ("too_far", r.too_far),
        ("height_gap", r.height_gap),
        ("not_behind", r.not_behind),
        ("victim_alerted", r.victim_alerted),
        ("obstructed", r.obstructed),
        ("no_room", r.no_room),
    ]);
    let mut dict = counts(&[
        ("blinks", m.blinks),
        ("wasted_presses", m.wasted_presses),
        ("takedowns", m.takedowns),
        ("mantles", m.mantles),
    ]);
    dict.set("blink_outcomes", &outcomes);
    dict.set("wasted_by_reason", &reasons);
    dict.set("climb_height_m", m.climb_height_m);
    dict
}

/// Словарь счётчиков: имя → целое.
fn counts(pairs: &[(&str, u32)]) -> VarDictionary {
    let mut dict = VarDictionary::new();
    for &(key, value) in pairs {
        dict.set(key, i64::from(value));
    }
    dict
}

/// Команда агенту: `move_to` и `look_at` — `Vector3` или `null`.
pub(super) fn command_to_dictionary(command: &AgentCommand) -> VarDictionary {
    let mut dict = VarDictionary::new();
    dict.set(keys::MOVE_TO, &nil_or(command.move_to.map(to_vector3)));
    dict.set(keys::SPEED, command.speed);
    dict.set(keys::LOOK_AT, &nil_or(command.look_at.map(to_vector3)));
    dict.set(keys::TURN_SPEED, command.turn_speed);
    dict.set(keys::CATCH, command.catch_intruder);
    dict.set(keys::AWARENESS, command.display.awareness.code());
    dict.set(keys::SUSPICION, command.display.suspicion);
    dict
}

/// Снимок осведомлённости живого агента (отладка, тесты): `focus` — `Vector3` или `null`.
pub(super) fn snapshot_to_dictionary(snapshot: &AwarenessSnapshot) -> VarDictionary {
    let mut dict = VarDictionary::new();
    dict.set(keys::AWARENESS, snapshot.state.code());
    dict.set(keys::SUSPICION, snapshot.suspicion);
    dict.set(keys::FOCUS, &nil_or(snapshot.focus.map(to_vector3)));
    dict.set(keys::SEES_INTRUDER, snapshot.sees_intruder);
    dict
}

/// «Кто» для Godot: `BY_PLAYER` или `BY_NONE`.
fn actor_code(by: Option<Actor>) -> i64 {
    match by {
        Some(Actor::Player) => codes::BY_PLAYER,
        None => codes::BY_NONE,
    }
}

fn saturating_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}
