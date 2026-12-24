//! Правила дверей в такте мира: регистрация, ключи, `OpenDoor`, удержание и
//! автозакрытие. Состояние — `doors.rs`.

use glam::Vec3;

use super::doors::{DoorChange, DoorState, DoorZone, require_id};
use super::error::WorldError;
use super::event::WorldEvent;
use super::ids::{AgentIndex, ContentId};
use super::{TickProblem, World};

impl World {
    /// Регистрирует дверь уровня: закрытую, с ключом — запертую. `zone` — проём и ход створки от
    /// Godot (данные удержания, не геометрия лучей). Пока ядро не читает данные уровня само, двери
    /// присылает Godot.
    pub fn add_door(
        &mut self,
        content: ContentId,
        zone: DoorZone,
        key: Option<ContentId>,
    ) -> Result<(), WorldError> {
        self.doors.add(content, zone, key)
    }

    /// Ключ на пояс агенту (`placement.toml [[keys]]`).
    pub fn give_key(&mut self, agent: AgentIndex, key: ContentId) -> Result<(), WorldError> {
        require_id(&key, "ключ")?;
        self.agents
            .get_mut(agent)
            .ok_or(WorldError::UnknownAgent(agent))?
            .set_key(key);
        Ok(())
    }

    /// Дверь по id; `None` — такой нет.
    pub fn door(&self, content: &ContentId) -> Option<&DoorState> {
        self.doors.get(content)
    }

    /// Двери по порядку `ContentId`.
    pub fn doors(&self) -> impl Iterator<Item = &DoorState> {
        self.doors.iter()
    }

    pub(super) fn known_door(&self, door: &ContentId) -> Result<(), WorldError> {
        self.doors
            .get(door)
            .map(|_| ())
            .ok_or_else(|| WorldError::UnknownDoor(door.clone()))
    }

    /// Команда `OpenDoor`. Живой агент открывает дверь (уже открытую — перезапускает её отсчёт);
    /// запертую — только с её ключом. Без ключа у закрытой запертой — проблема такта `DoorLocked`;
    /// у уже открытой — ничего: таймер продлевает только тот, кто вправе открыть, иначе запертую
    /// дверь держали бы открытой чужие просьбы.
    pub(super) fn open_door(&mut self, agent: AgentIndex, door: &ContentId) {
        // Выведенный из строя ничего не открывает: команда, отправленная до устранения, просто не
        // исполняется — исход один, событие о нём было (`AgentDown`).
        let Some(found) = self.agents.get(agent).filter(|a| a.is_active()) else {
            return;
        };
        // Дверь проверена в `push`, а двери из мира не удаляются: ветка — только предохранитель.
        let Some(state) = self.doors.get(door) else {
            return;
        };
        if !state.opens_with(found.key()) {
            if !state.is_open() {
                self.problems.push(TickProblem::DoorLocked {
                    agent,
                    door: door.clone(),
                });
            }
            return;
        }
        // Охрана открывает дверь в сторону, заданную сценой: как.
        let swing = state.zone().authored_swing();
        if let Some(change) = self.doors.open(door, self.clock.world_time(), swing) {
            self.push_door_event(change);
        }
    }

    /// Удержание и автозакрытие. Держат: живой агент и герой — ближе `hold_radius` по 3D на
    /// этаже двери (полоса `hold_height`); тело — только в проёме или ходе створки. Створка сквозь
    /// тело — видимый дефект, а закрытие поверх тела сделало бы порог тайником (против):
    /// открытая дверь с телом — честная улика. Тело в 2–4 м вне зоны дверь не держит.
    ///
    /// Точки: ступни живого агента, начало цели героя (узел `Target` на ступнях), тело — начало его
    /// цели восприятия, а пока его не присылали — поза, в которой агента вывели из строя.
    pub(super) fn close_doors(&mut self) {
        if !self.doors.iter().any(DoorState::is_open) {
            return;
        }
        let tuning = &self.tuning.world.doors;
        let (radius, band) = (tuning.hold_radius, tuning.hold_height);
        let mut living: Vec<Vec3> = self.targets.player_origin().into_iter().collect();
        living.extend(
            self.agents
                .iter()
                .filter(|(_, a)| a.is_active())
                .map(|(_, a)| a.pose().position),
        );
        let bodies = self.body_points();
        let held = |zone: &DoorZone| {
            living.iter().any(|p| zone.near(*p, radius, band))
                || bodies.iter().any(|b| zone.covers(*b, band))
        };
        let changes = self
            .doors
            .step(self.clock.world_time(), tuning.auto_close_after, held);
        for change in changes {
            self.push_door_event(change);
        }
    }

    /// Точки тел для правила удержания: начало цели восприятия тела, а пока его не присылали — поза,
    /// в которой агента вывели из строя.
    pub(super) fn body_points(&self) -> Vec<Vec3> {
        self.downed
            .iter()
            .filter_map(|&agent| {
                let pose = self.agents.get(agent)?.pose().position;
                Some(self.targets.body_origin(agent).unwrap_or(pose))
            })
            .collect()
    }

    pub(super) fn push_door_event(&mut self, change: DoorChange) {
        let DoorChange {
            door,
            open,
            locked,
            swing,
        } = change;
        let event = WorldEvent::DoorStateChanged {
            door,
            open,
            locked,
            swing,
        };
        self.events.push(self.clock.tick(), event);
    }
}
