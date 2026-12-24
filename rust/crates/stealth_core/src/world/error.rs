//! Ошибки мира: неверный вызов со стороны движка или данных. Правила мира не паникуют.

use super::ids::{AgentIndex, ArchetypeId, ContentId};
use crate::noise::NoiseEvent;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WorldError {
    #[error("агент «{content}»: архетипа «{archetype}» нет в guards.toml")]
    UnknownArchetype {
        content: ContentId,
        archetype: ArchetypeId,
    },
    #[error("агент «{0}» уже есть в мире")]
    DuplicateContent(ContentId),
    #[error("агентов больше, чем вмещает индекс")]
    TooManyAgents,
    #[error("агента {0} нет в мире")]
    UnknownAgent(AgentIndex),
    #[error("шум «{}» порождает только ядро", .0.key())]
    CoreOnlyNoise(NoiseEvent),
    #[error("у шума «{}» нет радиуса в noise.toml → [events]", .0.key())]
    NoiseWithoutRadius(NoiseEvent),
    #[error("шум «{}»: радиус {radius} — не конечное неотрицательное число", .event.key())]
    InvalidNoiseRadius { event: NoiseEvent, radius: f32 },
    #[error("шум «{}»: позиция {position} — не конечная", .event.key())]
    InvalidNoisePosition {
        event: NoiseEvent,
        position: glam::Vec3,
    },
    #[error("у шума «{}» нет класса угрозы в noise.toml → [threat]", .0.key())]
    NoiseWithoutThreat(NoiseEvent),
    #[error("профиля цели «{0}» нет в perception.toml → [targets]")]
    UnknownTargetProfile(String),
    #[error("цель восприятия «{profile}»: нет точки «{point}» из perception.toml → [targets]")]
    MissingTargetPoint { profile: String, point: String },
    #[error("{what}: не конечное число")]
    NonFinite { what: &'static str },
    #[error("отчёт тела игрока без его шага в этом кадре (player_step)")]
    PlayerNotStepped,
    #[error("{what}: пустой id (или из одних пробелов)")]
    BlankId { what: &'static str },
    #[error("двери «{0}» нет в мире")]
    UnknownDoor(ContentId),
    #[error("дверь «{door}»: неверная зона — {reason}")]
    BadDoorZone {
        door: ContentId,
        reason: &'static str,
    },
    #[error("дверь «{0}» уже есть в мире")]
    DuplicateDoor(ContentId),
    #[error("{what}: шаг кадра {dt} отрицательный")]
    NegativeDelta { what: &'static str, dt: f64 },
    #[error("миссия уже начата")]
    MissionAlreadyStarted,
    #[error("цель миссии «{objective}»: агента «{target}» нет в мире")]
    UnknownMissionTarget {
        objective: ContentId,
        target: ContentId,
    },
    #[error("миссия: {0}")]
    BadMission(String),
    #[error("испытание не начато: команде испытания не к чему относиться")]
    NoChallenge,
    #[error("испытания «{0}» нет в данных уровня (challenges/)")]
    UnknownChallenge(String),
    #[error("испытание «{challenge}»: зерно мира {world} не равно зерну испытания {expected}")]
    ChallengeSeedMismatch {
        challenge: ContentId,
        world: u64,
        expected: u64,
    },
}
