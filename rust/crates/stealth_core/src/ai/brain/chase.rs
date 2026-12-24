//! Исполнитель погони: бежать к нарушителю и поймать, если он рядом и виден. Без состояния.

use glam::Vec3;

use super::{BrainInput, GuardIntent, GuardMode};
use crate::config::BehaviourProfile;

pub(super) fn pursue(
    b: &BehaviourProfile,
    input: &BrainInput,
    target: Option<Vec3>,
    sees: bool,
) -> GuardIntent {
    let catch_intruder =
        sees && target.is_some_and(|f| f.distance(input.position) <= b.catch_distance);
    GuardIntent {
        mode: GuardMode::Chase,
        move_target: target,
        speed: b.chase_speed,
        look_at: target,
        turn_speed: b.turn_speed_deg,
        shout: false,
        catch_intruder,
    }
}
