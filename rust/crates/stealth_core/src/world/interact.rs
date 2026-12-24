//! Взаимодействие героя с миром: что можно сделать с объектом в фокусе и что
//! выходит из нажатия F. Правило решает ядро, Godot только выбирает объект и показывает ответ.
//!
//! Пока вид один — дверь. Ответ на вопрос (`World::query_interact`) и исполнение команды
//! (`Command::Interact`) идут через один разбор, поэтому подсказка не обещает того, чего команда
//! не сделает.
//!
//! **Дверь.** Закрытую без замка герой открывает, открытую — закрывает. Запертую не открывает:
//! ключей у героя нет, отказ `Locked` — подсказка и звук ручки только игроку, без шума для
//! охраны. Открытую не закрывает, если в зоне хода створки лежит тело, стоит живой агент или сам
//! герой: отказ `Blocked`. Дальше досягаемости (или где герой, неизвестно) — тихий отказ
//! `OutOfReach`: команда `Interact` публичная, и ядро не верит фокусу Godot на слово. Нажатие не останавливает героя: его режим и шаг не меняются. Створка уходит от
//! героя (`DoorZone::away_from` по его ступням). Шум — по походке в момент нажатия
//! (`PlayerState::door_noise`), из середины проёма на высоте груди стоя; радиус и класс — из
//! `noise.toml`.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::World;
use super::doors::{DoorState, DoorZone};
use super::error::WorldError;
use super::event::WorldEvent;
use super::ids::ContentId;
use super::player::chest;
use crate::activity::PlayerActivity;
use crate::perception::system::HeardNoise;

/// Вид объекта взаимодействия. Новый вид — вариант, правило здесь и сцена объекта.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractKind {
    Door,
}

impl InteractKind {
    /// Код для Godot (`WorldHost.INTERACT_*`). Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Door => 0,
        }
    }

    /// Вид по коду из Godot. `None` — неизвестный код.
    pub const fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Door),
            _ => None,
        }
    }
}

/// Объект взаимодействия: вид и id из данных уровня (`test_house.d1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractTarget {
    /// Вид объекта.
    pub kind: InteractKind,
    /// Id из данных уровня.
    pub id: ContentId,
}

impl InteractTarget {
    /// Дверь с id `id` из данных.
    pub fn door(id: &str) -> Self {
        Self {
            kind: InteractKind::Door,
            id: ContentId::new(id),
        }
    }
}

/// Что сделает нажатие (подсказка «F Открыть» / «F Закрыть»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractVerb {
    Open,
    Close,
}

impl InteractVerb {
    /// Код для Godot (`WorldHost.VERB_*`). Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Open => 0,
            Self::Close => 1,
        }
    }
}

/// Почему нельзя.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractRefusal {
    /// Дверь заперта, ключа у героя нет.
    Locked,
    /// В зоне хода створки тело или живой агент: дверь не закрыть.
    Blocked,
    /// Герой занят (вис, перемещение, поза устранения): взаимодействовать нельзя, подсказки нет.
    Busy,
    /// Объект дальше досягаемости героя или где герой, неизвестно: подсказки нет, команда ничего не
    /// делает. Ядро проверяет сам: команда `Interact` публичная, фокус Godot — не правило.
    OutOfReach,
}

impl InteractRefusal {
    /// Код для Godot (`WorldHost.REFUSAL_*`). Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Locked => 0,
            Self::Blocked => 1,
            Self::Busy => 2,
            Self::OutOfReach => 3,
        }
    }

    /// Отказ, о котором игроку не говорят: ни подсказки, ни события, ни звука.
    pub const fn is_silent(self) -> bool {
        match self {
            Self::Busy | Self::OutOfReach => true,
            Self::Locked | Self::Blocked => false,
        }
    }
}

/// Ответ ядра об объекте в фокусе: что сделает нажатие и почему нельзя.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InteractAnswer {
    /// Что сделает нажатие, если можно (у отказа — что сделало бы).
    pub verb: InteractVerb,
    /// `None` — можно.
    pub refusal: Option<InteractRefusal>,
}

impl InteractAnswer {
    /// Нажатие что-то сделает.
    pub const fn allowed(self) -> bool {
        self.refusal.is_none()
    }
}

impl World {
    /// Что сделает F на объекте `target` сейчас (`query_interact`). Неизвестный объект —
    /// ошибка: Godot спросил о том, чего нет в мире.
    pub fn query_interact(&self, target: &InteractTarget) -> Result<InteractAnswer, WorldError> {
        match target.kind {
            InteractKind::Door => {
                let door = self
                    .doors
                    .get(&target.id)
                    .ok_or_else(|| WorldError::UnknownDoor(target.id.clone()))?;
                Ok(self.door_answer(door))
            }
        }
    }

