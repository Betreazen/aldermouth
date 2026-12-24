//! Двери мира для Godot: регистрация дверей уровня, ключ охранника,
//! состояние для тестов и отладки. Открывает дверь команда `CMD_OPEN_DOOR` (`push`), закрывает ядро;
//! смена приходит событием `EV_DOOR_STATE_CHANGED` (`door`, `open`, `locked`), по нему `Door`
//! включает или выключает створку — она же перекрывает лучи зрения и слуха охраны.

use godot::prelude::*;
use stealth_core::glam::Vec3;
use stealth_core::world::{ContentId, DoorStatus, DoorZone};

use super::WorldHost;
use super::dict::{Refusal, agent_index, codes};
use crate::convert::to_vec3;

#[godot_api(secondary)]
impl WorldHost {
    /// Охранник `agent` просит открыть дверь `door` (`WorldCommands.open_door`).
    #[constant]
    const CMD_OPEN_DOOR: i64 = codes::CMD_OPEN_DOOR;
    /// Дверь открылась или закрылась: `door` (id), `open`, `locked`.
    #[constant]
    const EV_DOOR_STATE_CHANGED: i64 = codes::EV_DOOR_STATE_CHANGED;
    /// Состояние двери (`door_status`): открыта.
    #[constant]
    const DOOR_OPEN: i64 = DoorStatus::Open.code();
    /// Закрыта, без замка или с открытым замком.
    #[constant]
    const DOOR_CLOSED: i64 = DoorStatus::Closed.code();
    /// Закрыта на замок: открыть может только охранник с её ключом.
    #[constant]
    const DOOR_LOCKED: i64 = DoorStatus::Locked.code();
    /// `door_status` двери, которой нет в мире.
    #[constant]
    const DOOR_UNKNOWN: i64 = -1;

    /// Регистрирует дверь уровня: id из данных, ключ (пусто — без замка; с ключом дверь заперта) и
    /// зона двери для удержания: `hinge` — петля у порога (ось X — вдоль проёма, Z — лицевая
    /// сторона), `width` — ширина проёма, `front` и `back` — глубина зоны вперёд и назад от плоскости
    /// двери (ход створки и проём). Это данные правила, не геометрия лучей. `false` — мир отказал
    /// (ошибка в логе).
    #[func]
    fn add_door(
        &mut self,
        content: GString,
        key: GString,
        hinge: Transform3D,
        width: f32,
        front: f32,
        back: f32,
    ) -> bool {
        let key = (!key.is_empty()).then(|| ContentId::new(key.to_string()));
        // Петля может стоять с наклоном: зона лежит на полу, поэтому ось вдоль проёма — горизонтальная.
        let axis = to_vec3(hinge.basis.col_a());
        let along = Vec3::new(axis.x, 0.0, axis.z);
        let zone = DoorZone {
            center: to_vec3(hinge.origin) + along.normalize_or_zero() * (width * 0.5),
            along,
            facing: to_vec3(hinge.basis.col_c()),
            half_width: width * 0.5,
            front,
            back,
        };
        let result = self
            .world
            .as_mut()
            .ok_or_else(Refusal::before_setup)
            .and_then(|world| {
                world
                    .add_door(ContentId::new(content.to_string()), zone, key)
                    .map_err(Refusal::from)
            });
        let added = result.is_ok();
        self.report_refusal("add_door", result);
        added
    }

    /// Ключ на пояс агенту (`Guard.key`). `false` — мир отказал (ошибка в логе).
    #[func]
    fn give_key(&mut self, agent: i64, key: GString) -> bool {
        let result = agent_index(agent).and_then(|agent| {
            let world = self.world.as_mut().ok_or_else(Refusal::before_setup)?;
            world
                .give_key(agent, ContentId::new(key.to_string()))
                .map_err(Refusal::from)
        });
        let given = result.is_ok();
        self.report_refusal("give_key", result);
        given
    }

    /// Время мира, с (с замедлением): тесты ждут правил ядра по нему, а не по реальным часам.
    #[func]
    fn world_time(&self) -> f64 {
        self.world.as_ref().map_or(0.0, |w| w.clock().world_time())
    }

    /// Состояние двери (`DOOR_*`); нет такой двери или мира — `DOOR_UNKNOWN`.
    #[func]
    fn door_status(&self, content: GString) -> i64 {
        self.world
            .as_ref()
            .and_then(|w| w.door(&ContentId::new(content.to_string())))
            .map_or(Self::DOOR_UNKNOWN, |door| door.status().code())
    }
}
