//! Способности игрока: общее для всех — перезарядка.
//!
//! Способность — вариант [`AbilityId`]: поведение пишется кодом (рывок, выбор жертвы — в
//! `world::player`), числа — данными. Можно ли её применить сейчас, отвечает [`can_use`] с
//! причиной отказа [`Refusal`] для подсказки и телеметрии.

use serde::Serialize;

use crate::activity::{Load, PlayerActivity};
use crate::config::AbilityTuning;

/// Способность игрока. Код — `ability_id` узла способности в сцене игрока, порядок
/// стабилен. Устранение — тоже узел способности (кандидат и подсказка); «Чутьё» добавится своим
/// вариантом.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AbilityId {
    Blink,
    Takedown,
}

impl AbilityId {
    pub const fn code(self) -> i64 {
        match self {
            Self::Blink => 0,
            Self::Takedown => 1,
        }
    }
}

/// Почему способность сейчас нельзя применить. Запас сил и бой добавят свои причины
/// вместе с собой.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Идёт перезарядка.
    Cooldown,
    /// Игрок занят: в висе руки заняты (устранение), в пути и без управления — ничего.
    Busy,
    /// Герой несёт тело, а способность с ношей запрещена данными (`allowed_while_carrying`).
    /// Подсказка — «с телом нельзя».
    Carrying,
}

/// Можно ли применить способность `id`, когда игрок занят `activity` с ношей `load`;
/// `slot` — перезарядка этой способности (у устранения её нет). Телепорт — на ходу и в висе,
/// устранение — только на ходу; с телом — по `allowed_while_carrying` способности
/// (`abilities.toml`). Порядок причин: занят, с телом, перезарядка.
pub fn can_use(
    id: AbilityId,
    activity: PlayerActivity,
    load: Load,
    slot: &AbilitySlot,
    abilities: &AbilityTuning,
) -> Result<(), Refusal> {
    let free = match id {
        AbilityId::Blink => matches!(
            activity,
            PlayerActivity::Moving { .. } | PlayerActivity::Hanging
        ),
        AbilityId::Takedown => matches!(activity, PlayerActivity::Moving { .. }),
    };
    if !free {
        Err(Refusal::Busy)
    } else if load == Load::Body && !allowed_while_carrying(id, abilities) {
        Err(Refusal::Carrying)
    } else if !slot.is_ready() {
        Err(Refusal::Cooldown)
    } else {
        Ok(())
    }
}

/// Можно ли способностью пользоваться с телом на плечах (условие — данные способности).
/// Список без `_`: новая способность требует своего поля.
fn allowed_while_carrying(id: AbilityId, abilities: &AbilityTuning) -> bool {
    match id {
        AbilityId::Blink => abilities.blink.allowed_while_carrying,
        // Запрет устранения с ношей (п. 3) — в данных ноши, его вводит перенос.
        AbilityId::Takedown => true,
    }
}

/// Перезарядка одной способности. Длительность перезарядки — данные способности
/// (`abilities.toml`), её передаёт вызывающий: слот хранит только остаток.
///
/// Остаток копится в `f64`, как раньше `float` в GDScript: в `f32` перезарядка 1 с при шаге Godot
/// кончалась бы на кадр позже (риск, «поведение не меняется»).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct AbilitySlot {
    /// Сколько ещё ждать, с; 0 — готова.
    cooldown_left: f64,
}

impl AbilitySlot {
    /// Готовый слот: перезарядки нет.
    pub const fn new() -> Self {
        Self { cooldown_left: 0.0 }
    }

    /// Перезарядка кончилась: способностью можно пользоваться.
    pub fn is_ready(&self) -> bool {
        self.cooldown_left <= 0.0
    }

    /// Способность использована: перезарядка начинается заново.
    pub fn trigger(&mut self, cooldown: f32) {
        self.cooldown_left = f64::from(cooldown);
    }

    /// Кадр перезарядки. Возвращает долю оставшейся перезарядки ([`Self::ratio`]) или `None`,
    /// если слот уже был готов и ничего не менялось.
    pub fn tick(&mut self, dt: f64, cooldown: f32) -> Option<f64> {
        if self.is_ready() {
            return None;
        }
        self.cooldown_left = (self.cooldown_left - dt).max(0.0);
        Some(self.ratio(cooldown))
    }

