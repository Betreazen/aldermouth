//! Выбор и ход перемещений игрока вне шага модели передвижения: когда искать уступ и как, с какой
//! скоростью падения ловить край. Раньше эти правила считал GDScript (`ground_state.gd`,
//! `player.gd`); теперь их зовут и игра, и прогон эталонов М2.

/// Что нужно знать на кадре, чтобы решить, искать ли уступ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MantleInput {
    /// Прыжок нажат на этом кадре.
    pub jump_pressed: bool,
    /// Прыжок удерживается.
    pub jump_held: bool,
    pub on_floor: bool,
    pub crouching: bool,
    /// Есть ввод движения.
    pub moving: bool,
}

/// Какой уступ искать на этом кадре.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MantleAttempt {
    /// Нарочное забирание перед взглядом: прыжок у края или удержание прыжка в полёте.
    Deliberate,
    /// Перемахивание на бегу без нажатия: низкий уступ по ходу движения.
    Vault,
}

impl MantleAttempt {
    /// Код «уступ не ищется» для Godot.
    pub const NONE_CODE: i64 = 0;

    /// Стабильный код для Godot (`TraversalSolver.ATTEMPT_*`).
    pub const fn code(self) -> i64 {
        match self {
            Self::Deliberate => 1,
            Self::Vault => 2,
        }
    }
}

/// Выбор «забирание или перемахивание»: нажатие прыжка (или удержание в воздухе) — нарочное
/// забирание; иначе на земле, стоя и с вводом движения — перемахивание; иначе уступ не ищется.
/// Порог скорости перемахивания и сам уступ решает [`crate::traversal::find_mantle`].
pub fn mantle_attempt(input: MantleInput) -> Option<MantleAttempt> {
    if input.jump_pressed || (!input.on_floor && input.jump_held) {
        Some(MantleAttempt::Deliberate)
    } else if input.on_floor && !input.crouching && input.moving {
        Some(MantleAttempt::Vault)
    } else {
        None
    }
}

/// Скорость падения, с которой игрок тянется к уступу (`MantleQuery::fall_speed`), м/с: на земле и
/// в полёте вверх — 0, в падении — модуль вертикальной скорости. Быстро падая, ловятся только
/// высокие края ([`crate::traversal::find_mantle`]).
pub fn catch_fall_speed(on_floor: bool, vertical_velocity: f32) -> f32 {
    if on_floor {
        0.0
    } else {
        (-vertical_velocity).max(0.0)
    }
}

/// Ход перемещения по готовому пути (подъём на уступ, рывок телепорта, подход к жертве): сколько
/// прошло и какая доля пути пройдена.
///
/// Время копится в `f64`, как `float` в GDScript, где это правило жило раньше: при `f32` кадр
/// конца подъёма 0,2 и 0,3 с сдвигается на кадр раньше (риск, «поведение не меняется»).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct TraverseClock {
    /// Длительность пути, с; 0 и меньше — путь кончается в первом же кадре.
    duration: f64,
    elapsed: f64,
}

impl TraverseClock {
    /// Часы без пути: перемещение не идёт, путь считается пройденным ([`Self::finished`] — да,
    /// [`Self::advance`] даёт 1). Это безопасное начальное состояние: «не пройден» без пути значил бы
    /// вечное ожидание конца, и игрок застрял бы в перемещении. Путь задаёт [`Self::new`].
    pub const fn idle() -> Self {
        Self {
            duration: 0.0,
            elapsed: 0.0,
        }
    }

    /// Новый путь длительностью `duration` секунд, отсчёт с нуля.
    pub fn new(duration: f32) -> Self {
        Self {
            duration: f64::from(duration),
            elapsed: 0.0,
        }
    }

    /// Кадр пути. Возвращает пройденную долю 0..=1 (точка пути и кивок камеры при подъёме). Доля в
    /// `f32`: потребители (`mantle_point`, `blink_point`, кивок камеры) и раньше брали её в `f32`;
    /// конец пути решает [`Self::finished`] в `f64`.
    pub fn advance(&mut self, dt: f64) -> f32 {
        self.elapsed += dt;
        self.progress() as f32
    }

    /// Путь пройден: пора завершать перемещение.
    pub fn finished(&self) -> bool {
        self.progress() >= 1.0
    }

