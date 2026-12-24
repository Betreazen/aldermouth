//! Сборка [`Challenge`] из проверенных данных уровня (`challenges/<id>.toml`).

use super::{Challenge, ChallengeRules};
use crate::level::LevelData;
use crate::mission::{Mission, area, extraction};
use crate::world::{ContentId, RunSeed, WorldError};

impl Challenge {
    /// Испытание `id` уровня. Нет такого — `WorldError::UnknownChallenge`. Цели `reach` ведут к
    /// `extraction` или к областям испытания.
    pub fn from_level(level: &LevelData, id: &str) -> Result<Self, WorldError> {
        let file = level
            .raw()
            .challenges
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| WorldError::UnknownChallenge(id.to_owned()))?;
        let mut areas = vec![extraction(level)];
        areas.extend(file.areas.iter().map(|a| area(&a.id, a.min, a.max)));
        let mission = Mission::from_parts(&file.id, &file.objectives, &file.triggers, &areas)?;
        Ok(Self {
            id: ContentId::new(file.id.as_str()),
            mission,
            seed: RunSeed(file.seed),
            rules: ChallengeRules {
                limits: file.limits.clone(),
                fail: file.fail.clone(),
                score: file.score.clone(),
            },
        })
    }
}
