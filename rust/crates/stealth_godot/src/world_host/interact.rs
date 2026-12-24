//! Взаимодействие героя для Godot: ответ ядра об объекте в фокусе
//! (`query_interact`), команда F (`CMD_INTERACT`, `WorldCommands.interact`), отказ
//! `EV_INTERACT_REFUSED` (только игроку: подсказка и звук) и коды, по которым `InteractionService` и
//! `Door` читают ответы и события. Правило — `stealth_core::world::interact`.

use godot::prelude::*;
use stealth_core::noise::NoiseEvent;
use stealth_core::world::{DoorSwing, InteractKind, InteractRefusal, InteractVerb};

use super::WorldHost;
use super::dict::{Refusal, codes, interact_target_of, keys};

#[godot_api(secondary)]
impl WorldHost {
    /// Герой нажал F на объекте: `target_kind` (`INTERACT_*`), `target` (id).
    #[constant]
    const CMD_INTERACT: i64 = codes::CMD_INTERACT;
    /// Взаимодействие отказано (только игроку): `target_kind`, `target`, `refusal` (`REFUSAL_*`).
    #[constant]
    const EV_INTERACT_REFUSED: i64 = codes::EV_INTERACT_REFUSED;
    #[constant]
    const INTERACT_DOOR: i64 = InteractKind::Door.code();
    #[constant]
    const VERB_OPEN: i64 = InteractVerb::Open.code();
    #[constant]
    const VERB_CLOSE: i64 = InteractVerb::Close.code();
    /// `refusal` в ответе, когда отказа нет.
    #[constant]
    const REFUSAL_NONE: i64 = -1;
    /// Дверь заперта, ключа у героя нет.
    #[constant]
    const REFUSAL_LOCKED: i64 = InteractRefusal::Locked.code();
    /// В ходе створки тело или живой агент: дверь не закрыть.
    #[constant]
    const REFUSAL_BLOCKED: i64 = InteractRefusal::Blocked.code();
    /// Герой занят (вис, перемещение, поза устранения): подсказки нет.
    #[constant]
    const REFUSAL_BUSY: i64 = InteractRefusal::Busy.code();
    /// Объект дальше досягаемости героя: подсказки нет, F ничего не делает.
    #[constant]
    const REFUSAL_OUT_OF_REACH: i64 = InteractRefusal::OutOfReach.code();
    /// Сторона створки в `door_state_changed`: по лицевой оси двери.
    #[constant]
    const SWING_FRONT: i64 = DoorSwing::Front.code();
    /// Против лицевой оси.
    #[constant]
    const SWING_BACK: i64 = DoorSwing::Back.code();
    /// Шумы двери героя: обычная походка, тихая, хлопок на рывке.
    #[constant]
    const NOISE_DOOR_OPEN: i64 = NoiseEvent::DoorOpen.code();
    #[constant]
    const NOISE_DOOR_OPEN_QUIET: i64 = NoiseEvent::DoorOpenQuiet.code();
    #[constant]
    const NOISE_DOOR_SLAM: i64 = NoiseEvent::DoorSlam.code();

    /// Что сделает F на объекте `kind` (`INTERACT_*`) с id `id`: `{allowed, verb, refusal}`
    /// (`VERB_*`, `REFUSAL_*`). Неизвестный объект или мир до `setup` — пустой словарь (ошибка в
    /// логе один раз).
    #[func]
    fn query_interact(&mut self, kind: i64, id: GString) -> VarDictionary {
        let result = interact_target_of(kind, &id).and_then(|target| {
            let world = self.world.as_ref().ok_or_else(Refusal::before_setup)?;
            world.query_interact(&target).map_err(Refusal::from)
        });
        let mut answer = VarDictionary::new();
        match result {
            Ok(found) => {
                answer.set(keys::ALLOWED, found.allowed());
                answer.set(keys::VERB, found.verb.code());
                answer.set(
                    keys::REFUSAL,
                    found.refusal.map_or(Self::REFUSAL_NONE, |r| r.code()),
                );
            }
            Err(refusal) => self.report_refusal("query_interact", Err(refusal)),
        }
        answer
    }
}
