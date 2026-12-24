//! Шум двери героя по походке в момент нажатия F.

use super::PlayerState;
use crate::locomotion::Gait;
use crate::noise::NoiseEvent;

impl PlayerState {
    /// Вид шума двери по походке этого кадра: рывок — хлопок `door_slam`; подкат —
    /// обычный `door_open` (скрежет подката шумит сам, отдельно); присед, медленный шаг или зажатый
    /// медленный шаг (и стоя) — `door_open_quiet`; прочее (ход, бег трусцой, стоя) — `door_open`.
    /// Походка — последний шаг модели и намерение этого кадра.
    pub fn door_noise(&self) -> NoiseEvent {
        match self.last.map(|s| s.gait) {
            Some(Gait::Run) => NoiseEvent::DoorSlam,
            Some(Gait::Slide) => NoiseEvent::DoorOpen,
            gait if self.motor.crouching()
                || self.intent.locomotion.slow
                || matches!(gait, Some(Gait::Sneak | Gait::SlowWalk)) =>
            {
                NoiseEvent::DoorOpenQuiet
            }
            _ => NoiseEvent::DoorOpen,
        }
    }
}
