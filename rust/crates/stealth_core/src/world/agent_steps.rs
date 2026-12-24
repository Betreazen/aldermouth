//! Ступени тела охранника: на какой перепад агент шагает сам.
//!
//! Путь агента идёт по навмешу охраны, а навмеш связывает перепады почти до
//! `NavigationTuning::max_linked_rise` (ступени, бордюры, низ боковой грани пандуса). Тело
//! охранника в Godot движется `move_and_slide()`, которое на подступёнок само не шагает: без
//! автоподъёма такой путь упирается в ступень и охранник стоит.
//!
//! Подъём срабатывает на любой подступёнок с площадкой до этой высоты, не только на ступени
//! навмеша: ящик или лавку до 0,5 м охранник, оттеснённый с пути, тоже «взойдёт». Путь навмеша
//! такие препятствия обходит с отступом `agent_radius`, поэтому на ходу по пути это не случается.
//! Вниз тело сходит падением под гравитацией (спуска со ступени, как у игрока, нет): по замерам на
//! лестницах полигона это не задерживает охрану.

use glam::Vec3;

use crate::GameTuning;
use crate::config::StepTuning;
use crate::traversal::{self, BodyShape, SpatialQuery, StepUp, TraversalRules};

/// Автоподъём тела агента `body` при движении `horizontal_motion` (смещение за кадр): те же
/// правила ступени, что у игрока (`traversal::plan_step_up`: подступёнок, площадка, место для
/// тела), но высота — любой перепад, который связывает навмеш охраны. `None` — ступени нет.
///
/// От игрока намеренно общие: пробы ступени (`probe_ahead`, `side_probe`, `min_depth` из
/// `player.toml [steps]`) и пороги поверхности (`surface_skin`, `floor_min_normal_y`) — это
/// геометрия шага человека, а не свойство игрока. Стойка `crouching = false` влияет только на тело,
/// а его заменяет `body`; `snap_down` в подъёме не участвует.
pub fn plan_agent_step_up(
    world: &impl SpatialQuery,
    tuning: &GameTuning,
    body: BodyShape,
    feet: Vec3,
    horizontal_motion: Vec3,
) -> Option<StepUp> {
    let rules = TraversalRules {
        body,
        ..traversal::player_rules(tuning, false)
    };
    let steps = StepTuning {
        max_height: tuning.guards.navigation.max_linked_rise(),
        ..tuning.player.steps
    };
    traversal::plan_step_up(world, &rules, &steps, feet, horizontal_motion)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{BoxWorld, tuning};

    /// Тело охранника: капсула `guard.tscn`.
    const GUARD: BodyShape = BodyShape {
        radius: 0.35,
        height: 1.8,
    };
    /// Смещение за кадр на шаге патруля (1,5 м/с при 60 Гц) по −Z.
    const MOTION: Vec3 = Vec3::new(0.0, 0.0, -1.5 / 60.0);

    /// Пол и ступень высотой `height` по X от `from_x` до 5, передняя грань на 0,4 м впереди
    /// (по −Z), глубина 0,3.
    fn step_world(height: f32, from_x: f32) -> BoxWorld {
        BoxWorld::default()
            .with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
            .with_box(Vec3::new(from_x, 0.0, -0.7), Vec3::new(5.0, height, -0.4))
    }

    /// Настройки, в которых предел охранника не совпадает со ступенью игрока (`player.toml
    /// [steps] max_height`): тесты отличают его высоту от игроковой.
    fn guard_tuning() -> GameTuning {
        let mut t = tuning();
        t.guards.navigation.agent_max_climb = 0.5;
        t.guards.navigation.cell_height = 0.25;
        assert!((t.guards.navigation.max_linked_rise() - t.player.steps.max_height).abs() > 0.1);
        t
    }

    fn up(t: &GameTuning, height: f32) -> Option<StepUp> {
        plan_agent_step_up(&step_world(height, -5.0), t, GUARD, Vec3::ZERO, MOTION)
    }

    #[test]
    fn linked_rise_is_climb_plus_one_height_cell() {
        // (agent_max_climb, cell_height, граница, что проверяет)
        let cases = [
            (0.25, 0.25, 0.5, "ступень в одну ячейку (настройки охраны)"),
            (
                0.5,
                0.25,
                0.75,
                "ступень кратна ячейке: две ячейки и ещё одна",
            ),
            (0.3, 0.25, 0.5, "ступень округляется вниз до ячейки"),
            (0.1, 0.25, 0.25, "ступень меньше ячейки: только одна ячейка"),
            (
                0.3,
                0.1,
                0.4,
                "три ячейки по 0,1 и ещё одна (0,3 / 0,1 в f32 чуть меньше 3)",
            ),
        ];
        let mut n = tuning().guards.navigation;
        for (climb, cell, expected, what) in cases {
            n.agent_max_climb = climb;
            n.cell_height = cell;
            let got = n.max_linked_rise();
            assert!(
                (got - expected).abs() < 1e-6,
                "{what}: {got} вместо {expected}"
            );
        }
    }

    /// Охранник шагает на всё, что связывает навмеш: и на ступень в `agent_max_climb`, и на перепад
    /// почти в ячейку выше (боковая грань пандуса у его низа).
    #[test]
    fn guard_steps_onto_every_rise_the_navmesh_links() {
        let t = guard_tuning();
        let linked = t.guards.navigation.max_linked_rise();
        for height in [t.guards.navigation.agent_max_climb, linked - 0.05] {
            let step = up(&t, height).unwrap_or_else(|| panic!("ступень {height} м"));
            assert!((step.rise - height).abs() < 1e-3, "высота ступени {height}");
        }
    }

    /// Выше связанного перепада — не ступень. Верх ступени — в окне между пределом и началом луча
    /// пробы (`предел + surface_skin`): отказ даёт сравнение высоты, а не промах луча.
    #[test]
    fn guard_does_not_step_above_what_the_navmesh_links() {
        let t = guard_tuning();
        let skin = t.abilities.ledge.surface_skin;
        let too_tall = t.guards.navigation.max_linked_rise() + skin * 0.5;
        assert_eq!(up(&t, too_tall), None);
    }

    /// Ступень только сбоку от оси движения (как низ боковой грани пандуса, на который путь заходит
    /// наискось): её находит боковая проба.
    #[test]
    fn guard_steps_onto_a_rise_only_beside_its_path() {
        let t = tuning();
        let world = step_world(0.3, 0.1);
        let step = plan_agent_step_up(&world, &t, GUARD, Vec3::ZERO, MOTION)
            .expect("боковая проба находит ступень");
        assert!((step.rise - 0.3).abs() < 1e-3);
    }
}
