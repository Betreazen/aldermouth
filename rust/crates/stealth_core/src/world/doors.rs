//! Двери мира: «открыта / закрыта / заперта», сторона
//! створки и автозакрытие.
//!
//! Открывает дверь команда охранника (`Command::OpenDoor`), закрывает ядро. Отсчёт
//! `auto_close_after` идёт с конца удержания: пока дверь кто-то держит, таймер стоит. Держат
//! живой агент или герой ближе `hold_radius` на этаже двери (полоса `hold_height`) и тело, лежащее в
//! зоне двери — проёме и ходе створки. Каждая смена — событие `DoorStateChanged`; по нему Godot
//! включает или выключает створку.
//!
//! Зону двери (`DoorZone`) присылает Godot при регистрации: это данные правила удержания, а не
//! геометрия для лучей. Зрение и слух охраны перекрывает только створка в физике Godot — по тому же
//! правилу, что ухо игрока.
//!
//! Двери лежат в `Vec`, упорядоченном по `ContentId`: порядок обхода и событий не зависит от того,
//! в каком порядке Godot их зарегистрировал, `HashMap` в решениях нет.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::error::WorldError;
use super::ids::ContentId;

/// Допуск перпендикулярности осей зоны двери: косинус угла между ними (≈ 0,6°).
const AXES_SKEW: f32 = 0.01;

/// Состояние двери для Godot и отладки.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorStatus {
    Open,
    Closed,
    /// Закрыта на замок: открыть её может только агент с ключом.
    Locked,
}

impl DoorStatus {
    /// Код для Godot (`WorldHost.DOOR_*`). Порядок стабилен: на него опираются скрипты.
    pub const fn code(self) -> i64 {
        match self {
            Self::Open => 0,
            Self::Closed => 1,
            Self::Locked => 2,
        }
    }
}

/// Куда уходит створка открытой двери: вперёд — по лицевой оси зоны (`facing`), назад — против неё.
/// Охрана открывает дверь в сторону, заданную сценой (`DoorZone::authored_swing`), герой — от себя
/// Godot поворачивает створку в эту сторону за `world.toml [doors] open_time`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorSwing {
    Front,
    Back,
}

impl DoorSwing {
    /// Код для Godot (`WorldHost.SWING_*`). Порядок стабилен.
    pub const fn code(self) -> i64 {
        match self {
            Self::Front => 0,
            Self::Back => 1,
        }
    }
}

/// Зона двери на полу: проём и ход створки — ориентированный прямоугольник. Ось `along` — вдоль
/// проёма, `facing` — лицевая сторона; от середины проёма зона идёт на `half_width` в обе стороны
/// вдоль, на `front` вперёд и на `back` назад.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct DoorZone {
    /// Середина проёма на уровне порога: от неё меряется радиус удержания живыми.
    pub center: Vec3,
    pub along: Vec3,
    pub facing: Vec3,
    pub half_width: f32,
    pub front: f32,
    pub back: f32,
}

impl DoorZone {
    /// Зона без хода створки и глубины: точка проёма (тесты, двери без размеров).
    pub fn point(center: Vec3) -> Self {
        Self {
            center,
            along: Vec3::X,
            facing: Vec3::Z,
            half_width: 0.0,
            front: 0.0,
            back: 0.0,
        }
    }