    fn progress(&self) -> f64 {
        if self.duration > 0.0 {
            (self.elapsed / self.duration).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> MantleInput {
        MantleInput {
            jump_pressed: false,
            jump_held: false,
            on_floor: true,
            crouching: false,
            moving: false,
        }
    }

    /// Кадров до конца пути длительностью `duration` при шаге `dt`.
    fn frames_to_finish(duration: f32, dt: f64) -> u32 {
        let mut clock = TraverseClock::new(duration);
        (1..=1000)
            .find(|_| {
                clock.advance(dt);
                clock.finished()
            })
            .expect("путь кончается")
    }

    #[test]
    fn traverse_progress_is_elapsed_share_and_stops_at_one() {
        let mut clock = TraverseClock::new(0.5);
        assert!(!clock.finished());
        assert_eq!(clock.advance(0.125), 0.25);
        assert!(!clock.finished());
        assert_eq!(clock.advance(0.25), 0.75);
        assert_eq!(clock.advance(0.25), 1.0, "не больше 1");
        assert!(clock.finished());
    }

    /// Часы без пути — «перемещение не идёт»: путь считается пройденным, ждать конца нечего.
    #[test]
    fn idle_clock_has_no_path_and_is_finished() {
        let mut clock = TraverseClock::idle();
        assert!(clock.finished(), "без пути перемещение не идёт");
        assert_eq!(clock.advance(1.0 / 60.0), 1.0, "доля пути — вся");
        assert!(clock.finished());
        assert_eq!(
            TraverseClock::idle(),
            TraverseClock::new(0.0),
            "те же числа, что у пути нулевой длины: поведение фасада не меняется"
        );
    }

    #[test]
    fn zero_duration_traverse_finishes_on_first_frame() {
        let mut clock = TraverseClock::new(0.0);
        assert_eq!(clock.advance(1.0 / 60.0), 1.0);
        assert!(clock.finished());
    }

    /// Время копится в `f64`, как в GDScript: подъём 0,2 с при шаге Godot (`1/60` в `f64`) кончается
    /// на 13-м кадре. Прогон М2 шагает `f32(1/60)` — там 12 кадров, как в трассах. Накопление в
    /// `f32` дало бы игре 12 кадров: кадр конца подъёма сдвинулся бы.
    #[test]
    fn traverse_clock_accumulates_like_godot_float() {
        assert_eq!(frames_to_finish(0.2, 1.0 / 60.0), 13);
        assert_eq!(frames_to_finish(0.3, 1.0 / 60.0), 19);
        assert_eq!(frames_to_finish(0.2, f64::from(1.0_f32 / 60.0)), 12);
        assert_eq!(frames_to_finish(0.3, f64::from(1.0_f32 / 60.0)), 18);
    }

    #[test]
    fn jump_press_is_deliberate_on_floor_and_in_air() {
        let pressed = MantleInput {
            jump_pressed: true,
            ..input()
        };
        assert_eq!(mantle_attempt(pressed), Some(MantleAttempt::Deliberate));
        let in_air = MantleInput {
            on_floor: false,
            ..pressed
        };
        assert_eq!(mantle_attempt(in_air), Some(MantleAttempt::Deliberate));
    }

    #[test]
    fn held_jump_grabs_only_in_the_air() {
        let held = MantleInput {
            jump_held: true,
            ..input()
        };
        assert_eq!(mantle_attempt(held), None, "на земле удержание не тянется");
        let in_air = MantleInput {
            on_floor: false,
            ..held
        };
        assert_eq!(mantle_attempt(in_air), Some(MantleAttempt::Deliberate));
    }

    #[test]
    fn running_without_press_vaults_only_standing_on_floor() {
        let moving = MantleInput {
            moving: true,
            ..input()
        };
        assert_eq!(mantle_attempt(moving), Some(MantleAttempt::Vault));
        let crouching = MantleInput {
            crouching: true,
            ..moving
        };
        assert_eq!(mantle_attempt(crouching), None, "в приседе не перемахивает");
        let in_air = MantleInput {
            on_floor: false,
            ..moving
        };
        assert_eq!(mantle_attempt(in_air), None, "в воздухе без прыжка — нет");
        assert_eq!(mantle_attempt(input()), None, "без ввода — нет");
    }

    #[test]
    fn catch_fall_speed_counts_only_falling_in_the_air() {
        assert_eq!(catch_fall_speed(true, -5.0), 0.0, "на земле — 0");
        assert_eq!(
            catch_fall_speed(false, -5.0),
            5.0,
            "в падении — модуль вертикали"
        );
        assert_eq!(catch_fall_speed(false, 3.0), 0.0, "летит вверх — 0");
    }

    #[test]
    fn attempt_codes_are_distinct_from_none() {
        let codes = [
            MantleAttempt::NONE_CODE,
            MantleAttempt::Deliberate.code(),
            MantleAttempt::Vault.code(),
        ];
        assert_eq!(codes, [0, 1, 2]);
    }

    #[test]
    fn press_wins_over_vault() {
        let both = MantleInput {
            jump_pressed: true,
            moving: true,
            ..input()
        };
        assert_eq!(mantle_attempt(both), Some(MantleAttempt::Deliberate));
    }
}
