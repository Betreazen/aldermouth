//! Способности (`abilities.toml`): телепорт, уступы, забирание, тихое убийство.

use serde::{Deserialize, Serialize};

use super::validate::{Scope, Validate};

/// Предел проверки `ledge.lower_max_edge_distance`, м: дальше — это уже край, до которого надо
/// шагать, а не край за спиной.
const LOWER_EDGE_DISTANCE_MAX: f32 = 1.0;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityTuning {
    pub blink: BlinkTuning,
    pub ledge: LedgeTuning,
    pub mantle: MantleTuning,
    pub takedown: TakedownTuning,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BlinkTuning {
    pub max_range: f32,
    pub min_range: f32,
    pub cooldown: f32,
    pub travel_time: f32,
    pub fov_kick_deg: f32,
    /// Если прицел заканчивается в воздухе, а пол ниже не дальше этого, игрок встаёт на пол.
    pub ground_snap_distance: f32,
    /// На сколько метров выше точки попадания в стену телепорт «дотягивает» игрока на верх уступа.
    pub climb_allowance: f32,
    pub backoff_step: f32,
    pub max_backoff_steps: u32,
    /// Ease-out рывка: `1 − (1 − t)^p`.
    pub travel_ease_power: f32,
    /// Ступни после рывка (встать, повиснуть) не выше старта на столько, м.
    pub max_rise: f32,
    /// Прибытие в воздух поднимает ступни не выше этого над стартом, м.
    pub max_air_rise: f32,
    /// Из точки прибытия в воздухе пол ищется вниз на это расстояние, м.
    pub air_ground_probe: f32,
    /// Как далеко вниз искать точку падения для метки, м.
    pub fall_preview_distance: f32,
    /// Если прицел промахнулся мимо края, дополнительные лучи ниже прицела на эти углы ловят уступ.
    pub ledge_magnet_angles_deg: Vec<f32>,
    /// Скорость по направлению рывка после прибытия, м/с.
    pub exit_speed: f32,
    /// Можно ли телепортироваться с телом на плечах (нельзя).
    pub allowed_while_carrying: bool,
}

/// Общие правила уступов: и для телепорта, и для обычного забирания.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LedgeTuning {
    /// Поверхность считается полом, если нормаль смотрит вверх хотя бы настолько (y нормали).
    pub floor_min_normal_y: f32,
    /// Насколько вглубь уступа встаёт игрок после подъёма, м.
    pub inset: f32,
    /// Как высоко над точкой касания стены искать верх уступа, м.
    pub search_height: f32,
    /// Максимальная высота края над ступнями, за которую можно зацепиться руками, м.
    pub hang_reach: f32,
    /// На сколько ниже края оказываются ступни в висе, м.
    pub hang_drop: f32,
    /// Зазор между телом и поверхностью при проверках размещения, м. Защищает от ложных пересечений
    /// с полом, на котором тело стоит.
    pub surface_skin: f32,
    /// Насколько грань стены под краем может отступать от точки касания, чтобы верх считался
    /// продолжением этой же стены (а не полом за тонким забором), м.
    pub face_tolerance: f32,
    /// Спуск с края в вис: за сколько секунд герой опускается от края в вис.
    pub lower_to_hang_time: f32,
    /// Спуск с края в вис: наибольшее расстояние по горизонтали от ступней до края за спиной, м.
    pub lower_max_edge_distance: f32,
    /// Спуск с края в вис: ввод считается «назад», если его доля против взгляда не меньше этого
    /// (`wish_dir · facing ≤ −порог`): дрейф стика и шаг вбок у края не спускают. В (0, 1].
    pub lower_back_threshold: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MantleTuning {
    pub forward_reach: f32,
    pub min_height: f32,
    /// Верхняя граница подъёма включительная: край ровно на этой высоте берётся.
    pub max_height: f32,
    /// Допуск округления на верхней границе, м: край выше `max_height` не больше чем на столько ещё
    /// берётся. Меньше `ledge.surface_skin`, чтобы край заметно выше предела не брался.
    pub height_tolerance: f32,
    /// Край не выше этого над ступнями — низкий подъём («шаг вверх», перемахивание).
    pub low_max_height: f32,
    /// Край не выше этого — средний подъём; выше (до `max_height`) — высокий.
    pub mid_max_height: f32,
    pub low_duration: f32,
    pub mid_duration: f32,
    pub high_duration: f32,
    pub from_hang_duration: f32,
    /// В проём, где место только для приседа, забирание медленнее во столько раз.
    pub low_opening_duration_scale: f32,
    /// Проём для приседа шире диаметра тела хотя бы на столько, м.
    pub opening_width_margin: f32,
    /// Перемахивание само, без нажатия, — только не медленнее этого, м/с.
    pub vault_min_speed: f32,
    /// Доля скорости, остающаяся после низкого подъёма и перемахивания.
    pub low_carry_momentum: f32,
    /// Быстрее этого падения (м/с) зацеп только за края не ниже `grab_min_height_fast`.
    pub grab_fall_speed_high: f32,
    pub grab_min_height_fast: f32,
    /// Быстрее этого падения (м/с) зацепа нет.
    pub grab_fall_speed_max: f32,
    /// Доля времени подъёма на уступ, отведённая на движение вверх; остальное — шаг вперёд.
    pub rise_fraction: f32,
    /// Ease-out подъёма: `1 − (1 − s)^p`.
    pub rise_ease_power: f32,
    /// Запас над кромкой при подъёме, м.
    pub clearance: f32,
    /// Кивок камеры вниз на вершине подъёма, градусы.
    pub pitch_nod_deg: f32,
    /// Доля скорости, с которой игрок шёл к уступу, остающаяся после подъёма.
    pub carry_momentum: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TakedownTuning {
    /// Горизонтальная дальность выбора жертвы и подсказки, м.
    pub engage_distance: f32,
    /// Та же дальность, пока игрок в подкате: подкат в спину охраннику открывает убийство раньше.
    pub slide_engage_distance: f32,
    /// Допустимая разница высот ступней игрока и жертвы, м.
    pub max_height_delta: f32,
    /// Полуугол сектора за спиной жертвы, из которого возможно тихое убийство.
    pub behind_half_angle_deg: f32,
    /// Жертва должна быть в этом конусе от горизонтального взгляда игрока. Он же — конус намеченной
    /// жертвы для отказа нажатия.
    pub aim_half_angle_deg: f32,
    /// Намеченная жертва: ближе стольких дальностей выбора (`engage_distance`, в подкате —
    /// `slide_engage_distance`). Нажатие без намеченной жертвы — не попытка устранения.
    pub attempt_reach_factor: f32,
    /// Намеченная жертва — на том же этаже: разница высот ступней не больше, м.
    pub attempt_height_delta: f32,
    pub aim_score_weight: f32,
    pub distance_score_weight: f32,
    /// Другой кандидат выбирается, только если его оценка лучше на столько.
    pub switch_margin: f32,
    /// Сколько секунд помнится нажатие до появления кандидата.
    pub input_buffer_time: f32,
    /// Сколько секунд кандидат остаётся допустимым после потери геометрических условий.
    pub grace_time: f32,
    /// Расстояние от центра жертвы до ступней игрока в позе убийства, м.
    pub pose_distance: f32,
    /// За сколько секунд игрок подтягивается в позу.
    pub snap_time: f32,
    /// Ease-out подтягивания в позу: `1 − (1 − t)^p`.
    pub snap_ease_power: f32,
    pub duration: f32,
    /// Состояния тревоги жертвы, в которых тихое убийство возможно.
    pub allowed_states: Vec<crate::awareness::AwarenessState>,
}

impl Validate for AbilityTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        let b = &self.blink;
        let mut sb = s.scope("blink");
        sb.positive("max_range", b.max_range);
        sb.non_negative("min_range", b.min_range);
        sb.ordered(("min_range", b.min_range), ("max_range", b.max_range));
        sb.non_negative("cooldown", b.cooldown);
        sb.positive("travel_time", b.travel_time);
        sb.non_negative("fov_kick_deg", b.fov_kick_deg);
        sb.non_negative("ground_snap_distance", b.ground_snap_distance);
        sb.non_negative("climb_allowance", b.climb_allowance);
        sb.positive("backoff_step", b.backoff_step);
        sb.at_least("travel_ease_power", b.travel_ease_power, 1.0);
        sb.positive("max_rise", b.max_rise);
        sb.non_negative("max_air_rise", b.max_air_rise);
        sb.ordered(("max_air_rise", b.max_air_rise), ("max_rise", b.max_rise));
        sb.ordered(
            ("ground_snap_distance", b.ground_snap_distance),
            ("air_ground_probe", b.air_ground_probe),
        );
        sb.positive("fall_preview_distance", b.fall_preview_distance);
        for (i, angle) in b.ledge_magnet_angles_deg.iter().enumerate() {
            sb.angle(&format!("ledge_magnet_angles_deg[{i}]"), *angle, 90.0);
        }
        sb.non_negative("exit_speed", b.exit_speed);

        let l = &self.ledge;
        let mut sl = s.scope("ledge");
        sl.unit("floor_min_normal_y", l.floor_min_normal_y);
        sl.positive("floor_min_normal_y", l.floor_min_normal_y);
        sl.positive("inset", l.inset);
        sl.positive("search_height", l.search_height);
        sl.positive("hang_reach", l.hang_reach);
        sl.positive("hang_drop", l.hang_drop);
        sl.ordered(("hang_drop", l.hang_drop), ("hang_reach", l.hang_reach));
        sl.positive("surface_skin", l.surface_skin);
        sl.positive("face_tolerance", l.face_tolerance);
        sl.positive("lower_to_hang_time", l.lower_to_hang_time);
        sl.up_to(
            "lower_max_edge_distance",
            l.lower_max_edge_distance,
            LOWER_EDGE_DISTANCE_MAX,
        );
        // Порог — доля скалярного произведения единичных векторов «ввод» и «взгляд».
        sl.up_to("lower_back_threshold", l.lower_back_threshold, 1.0);

        let m = &self.mantle;
        let mut sm = s.scope("mantle");
        sm.positive("forward_reach", m.forward_reach);
        // Вис дальше от стены ищется в пределах `forward_reach − surface_skin`: иначе пробы
        // отступа ушли бы в стену.
        if m.forward_reach <= l.surface_skin {
            sm.fail(
                "forward_reach",
                format!(
                    "должно быть > ledge.surface_skin: дальше от стены вис не найти ({} ≤ {})",
                    m.forward_reach, l.surface_skin
                ),
            );
        }
        sm.non_negative("min_height", m.min_height);
        sm.ordered(("min_height", m.min_height), ("max_height", m.max_height));
        sm.non_negative("height_tolerance", m.height_tolerance);
        if m.height_tolerance >= l.surface_skin {
            sm.fail(
                "height_tolerance",
                format!(
                    "должно быть < ledge.surface_skin ({} ≥ {})",
                    m.height_tolerance, l.surface_skin
                ),
            );
        }
        // Типы подъёма идут по высоте: низкий ⊂ средний ⊂ высокий.
        sm.ordered(
            ("min_height", m.min_height),
            ("low_max_height", m.low_max_height),
        );
        sm.ordered(
            ("low_max_height", m.low_max_height),
            ("mid_max_height", m.mid_max_height),
        );
        sm.ordered(
            ("mid_max_height", m.mid_max_height),
            ("max_height", m.max_height),
        );
        sm.positive("low_duration", m.low_duration);
        sm.positive("mid_duration", m.mid_duration);
        sm.positive("high_duration", m.high_duration);
        sm.positive("from_hang_duration", m.from_hang_duration);
        sm.at_least(
            "low_opening_duration_scale",
            m.low_opening_duration_scale,
            1.0,
        );
        sm.non_negative("opening_width_margin", m.opening_width_margin);
        sm.positive("vault_min_speed", m.vault_min_speed);
        sm.unit("low_carry_momentum", m.low_carry_momentum);
        sm.positive("grab_fall_speed_high", m.grab_fall_speed_high);
        sm.less(
            ("grab_fall_speed_high", m.grab_fall_speed_high),
            ("grab_fall_speed_max", m.grab_fall_speed_max),
        );
        sm.ordered(
            ("min_height", m.min_height),
            ("grab_min_height_fast", m.grab_min_height_fast),
        );
        sm.ordered(
            ("grab_min_height_fast", m.grab_min_height_fast),
            ("max_height", m.max_height),
        );
        sm.open_unit("rise_fraction", m.rise_fraction);
        sm.at_least("rise_ease_power", m.rise_ease_power, 1.0);
        sm.non_negative("clearance", m.clearance);
        sm.non_negative("pitch_nod_deg", m.pitch_nod_deg);
        sm.unit("carry_momentum", m.carry_momentum);

        let t = &self.takedown;
        let mut st = s.scope("takedown");
        st.positive("engage_distance", t.engage_distance);
        st.ordered(
            ("engage_distance", t.engage_distance),
            ("slide_engage_distance", t.slide_engage_distance),
        );
        st.non_negative("max_height_delta", t.max_height_delta);
        st.angle("behind_half_angle_deg", t.behind_half_angle_deg, 180.0);
        st.angle("aim_half_angle_deg", t.aim_half_angle_deg, 90.0);
        st.at_least("attempt_reach_factor", t.attempt_reach_factor, 1.0);
        st.ordered(
            ("max_height_delta", t.max_height_delta),
            ("attempt_height_delta", t.attempt_height_delta),
        );
        st.non_negative("aim_score_weight", t.aim_score_weight);
        st.non_negative("distance_score_weight", t.distance_score_weight);
        st.non_negative("switch_margin", t.switch_margin);
        st.non_negative("input_buffer_time", t.input_buffer_time);
        st.non_negative("grace_time", t.grace_time);
        st.positive("pose_distance", t.pose_distance);
        st.less(
            ("pose_distance", t.pose_distance),
            ("engage_distance", t.engage_distance),
        );
        st.positive("snap_time", t.snap_time);
        st.at_least("snap_ease_power", t.snap_ease_power, 1.0);
        st.positive("duration", t.duration);
        if t.allowed_states.is_empty() {
            st.fail(
                "allowed_states",
                "список пуст: тихое убийство станет невозможным",
            );
        }
    }
}
