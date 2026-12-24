//! События ядро → Godot: пишутся во время такта со сквозным номером `seq`, после такта
//! `World::drain_events` отдаёт их подписчикам.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::agents::{Actor, DownCause, DownKind, Pose};
use super::clock::Tick;
use super::doors::DoorSwing;
use super::ids::{AgentIndex, ArchetypeId, ContentId};
use super::interact::{InteractRefusal, InteractTarget};
use crate::challenge::{ChallengeEnd, ChallengeMetrics};
use crate::mission::ObjectiveStatus;
use crate::noise::{NoiseEvent, NoiseThreat};
use crate::takedown::TakedownBlock;
use crate::traversal::BlinkOutcome;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorldEvent {
    /// Агент появился в мире: по нему Godot связывает или создаёт узел охранника.
    AgentSpawned {
        agent: AgentIndex,
        content: ContentId,
        archetype: ArchetypeId,
        pose: Pose,
    },
    /// Шум в мире: звук, отладка, телеметрия.
    Noise {
        event: NoiseEvent,
        position: Vec3,
        radius: f32,
        /// Класс подозрительного шума; `None` — крик тревоги охранника.
        threat: Option<NoiseThreat>,
        source: Option<AgentIndex>,
    },
    /// Агент выведен из строя: охранник в Godot падает, тело становится целью восприятия. `by` —
    /// кто вывел; `None` — никто (сценарий стенда, отладка).
    AgentDown {
        agent: AgentIndex,
        /// В сохранении — `down_kind`: поле `kind` занято тегом варианта.
        #[serde(rename = "down_kind")]
        kind: DownKind,
        cause: DownCause,
        by: Option<Actor>,
    },
    /// Устранение не сработало: причина для подсказок, метрик испытаний и телеметрии.
    /// `victim` — намеченная жертва, на которой правило отказало.
    TakedownRefused {
        victim: AgentIndex,
        reason: TakedownBlock,
    },
    /// Рывок телепорта игрока кончился: встал, повис или падает (испытание И3 —,
    /// телеметрия). `feet` — где оказались ступни.
    BlinkFinished { outcome: BlinkOutcome, feet: Vec3 },
    /// Дверь открылась или закрылась: Godot включает или выключает створку — она
    /// же перекрывает зрение и глушит звук охране и уху игрока. `locked` — замок
    /// закрыт: охранник с ключом проходит, не отпирая. `swing` — куда уходит створка (герой
    /// открывает от себя); Godot ведёт её туда за `world.toml [doors] open_time`.
    DoorStateChanged {
        door: ContentId,
        open: bool,
        locked: bool,
        swing: DoorSwing,
    },
    /// Взаимодействие героя отказано: подсказка и звук только игроку (запертая
    /// дверь — звук ручки). Шума для охраны нет.
    InteractRefused {
        target: InteractTarget,
        refusal: InteractRefusal,
    },
    /// Цель миссии сменила состояние: HUD показывает задачу, маяк зоны
    /// горит, пока цель «дойти» открыта.
    ObjectiveChanged {
        objective: ContentId,
        status: ObjectiveStatus,
    },
    /// Все обязательные цели выполнены: экран итога. Статистика итога придёт с `MissionStats`.
    MissionCompleted { mission: ContentId },
    /// Испытание кончилось: экран итога и строка итога JSONL. Ровно одно за
    /// испытание; `time_s` — секунды мира от старта, `score` — по формуле данных, не меньше 0, у
    /// провала — 0.
    ChallengeFinished {
        challenge: ContentId,
        success: bool,
        end: ChallengeEnd,
        time_s: f64,
        score: f64,
        metrics: ChallengeMetrics,
    },
    /// Охранник нашёл тело. На поведение охраны вид тела не влияет (оба поднимают поиск),
    /// только на реплику. Каждый охранник находит тело один раз.
    ///
    /// Вид тела — на момент находки: оглушённый может погибнуть позже (падение). Счёт итога
    /// берёт не это событие, а `Life` тела на конец миссии.
    BodyFound {
        agent: AgentIndex,
        body: AgentIndex,
        /// В сохранении — `down_kind`: поле `kind` занято тегом варианта.
        #[serde(rename = "down_kind")]
        kind: DownKind,
    },
}

/// Событие с номером и тактом, в котором оно случилось.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventRecord {
    /// Сквозной номер за всю миссию, без пропусков.
    pub seq: u64,
    pub tick: Tick,
    pub event: WorldEvent,
}

/// Исходящая очередь. Номер продолжается после загрузки: он сериализуется вместе с миром.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EventQueue {
    next_seq: u64,
    pending: Vec<EventRecord>,
}

impl EventQueue {
    pub(crate) fn push(&mut self, tick: Tick, event: WorldEvent) {
        self.pending.push(EventRecord {
            seq: self.next_seq,
            tick,
            event,
        });
        self.next_seq += 1;
    }

    pub(crate) fn drain(&mut self) -> Vec<EventRecord> {
        std::mem::take(&mut self.pending)
    }

    /// Сколько событий ждёт выдачи: с этого номера начнутся события следующего шага.
    pub(crate) fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// События, записанные после того, как в очереди было `first` событий.
    pub(crate) fn pending_since(&self, first: usize) -> &[EventRecord] {
        debug_assert!(
            first <= self.pending.len(),
            "начало такта за концом очереди"
        );
        self.pending.get(first..).unwrap_or_default()
    }
}
