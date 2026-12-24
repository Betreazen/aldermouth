//! Потолки лучей восприятия за такт (`simulation.toml [perception] max_vision_rays_per_tick`,
//! `max_hearing_rays_per_tick`). У каждого канала свой потолок: исчерпанный слух не
//! слепит зрение.

use glam::Vec3;

use crate::traversal::{LineChannel, SpatialQuery};

/// Лучи одного канала с потолком. Сверх потолка луч не пускается и считается перекрытым: зрение не
/// видит, звук приглушён. Потолок подобран выше худшего случая, поэтому срабатывание —
/// дефект, о нём такт сообщает (`PerceptionProblem::RayFuse`).
pub(super) struct RayBudget<'q, Q> {
    space: &'q Q,
    channel: LineChannel,
    cap: u32,
    cast: u32,
    refused: bool,
}

impl<'q, Q: SpatialQuery> RayBudget<'q, Q> {
    pub(super) fn new(space: &'q Q, channel: LineChannel, cap: u32) -> Self {
        Self {
            space,
            channel,
            cap,
            cast: 0,
            refused: false,
        }
    }

    pub(super) fn blocked(&mut self, from: Vec3, to: Vec3) -> bool {
        if self.cast >= self.cap {
            self.refused = true;
            return true;
        }
        self.cast += 1;
        self.space.line_blocked(from, to, self.channel)
    }

    pub(super) fn channel(&self) -> LineChannel {
        self.channel
    }

    pub(super) fn cap(&self) -> u32 {
        self.cap
    }

    /// Сколько лучей пущено за такт.
    pub(super) fn cast(&self) -> u32 {
        self.cast
    }

    /// Упёрся ли такт в потолок.
    pub(super) fn refused(&self) -> bool {
        self.refused
    }
}
