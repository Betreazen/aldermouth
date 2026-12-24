//! Знание мозга: что агент знает на этом такте («Знание отдельно от решений»).
//!
//! Насколько агент уверен, что рядом нарушитель, отвечает модель осведомлённости в восприятии.
//! Здесь снимок этой модели превращается во взгляд мозга: что нового с прошлого такта. Решений в
//! этом модуле нет — их принимают правила выбора цели и исполнители.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::awareness::{AwarenessSnapshot, AwarenessState};

/// Что мозг знает на этом такте. Правила выбора цели читают только его.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrainView {
    /// Уровень тревоги из модели осведомлённости.
    pub alert: AwarenessState,
    /// Место звука или последняя известная позиция нарушителя.
    pub focus: Option<Vec3>,
    /// Фокус сменился с прошлого такта (новое место для проверки).
    pub focus_is_new: bool,
    /// Видел ли нарушителя в последнем обновлении восприятия.
    pub sees_intruder: bool,
    /// Случилось событие, о котором надо крикнуть союзникам.
    pub alarm_is_new: bool,
}

/// Память мозга о том, какие ревизии снимка он уже видел. Счётчики ревизий сравниваются, а не
/// ловятся событием, поэтому новость не теряется при любой частоте мозга.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Knowledge {
    seen_focus_revision: u32,
    seen_alarm_revision: u32,
}

impl Knowledge {
    /// Взгляд мозга на этот такт; запоминает увиденные ревизии.
    pub(super) fn observe(&mut self, a: &AwarenessSnapshot) -> BrainView {
        let focus_is_new = a.focus_revision != self.seen_focus_revision;
        let alarm_is_new = a.alarm_revision != self.seen_alarm_revision;
        self.seen_focus_revision = a.focus_revision;
        self.seen_alarm_revision = a.alarm_revision;
        BrainView {
            alert: a.state,
            focus: a.focus,
            focus_is_new,
            sees_intruder: a.sees_intruder,
            alarm_is_new,
        }
    }
}