    /// Доля оставшейся перезарядки: 1 — только что использована, 0 — готова (и при нулевой
    /// перезарядке).
    pub fn ratio(&self, cooldown: f32) -> f64 {
        if cooldown > 0.0 {
            self.cooldown_left / f64::from(cooldown)
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Шаг физики Godot: `1/60` в `f64`.
    const DT: f64 = 1.0 / 60.0;

    #[test]
    fn new_slot_is_ready_and_ticks_nothing() {
        let mut slot = AbilitySlot::new();
        assert!(slot.is_ready());
        assert_eq!(slot.tick(DT, 1.0), None, "готовый слот перезарядку не шлёт");
        assert!(slot.is_ready());
    }

    #[test]
    fn trigger_starts_cooldown_and_tick_counts_it_down_to_zero() {
        let mut slot = AbilitySlot::new();
        slot.trigger(1.0);
        assert!(!slot.is_ready());
        assert_eq!(slot.tick(0.25, 1.0), Some(0.75));
        assert!(!slot.is_ready());
        assert_eq!(slot.tick(0.5, 1.0), Some(0.25));
        assert_eq!(slot.tick(0.5, 1.0), Some(0.0), "не уходит ниже нуля");
        assert!(slot.is_ready());
        assert_eq!(slot.tick(DT, 1.0), None);
    }

    #[test]
    fn ratio_is_share_of_cooldown_and_zero_without_cooldown() {
        let mut slot = AbilitySlot::new();
        slot.trigger(2.0);
        assert_eq!(slot.tick(0.5, 2.0), Some(0.75));
        assert_eq!(slot.ratio(2.0), 0.75);
        assert_eq!(
            slot.ratio(0.0),
            0.0,
            "перезарядка 0 — доля 0, без деления на ноль"
        );
    }

    /// перезарядка 1 с при шаге Godot кончается ровно на 60-м кадре, как в GDScript (`float` —
    /// `f64`). Остаток в `f32` кончился бы на 61-м.
    #[test]
    fn one_second_cooldown_ends_on_sixtieth_godot_frame() {
        let mut slot = AbilitySlot::new();
        slot.trigger(1.0);
        let frames = (1..=120).find(|_| {
            slot.tick(DT, 1.0);
            slot.is_ready()
        });
        assert_eq!(frames, Some(60));
    }
}

#[cfg(test)]
mod can_use_tests {
    use super::*;
    use crate::locomotion::Gait;

    const MOVING: PlayerActivity = PlayerActivity::Moving {
        crouching: false,
        gait: Gait::Walk,
    };
    const FREE: Load = Load::Free;
    const CARRYING: Load = Load::Body;

    fn abilities() -> AbilityTuning {
        crate::test_support::tuning().abilities
    }

    #[test]
    fn blink_is_allowed_moving_and_hanging_but_not_on_cooldown() {
        let ready = AbilitySlot::new();
        assert_eq!(
            can_use(AbilityId::Blink, MOVING, FREE, &ready, &abilities()),
            Ok(())
        );
        assert_eq!(
            can_use(
                AbilityId::Blink,
                PlayerActivity::Hanging,
                FREE,
                &ready,
                &abilities()
            ),
            Ok(()),
            "с уступа можно телепортироваться"
        );
        let mut busy = AbilitySlot::new();
        busy.trigger(1.0);
        assert_eq!(
            can_use(AbilityId::Blink, MOVING, FREE, &busy, &abilities()),
            Err(Refusal::Cooldown)
        );
        for activity in [PlayerActivity::Traversing, PlayerActivity::Locked] {
            assert_eq!(
                can_use(AbilityId::Blink, activity, FREE, &busy, &abilities()),
                Err(Refusal::Busy),
                "занятость важнее перезарядки: {activity:?}"
            );
        }
    }

    #[test]
    fn takedown_only_while_moving() {
        let slot = AbilitySlot::new();
        assert_eq!(
            can_use(AbilityId::Takedown, MOVING, FREE, &slot, &abilities()),
            Ok(())
        );
        for activity in [
            PlayerActivity::Hanging,
            PlayerActivity::Traversing,
            PlayerActivity::Locked,
        ] {
            assert_eq!(
                can_use(AbilityId::Takedown, activity, FREE, &slot, &abilities()),
                Err(Refusal::Busy),
                "{activity:?}: руки заняты"
            );
        }
    }

    /// с телом телепорт запрещён (`blink.allowed_while_carrying = false`) — на ходу и в висе;
    /// причина — «с телом», а не перезарядка.
    #[test]
    fn carry_forbids_blink() {
        let ready = AbilitySlot::new();
        for activity in [MOVING, PlayerActivity::Hanging] {
            assert_eq!(
                can_use(AbilityId::Blink, activity, CARRYING, &ready, &abilities()),
                Err(Refusal::Carrying),
                "{activity:?}"
            );
        }
        let mut cooling = AbilitySlot::new();
        cooling.trigger(1.0);
        assert_eq!(
            can_use(AbilityId::Blink, MOVING, CARRYING, &cooling, &abilities()),
            Err(Refusal::Carrying),
            "ноша важнее перезарядки: подсказка «с телом нельзя»"
        );
        assert_eq!(
            can_use(
                AbilityId::Blink,
                PlayerActivity::Locked,
                CARRYING,
                &ready,
                &abilities()
            ),
            Err(Refusal::Busy),
            "занятость важнее ноши"
        );
    }

    /// Запрет с ношей — данные способности, а не код: разрешённый в данных телепорт с
    /// телом проходит.
    #[test]
    fn carry_rule_comes_from_ability_data() {
        let mut allowed = abilities();
        allowed.blink.allowed_while_carrying = true;
        let ready = AbilitySlot::new();
        assert_eq!(
            can_use(AbilityId::Blink, MOVING, CARRYING, &ready, &allowed),
            Ok(())
        );
    }

    #[test]
    fn ability_codes_are_stable() {
        assert_eq!(
            [AbilityId::Blink.code(), AbilityId::Takedown.code()],
            [0, 1]
        );
    }
}