    /// Проверенная зона с единичными горизонтальными осями; ошибка — что именно не так.
    fn checked(self) -> Result<Self, &'static str> {
        let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z).try_normalize();
        if !self.center.is_finite() {
            return Err("середина проёма — не конечное число");
        }
        let sizes = [self.half_width, self.front, self.back];
        if !sizes.iter().all(|s| s.is_finite() && *s >= 0.0) {
            return Err("ширина или глубина отрицательная или не конечная");
        }
        let along = flat(self.along).ok_or("ось вдоль проёма нулевая или вертикальная")?;
        let facing = flat(self.facing).ok_or("лицевая ось нулевая или вертикальная")?;
        if along.dot(facing).abs() > AXES_SKEW {
            return Err("оси вдоль проёма и лицевая не перпендикулярны");
        }
        Ok(Self {
            along,
            facing,
            ..self
        })
    }

    /// Живой рядом: ближе `radius` по 3D и на этаже двери (по высоте не дальше `band`).
    pub fn near(&self, at: Vec3, radius: f32, band: f32) -> bool {
        (at.y - self.center.y).abs() <= band && at.distance_squared(self.center) < radius * radius
    }

    /// Сторона, в которую створку открывает сцена: ход створки — та сторона, где зона глубже.
    /// Зона-точка (без глубины) — вперёд.
    pub fn authored_swing(&self) -> DoorSwing {
        if self.front >= self.back {
            DoorSwing::Front
        } else {
            DoorSwing::Back
        }
    }

    /// Зона при ходе створки в сторону `swing`: при стороне, обратной сцене, глубины вперёд и
    /// назад меняются местами (ход створки переходит на другую сторону проёма).
    pub fn swung(&self, swing: DoorSwing) -> Self {
        if swing == self.authored_swing() {
            *self
        } else {
            Self {
                front: self.back,
                back: self.front,
                ..*self
            }
        }
    }

    /// Сторона хода створки «от» точки `at` (створка открывается от героя). Точка спереди
    /// или в самой плоскости двери — створка уходит назад.
    pub fn away_from(&self, at: Vec3) -> DoorSwing {
        if (at - self.center).dot(self.facing) >= 0.0 {
            DoorSwing::Back
        } else {
            DoorSwing::Front
        }
    }

    /// Тело лежит в проёме или в ходе створки (и на этаже двери).
    pub fn covers(&self, at: Vec3, band: f32) -> bool {
        let d = at - self.center;
        let side = d.dot(self.along);
        let depth = d.dot(self.facing);
        d.y.abs() <= band
            && side.abs() <= self.half_width
            && (-self.back..=self.front).contains(&depth)
    }
}

/// Открытая дверь: с какого времени мира её никто не держит (`None` — держат сейчас).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct Opened {
    idle_since: Option<f64>,
}

/// Дверь мира.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DoorState {
    content: ContentId,
    zone: DoorZone,
    /// Ключ замка (`placement.toml [[keys]]`); `None` — замка нет.
    key: Option<ContentId>,
    /// Замок закрыт. Охранник с ключом проходит, не отпирая: закрывшись, дверь снова заперта.
    locked: bool,
    /// `None` — закрыта.
    opened: Option<Opened>,
    /// Створка уходит в сторону, обратную сцене (герой открыл от себя); у закрытой — как
    /// уходила в последний раз. В снимке мира — только обратная: снимок без двери героя не меняется.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    reversed: bool,
}

impl DoorState {
    pub fn content(&self) -> &ContentId {
        &self.content
    }

    pub fn zone(&self) -> &DoorZone {
        &self.zone
    }

    pub fn locked(&self) -> bool {
        self.locked
    }

    pub fn is_open(&self) -> bool {
        self.opened.is_some()
    }

    /// Куда уходит створка, пока дверь открыта; у закрытой — куда уходила в последний раз.
    pub fn swing(&self) -> DoorSwing {
        match (self.zone.authored_swing(), self.reversed) {
            (side, false) => side,
            (DoorSwing::Front, true) => DoorSwing::Back,
            (DoorSwing::Back, true) => DoorSwing::Front,
        }
    }

    /// Зона двери с ходом створки в её нынешнюю сторону: её держит тело или агент.
    pub fn swept_zone(&self) -> DoorZone {
        self.zone.swung(self.swing())
    }

    pub fn status(&self) -> DoorStatus {
        match (self.is_open(), self.locked) {
            (true, _) => DoorStatus::Open,
            (false, true) => DoorStatus::Locked,
            (false, false) => DoorStatus::Closed,
        }
    }

    /// Можно ли открыть дверь с ключом `key` (у агента без ключа — `None`).
    pub fn opens_with(&self, key: Option<&ContentId>) -> bool {
        !self.locked || (self.key.is_some() && self.key.as_ref() == key)
    }
}

