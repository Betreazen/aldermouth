//! Заметность игрока по тому, чем он занят: на ходу — по стойке и походке
//! модели передвижения, в висе, в пути и без управления — свои числа `player.toml [exposure]`.
//! Раньше выбор жил в состояниях GDScript (`exposure()` каждого состояния).

use crate::config::PlayerTuning;
use crate::locomotion::{self, Gait};

/// Ноша героя — один признак для передвижения и способностей. Включает перенос
/// до него в мире всегда `Free`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Load {
    /// Руки свободны: обычные скорости, шаги и способности.
    #[default]
    Free,
    /// Тело на плечах: походки медленнее на `carry.speed_factor`, шаг громче, рывка и подката нет,
    /// способности — по `allowed_while_carrying`.
    Body,
}

/// Чем занят игрок на этом кадре.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerActivity {
    /// На земле под моделью передвижения: стойка и походка последнего шага.
    Moving { crouching: bool, gait: Gait },
    /// Висит на уступе.
    Hanging,
    /// Движется по готовому пути: рывок телепорта, подъём на уступ, подход к жертве.
    Traversing,
    /// Управление отключено: тихое убийство, конец миссии.
    Locked,
}

impl PlayerActivity {
    /// Стабильные коды занятия для Godot (`WorldHost.ACTIVITY_*`). Для земли стойку и походку
    /// даёт модель передвижения (`from_code` принимает их готовым занятием).
    pub const GROUND_CODE: i64 = 0;
    pub const HANGING_CODE: i64 = 1;
    pub const TRAVERSING_CODE: i64 = 2;
    pub const LOCKED_CODE: i64 = 3;

    /// Код занятия для Godot (`WorldHost.ACTIVITY_*`): на ходу — `GROUND_CODE` при любой стойке.
    pub const fn code(self) -> i64 {
        match self {
            Self::Moving { .. } => Self::GROUND_CODE,
            Self::Hanging => Self::HANGING_CODE,
            Self::Traversing => Self::TRAVERSING_CODE,
            Self::Locked => Self::LOCKED_CODE,
        }
    }

    /// Занятие по коду; `ground` — занятие «на ходу» (стойку и походку знает модель передвижения).
    /// Неизвестный код — `None`: явный отказ, а не подмена занятием «на ходу».
    pub const fn from_code(code: i64, ground: Self) -> Option<Self> {
        match code {
            Self::GROUND_CODE => Some(ground),
            Self::HANGING_CODE => Some(Self::Hanging),
            Self::TRAVERSING_CODE => Some(Self::Traversing),
            Self::LOCKED_CODE => Some(Self::Locked),
            _ => None,
        }
    }
}

/// Заметность игрока для зрения охраны: множитель скорости, с которой охранник замечает игрока.
pub fn activity_exposure(player: &PlayerTuning, activity: PlayerActivity) -> f32 {
    let e = &player.exposure;
    match activity {
        PlayerActivity::Moving { crouching, gait } => locomotion::exposure(player, crouching, gait),
        PlayerActivity::Hanging => e.hanging,
        PlayerActivity::Traversing => e.traversing,
        PlayerActivity::Locked => e.locked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::tuning;

    #[test]
    fn moving_uses_locomotion_exposure() {
        let t = tuning();
        for (crouching, gait) in [
            (false, Gait::Idle),
            (false, Gait::Run),
            (true, Gait::Sneak),
            (true, Gait::Slide),
        ] {
            assert_eq!(
                activity_exposure(&t.player, PlayerActivity::Moving { crouching, gait }),
                locomotion::exposure(&t.player, crouching, gait),
                "{crouching} {gait:?}"
            );
        }
    }

    #[test]
    fn hanging_traversing_and_locked_use_their_own_numbers() {
        let t = tuning();
        let e = &t.player.exposure;
        assert_eq!(
            activity_exposure(&t.player, PlayerActivity::Hanging),
            e.hanging
        );
        assert_eq!(
            activity_exposure(&t.player, PlayerActivity::Traversing),
            e.traversing
        );
        assert_eq!(
            activity_exposure(&t.player, PlayerActivity::Locked),
            e.locked
        );
    }

    #[test]
    fn activity_codes_are_stable() {
        assert_eq!(
            [
                PlayerActivity::GROUND_CODE,
                PlayerActivity::HANGING_CODE,
                PlayerActivity::TRAVERSING_CODE,
                PlayerActivity::LOCKED_CODE,
            ],
            [0, 1, 2, 3]
        );
    }
}

#[cfg(test)]
mod code_tests {
    use super::*;

    const GROUND: PlayerActivity = PlayerActivity::Moving {
        crouching: true,
        gait: Gait::Sneak,
    };

    #[test]
    fn known_codes_round_trip() {
        for activity in [
            GROUND,
            PlayerActivity::Hanging,
            PlayerActivity::Traversing,
            PlayerActivity::Locked,
        ] {
            assert_eq!(
                PlayerActivity::from_code(activity.code(), GROUND),
                Some(activity)
            );
        }
    }

    /// Неизвестный код — отказ, а не подмена занятием «на ходу».
    #[test]
    fn unknown_code_is_refused() {
        for code in [-1, 4, 99, i64::MAX] {
            assert_eq!(PlayerActivity::from_code(code, GROUND), None, "код {code}");
        }
    }
}
