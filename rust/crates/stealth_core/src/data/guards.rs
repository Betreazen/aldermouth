//! Охрана (`guards.toml`): архетипы и профили поведения.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::validate::{Scope, Validate};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuardTuning {
    /// Архетип связывает профиль восприятия и профиль поведения. Сцена охранника ссылается на архетип.
    pub archetypes: BTreeMap<String, GuardArchetype>,
    pub behaviours: BTreeMap<String, BehaviourProfile>,
    /// Навигация охраны: параметры агента и ячейки навмеша. С ними сборщик уровня запекает навмеш
    /// а `NavigationAgent3D` охранника берёт те же радиус и рост.
    pub navigation: NavigationTuning,
}

/// `guards.toml [navigation]` — агент охраны для навмеша.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NavigationTuning {
    /// Размер ячейки навмеша по горизонтали, м. Совпадает с размером ячейки карты навигации.
    pub cell_size: f32,
    /// Размер ячейки по высоте, м. Совпадает с картой навигации.
    pub cell_height: f32,
    /// Радиус агента, м: на столько навмеш отступает от стен.
    pub agent_radius: f32,
    /// Рост агента, м: ниже такого потолка охрана не проходит.
    pub agent_height: f32,
    /// Наибольшая ступень, на которую агент шагает, м.
    pub agent_max_climb: f32,
    /// Наибольший уклон пола, по которому ходит агент, градусы.
    pub agent_max_slope_deg: f32,
}

impl NavigationTuning {
    /// Верхняя оценка перепада высоты, который навмеш может связать, м: связанный перепад строго
    /// меньше её. Подъём тела (`plan_step_up`) принимает перепад до неё включительно — равенство
    /// на практике в f32 недостижимо и ничего не меняет. Запекание (Recast в Godot 4.7) считает ступень в целых ячейках по высоте
    /// (`floor(agent_max_climb / cell_height)`), а верх поверхности при вокселизации округляет
    /// вверх до ячейки. Поэтому поверхности с перепадом чуть меньше ещё одной ячейки попадают в
    /// соседние ячейки и связываются: при 0,25 и 0,25 — почти до 0,5 м (замер у лестницы
    /// test_house.s1: 0,48). На такой перепад тело охранника шагает само (`world::agent_steps`),
    /// иначе путь упрётся в него.
    pub fn max_linked_rise(&self) -> f32 {
        let climb_cells =
            (self.agent_max_climb / self.cell_height + CELL_MULTIPLE_TOLERANCE).floor();
        (climb_cells + 1.0) * self.cell_height
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuardArchetype {
    pub perception: String,
    pub behaviour: String,
    /// Капюшон на голове: признак силуэта, по которому цель отличают от охраны. Ядро его не
    /// читает — его берёт визуал охранника (`GuardVisual.set_hood`); обязателен у каждого архетипа,
    /// чтобы вид архетипа задавали данные, а не умолчание кода.
    pub hood: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BehaviourProfile {
    pub patrol_speed: f32,
    pub investigate_speed: f32,
    pub search_speed: f32,
    pub chase_speed: f32,
    pub turn_speed_deg: f32,
    /// Услышав звук, охранник столько секунд стоит, не поворачиваясь (часть `reaction_delay`).
    pub hear_turn_delay: f32,
    /// Скорость поворота на звук и при проверке, °/с; `turn_speed_deg` — для патруля и погони.
    pub alert_turn_speed_deg: f32,
    /// Пауза «замер и смотрит» перед тем, как пойти проверять, с.
    pub reaction_delay: f32,
    /// Сколько осматривается на месте шума, с.
    pub investigate_look_time: f32,
    pub search_point_count: u32,
    pub search_radius: f32,
    pub search_point_wait: f32,
    /// Дистанция, на которой охранник хватает игрока, м.
    pub catch_distance: f32,
    /// Минимальный интервал между криками тревоги, с.
    pub shout_cooldown: f32,
    /// Дистанция, на которой точка маршрута считается достигнутой, м.
    pub arrive_distance: f32,
}

impl Validate for GuardTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        if self.archetypes.is_empty() {
            s.fail("archetypes", "нужен хотя бы один архетип");
        }
        for (id, b) in &self.behaviours {
            let mut sb = s.scope(&format!("behaviours.{id}"));
            sb.positive("patrol_speed", b.patrol_speed);
            sb.positive("investigate_speed", b.investigate_speed);
            sb.positive("search_speed", b.search_speed);
            sb.positive("chase_speed", b.chase_speed);
            sb.positive("turn_speed_deg", b.turn_speed_deg);
            sb.non_negative("hear_turn_delay", b.hear_turn_delay);
            sb.positive("alert_turn_speed_deg", b.alert_turn_speed_deg);
            sb.non_negative("reaction_delay", b.reaction_delay);
            sb.ordered(
                ("hear_turn_delay", b.hear_turn_delay),
                ("reaction_delay", b.reaction_delay),
            );
            sb.non_negative("investigate_look_time", b.investigate_look_time);
            sb.non_negative("search_radius", b.search_radius);
            sb.non_negative("search_point_wait", b.search_point_wait);
            sb.positive("catch_distance", b.catch_distance);
            sb.non_negative("shout_cooldown", b.shout_cooldown);
            sb.positive("arrive_distance", b.arrive_distance);
        }
        let n = &self.navigation;
        let mut sn = s.scope("navigation");
        sn.positive("cell_size", n.cell_size);
        sn.positive("cell_height", n.cell_height);
        sn.positive("agent_radius", n.agent_radius);
        sn.positive("agent_height", n.agent_height);
        sn.positive("agent_max_climb", n.agent_max_climb);
        sn.angle("agent_max_slope_deg", n.agent_max_slope_deg, 90.0);
        cell_multiple(
            &mut sn,
            ("agent_radius", n.agent_radius),
            ("cell_size", n.cell_size),
        );
        cell_multiple(
            &mut sn,
            ("agent_height", n.agent_height),
            ("cell_height", n.cell_height),
        );
    }
}

/// Доля ячейки, на которую число может отличаться от кратного (ошибки округления в TOML).
const CELL_MULTIPLE_TOLERANCE: f32 = 1e-3;

/// Радиус и рост агента кратны ячейке навмеша: иначе запекание округлит их вверх, и навмеш
/// разойдётся с настройками.
fn cell_multiple(s: &mut Scope<'_>, value: (&str, f32), cell: (&str, f32)) {
    if !(value.1.is_finite() && cell.1.is_finite() && cell.1 > 0.0) {
        return; // о самих числах сообщает positive
    }
    let cells = value.1 / cell.1;
    if (cells - cells.round()).abs() > CELL_MULTIPLE_TOLERANCE {
        s.fail(
            value.0,
            format!(
                "{} не кратно {} ({}): запекание навмеша округлит его вверх",
                value.1, cell.0, cell.1
            ),
        );
    }
}