/// Двери, упорядоченные по `ContentId`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub struct DoorStore {
    doors: Vec<DoorState>,
}

/// Смена состояния двери: id, открыта, заперта, сторона створки.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DoorChange {
    pub door: ContentId,
    pub open: bool,
    pub locked: bool,
    pub swing: DoorSwing,
}

impl DoorChange {
    fn of(door: &DoorState) -> Self {
        Self {
            door: door.content.clone(),
            open: door.is_open(),
            locked: door.locked,
            swing: door.swing(),
        }
    }
}

/// Id без пробелов по краям не пустой.
pub(crate) fn require_id(id: &ContentId, what: &'static str) -> Result<(), WorldError> {
    if id.as_str().trim().is_empty() {
        Err(WorldError::BlankId { what })
    } else {
        Ok(())
    }
}

impl DoorStore {
    /// Регистрирует закрытую дверь (с ключом — запертую).
    pub(crate) fn add(
        &mut self,
        content: ContentId,
        zone: DoorZone,
        key: Option<ContentId>,
    ) -> Result<(), WorldError> {
        require_id(&content, "дверь")?;
        if let Some(key) = &key {
            require_id(key, "ключ двери")?;
        }
        let zone = zone.checked().map_err(|reason| WorldError::BadDoorZone {
            door: content.clone(),
            reason,
        })?;
        let slot = match self.slot(&content) {
            Ok(_) => return Err(WorldError::DuplicateDoor(content)),
            Err(slot) => slot,
        };
        let door = DoorState {
            content,
            reversed: false,
            zone,
            locked: key.is_some(),
            key,
            opened: None,
        };
        self.doors.insert(slot, door);
        Ok(())
    }

    pub fn get(&self, content: &ContentId) -> Option<&DoorState> {
        self.slot(content).ok().map(|i| &self.doors[i])
    }

    pub fn iter(&self) -> impl Iterator<Item = &DoorState> {
        self.doors.iter()
    }

    /// Открывает дверь створкой в сторону `swing` или перезапускает отсчёт уже открытой с `now`
    /// (сторона открытой не меняется). Возвращает смену, если дверь была закрыта; `None` — уже
    /// открыта или такой двери нет.
    pub(crate) fn open(
        &mut self,
        content: &ContentId,
        now: f64,
        swing: DoorSwing,
    ) -> Option<DoorChange> {
        let slot = self.slot(content).ok()?;
        let door = &mut self.doors[slot];
        let was_open = door.is_open();
        if !was_open {
            door.reversed = swing != door.zone.authored_swing();
        }
        door.opened = Some(Opened {
            idle_since: Some(now),
        });
        (!was_open).then(|| DoorChange::of(door))
    }

    /// Закрывает открытую дверь (герой). `None` — уже закрыта или такой двери нет.
    pub(crate) fn close(&mut self, content: &ContentId) -> Option<DoorChange> {
        let slot = self.slot(content).ok()?;
        let door = &mut self.doors[slot];
        door.opened.take()?;
        Some(DoorChange::of(door))
    }

    /// Шаг открытых дверей: удержанная (`held`) — отсчёт стоит; свободная — отсчёт идёт с первого
    /// такта без удержания, и дверь закрывается, когда прошло `after`. Смены — по порядку дверей.
    pub(crate) fn step(
        &mut self,
        now: f64,
        after: f64,
        held: impl Fn(&DoorZone) -> bool,
    ) -> Vec<DoorChange> {
        let mut changes = Vec::new();
        for door in &mut self.doors {
            let zone = door.swept_zone();
            let Some(opened) = door.opened.as_mut() else {
                continue;
            };
            if held(&zone) {
                opened.idle_since = None;
                continue;
            }
            let since = *opened.idle_since.get_or_insert(now);
            if now - since >= after {
                door.opened = None;
                changes.push(DoorChange::of(door));
            }
        }
        changes
    }

    fn slot(&self, content: &ContentId) -> Result<usize, usize> {
        self.doors.binary_search_by(|d| d.content.cmp(content))
    }
}