    pub(super) fn known_interact(&self, target: &InteractTarget) -> Result<(), WorldError> {
        self.query_interact(target).map(|_| ())
    }

    /// Команда `Interact` (проверена в `push`): отказ — событие только игроку (кроме тихих: занятому
    /// или далёкому герою подсказки нет, и событие ему ни к чему); иначе действие. Два нажатия в одном такте — два
    /// действия по порядку (открыл и закрыл): так же, как два нажатия в соседних кадрах.
    pub(super) fn interact(&mut self, target: InteractTarget, heard: &mut Vec<HeardNoise>) {
        let Ok(answer) = self.query_interact(&target) else {
            return;
        };
        if let Some(refusal) = answer.refusal {
            if refusal.is_silent() {
                return;
            }
            let event = WorldEvent::InteractRefused { target, refusal };
            self.events.push(self.clock.tick(), event);
            return;
        }
        match target.kind {
            InteractKind::Door => self.use_door(&target.id, answer.verb, heard),
        }
    }

    fn door_answer(&self, door: &DoorState) -> InteractAnswer {
        let verb = if door.is_open() {
            InteractVerb::Close
        } else {
            InteractVerb::Open
        };
        let feet = self.hero_feet();
        let refusal = if !matches!(self.player.activity(), PlayerActivity::Moving { .. }) {
            Some(InteractRefusal::Busy)
        } else if !feet.is_some_and(|f| self.within_reach(door.zone(), f)) {
            Some(InteractRefusal::OutOfReach)
        } else if verb == InteractVerb::Open && !door.opens_with(None) {
            // Ключей у героя нет: запертую он не открывает (честный отказ).
            Some(InteractRefusal::Locked)
        } else if verb == InteractVerb::Close && self.swing_blocked(door, feet) {
            Some(InteractRefusal::Blocked)
        } else {
            None
        };
        InteractAnswer { verb, refusal }
    }

    /// Ступни героя: из отчёта тела этого кадра, без него — из цели восприятия (Godot присылает её
    /// каждый кадр). `None` — где герой, неизвестно.
    fn hero_feet(&self) -> Option<Vec3> {
        self.player_body
            .map(|b| b.feet)
            .or_else(|| self.targets.player_origin())
    }

    /// Досягаемость двери от ступней: дальность фокуса (`interaction.toml [focus] max_distance`,
    /// меряется от глаз) плюс рост глаз стоя и половина проёма — ступни у края проёма, глаза над
    /// ними, середина проёма на пороге.
    fn within_reach(&self, zone: &DoorZone, feet: Vec3) -> bool {
        let reach = self.tuning.interaction.focus.max_distance
            + self.tuning.player.body.stand_eye_height
            + zone.half_width;
        feet.distance_squared(zone.center) <= reach * reach
    }

    /// В зоне хода створки тело, живой агент или сам герой: дверь не закрывается —
    /// створка закрылась бы сквозь них. Открытие зону не проверяет: у открытой двери коллизии нет.
    fn swing_blocked(&self, door: &DoorState, hero: Option<Vec3>) -> bool {
        let zone = door.swept_zone();
        let band = self.tuning.world.doors.hold_height;
        let agents = self
            .agents
            .iter()
            .filter(|(_, a)| a.is_active())
            .map(|(_, a)| a.pose().position);
        agents
            .chain(self.body_points())
            .chain(hero)
            .any(|p| zone.covers(p, band))
    }

    /// Дверь героя: открыть от себя или закрыть, событие двери и шум по походке. Досягаемость и
    /// положение героя проверил `door_answer`.
    fn use_door(&mut self, id: &ContentId, verb: InteractVerb, heard: &mut Vec<HeardNoise>) {
        let (Some(door), Some(feet)) = (self.doors.get(id), self.hero_feet()) else {
            return;
        };
        let zone = *door.zone();
        let change = match verb {
            InteractVerb::Open => {
                let swing = zone.away_from(feet);
                self.doors.open(id, self.clock.world_time(), swing)
            }
            InteractVerb::Close => self.doors.close(id),
        };
        let Some(change) = change else {
            return;
        };
        self.push_door_event(change);
        let event = self.player.door_noise();
        let at = chest(&self.tuning, zone.center, false);
        self.emit_noise(event, at, None, None, heard);
    }
}
