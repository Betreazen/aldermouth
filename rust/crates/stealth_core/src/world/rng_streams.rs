//! Потоки ГСЧ мира.
//!
//! Зерно забега `RunSeed` задаётся при старте миссии и пишется в сохранение и трек. У каждого
//! агента свой поток — `Pcg32::new(seed, stable_hash(content_id))`, у служб мира (облава,
//! маскировка, подкрепления) — свои.

use serde::{Deserialize, Serialize};

use super::ids::ContentId;
use crate::rng::{Pcg32, stable_hash};

/// Зерно забега.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RunSeed(pub u64);

/// Поток службы мира.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldStream {
    /// Отряд: облава и раздача точек поиска.
    Squad,
    /// Маскирующие источники (паузы прибоя).
    Masking,
    /// Подкрепления колокола.
    Reinforcements,
}

impl WorldStream {
    /// Номер потока PCG. Потоки агентов — 64-битные хеши `ContentId`; совпасть с малым числом они
    /// практически не могут.
    const fn stream_id(self) -> u64 {
        match self {
            Self::Squad => 1,
            Self::Masking => 2,
            Self::Reinforcements => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RngStreams {
    seed: RunSeed,
    squad: Pcg32,
    masking: Pcg32,
    reinforcements: Pcg32,
}

impl RngStreams {
    pub fn new(seed: RunSeed) -> Self {
        let stream = |s: WorldStream| Pcg32::new(seed.0, s.stream_id());
        Self {
            seed,
            squad: stream(WorldStream::Squad),
            masking: stream(WorldStream::Masking),
            reinforcements: stream(WorldStream::Reinforcements),
        }
    }

    pub const fn seed(&self) -> RunSeed {
        self.seed
    }

    pub fn world_mut(&mut self, stream: WorldStream) -> &mut Pcg32 {
        match stream {
            WorldStream::Squad => &mut self.squad,
            WorldStream::Masking => &mut self.masking,
            WorldStream::Reinforcements => &mut self.reinforcements,
        }
    }

    /// Начальное состояние потока агента: зависит только от зерна и `ContentId`, поэтому не
    /// зависит от порядка появления агентов.
    pub fn agent_stream(&self, content: &ContentId) -> Pcg32 {
        Pcg32::new(self.seed.0, stable_hash(content.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_stream_depends_on_seed_and_content() {
        let a = RngStreams::new(RunSeed(1));
        let b = RngStreams::new(RunSeed(2));
        let sergeant = ContentId::new("sergeant");
        let watchman = ContentId::new("watchman");
        assert_eq!(
            a.agent_stream(&sergeant),
            RngStreams::new(RunSeed(1)).agent_stream(&sergeant)
        );
        assert_ne!(a.agent_stream(&sergeant), b.agent_stream(&sergeant));
        assert_ne!(a.agent_stream(&sergeant), a.agent_stream(&watchman));
    }

    #[test]
    fn world_streams_are_independent() {
        let mut s = RngStreams::new(RunSeed(7));
        let squad = s.world_mut(WorldStream::Squad).next_u32();
        let masking = s.world_mut(WorldStream::Masking).next_u32();
        let reinforcements = s.world_mut(WorldStream::Reinforcements).next_u32();
        assert_ne!(squad, masking);
        assert_ne!(masking, reinforcements);
        assert_eq!(s.seed(), RunSeed(7));
    }
}
