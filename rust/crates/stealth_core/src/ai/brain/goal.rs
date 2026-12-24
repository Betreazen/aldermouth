//! Выбор цели: правила проходятся по порядку, первое сработавшее даёт цель.
//!
//! Порядок правил — правило игры, поэтому он в коде и под тестами. Полный порядок:
//!
//! ```text
//! Incapacitated > Flee > Combat > RaiseAlarm > Chase > SquadOrder > Converse(идёт)
//!   > Investigate > Converse(сбор) > Routine
//! ```
//!
//! Сейчас есть погоня, поиск, проверка и распорядок. Поиск пока ставит себе сам агент; он стоит на
//! месте `SquadOrder(search)` и станет приказом отряда вместе с `SquadBoard`. Новая цель — новый
//! исполнитель и строка в [`GOAL_RULES`].

use std::mem::discriminant;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::GuardMode;
use super::knowledge::BrainView;
use crate::awareness::AwarenessState;

/// Что проверять: место и признак «это новое место».
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Clue {
    pub position: Option<Vec3>,
    pub fresh: bool,
}

/// Цель мозга на такт с данными, которые нужны её исполнителю.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Goal {
    /// Бежать к нарушителю; `sees` — видит его сейчас (можно поймать).
    Chase { target: Option<Vec3>, sees: bool },
    /// Обыскать место вокруг `center`; `fresh` — центр новый, план поиска строится заново.
    Search { center: Option<Vec3>, fresh: bool },
    /// Проверить место шума или подозрения.
    Investigate(Clue),
    /// Распорядок: маршрут патруля или пост, с возвратом на маршрут после другой цели.
    Routine,
}

impl Goal {
    /// Та же цель по виду (данные цели могут отличаться): смены цели не было.
    pub fn same_kind(self, other: Self) -> bool {
        discriminant(&self) == discriminant(&other)
    }

    /// Режим для Godot. Распорядок сам знает, патруль это или возврат.
    pub fn mode(self, routine: GuardMode) -> GuardMode {
        match self {
            Self::Chase { .. } => GuardMode::Chase,
            Self::Search { .. } => GuardMode::Search,
            Self::Investigate(_) => GuardMode::Investigate,
            Self::Routine => routine,
        }
    }
}

/// Правило: цель, если правило сработало.
pub(crate) type GoalRule = fn(&BrainView) -> Option<Goal>;

/// Правила по приоритету. Если ни одно не сработало — [`Goal::Routine`].
pub(crate) const GOAL_RULES: [GoalRule; 3] = [chase_rule, search_rule, investigate_rule];

/// Чистая функция выбора цели: первое сработавшее правило по порядку.
pub fn select_goal(view: &BrainView) -> Goal {
    GOAL_RULES
        .iter()
        .find_map(|rule| rule(view))
        .unwrap_or(Goal::Routine)
}

fn chase_rule(v: &BrainView) -> Option<Goal> {
    (v.alert == AwarenessState::Alerted).then_some(Goal::Chase {
        target: v.focus,
        sees: v.sees_intruder,
    })
}

fn search_rule(v: &BrainView) -> Option<Goal> {
    (v.alert == AwarenessState::Searching).then_some(Goal::Search {
        center: v.focus,
        fresh: v.focus_is_new,
    })
}

fn investigate_rule(v: &BrainView) -> Option<Goal> {
    (v.alert == AwarenessState::Suspicious).then_some(Goal::Investigate(Clue {
        position: v.focus,
        fresh: v.focus_is_new,
    }))
}
