//! Настройки игрока (`player.toml`): тело, передвижение, подкат, ступени, окна-входы, камера,
//! заметность.

use serde::{Deserialize, Serialize};

use super::validate::{Scope, Validate};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerTuning {
    pub body: BodyTuning,
    pub locomotion: LocomotionTuning,
    pub direction: DirectionTuning,
    pub fall_damage: FallDamageTuning,
    pub carry: CarryTuning,
    pub slide: SlideTuning,
    pub steps: StepTuning,
    pub openings: OpeningsTuning,
    pub camera: CameraTuning,
    pub view: ViewTuning,
    pub exposure: ExposureTuning,
    pub hints: HintTuning,
}

/// Размеры тела игрока. Капсула, глаза и приседание.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BodyTuning {
    pub radius: f32,
    pub stand_height: f32,
    pub crouch_height: f32,
    pub stand_eye_height: f32,
    pub crouch_eye_height: f32,
    /// Время перехода между стойками, с.
    pub stance_transition_time: f32,
}

impl BodyTuning {
    pub fn height(&self, crouching: bool) -> f32 {
        if crouching {
            self.crouch_height
        } else {
            self.stand_height
        }
    }

    pub fn eye_height(&self, crouching: bool) -> f32 {
        if crouching {
            self.crouch_eye_height
        } else {
            self.stand_eye_height
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LocomotionTuning {
    /// Медленный шаг (зажат Alt), м/с.
    pub slow_walk_speed: f32,
    /// Обычный ход — режим по умолчанию, м/с.
    pub walk_speed: f32,
    /// Рывок (Shift), м/с.
    pub run_speed: f32,
    pub crouch_speed: f32,
    /// Ускорение на земле (модель Source): прибавка скорости за секунду = rate × целевая скорость.
    pub ground_accel_rate: f32,
    /// Трение на земле, 1/с: скорость теряет `max(скорость, stop_speed) × friction × dt`.
    pub ground_friction: f32,
    /// Ниже этой скорости трение тормозит постоянно (короткий «хвост» остановки), м/с.
    pub stop_speed: f32,
    /// Скорость, с которой предел скорости снижается к новому режиму, 1/с (экспонента).
    pub speed_limit_blend_rate: f32,
    pub air_acceleration: f32,
    /// Гравитация игрока, м/с² (положительное число, тянет вниз).
    pub gravity: f32,
    pub jump_velocity: f32,
    pub max_fall_speed: f32,
    /// Сколько секунд после схода с края прыжок ещё разрешён.
    pub coyote_time: f32,
    /// Сколько секунд нажатие прыжка ждёт касания земли.
    pub jump_buffer_time: f32,
    /// Высота падения (от вершины полёта), начиная с которой теряется горизонтальная скорость, м.
    pub landing_brake_min_height: f32,
    /// Доля горизонтальной скорости, теряемая при жёстком приземлении.
    pub landing_brake: f32,
}

impl LocomotionTuning {
    /// Высота вершины прыжка с места, м.
    pub fn jump_apex(&self) -> f32 {
        self.jump_velocity * self.jump_velocity / (2.0 * self.gravity)
    }
}

/// Штраф за направление (`player.toml` → `[direction]`): множители к пределу скорости по углу между
/// вводом и взглядом. Углы от направления взгляда, градусы.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DirectionTuning {
    /// С этого угла движение — «вбок».
    pub side_from_deg: f32,
    /// С этого угла движение — «назад».
    pub back_from_deg: f32,
    /// Ширина плавного перехода на каждой границе зон.
    pub blend_deg: f32,
    pub slow_walk_side: f32,
    pub slow_walk_back: f32,
    pub walk_side: f32,
    pub walk_back: f32,
    pub run_side: f32,
    pub run_back: f32,
    pub crouch_side: f32,
    pub crouch_back: f32,
}

/// Урон от падения (`player.toml` → `[fall_damage]`) по высоте от вершины полёта, м.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FallDamageTuning {
    /// Ниже этой высоты урона нет.
    pub min_height: f32,
    /// С этой высоты падение смертельно.
    pub lethal_height: f32,
}

/// Ноша (`player.toml` → `[carry]`): тело на плечах героя. Признак «несёт тело»
/// включает перенос; правила ядра берут его параметром.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CarryTuning {
    /// Доля скорости с телом — одна ко всем походкам (ход 4,0 → 3,5 м/с).
    pub speed_factor: f32,
    /// Поднять тело, с: герой на месте.
    pub pickup_time: f32,
    /// Положить тело тихо, с: герой на месте.
    pub drop_time: f32,
    /// Бросить тело, с: героя не держит.
    pub throw_time: f32,
    /// Тело, упавшее само (сброшено, упало у края), с этой высоты, м: оглушённый погибает.
    /// Тело на плечах разделяет падение героя: для него порог — `fall_damage.min_height`.
    pub fatal_drop_height: f32,
    /// Тело, упавшее само, с этой высоты шумит `body_fall`, как при устранении; ниже оседает без
    /// шума, м.
    pub quiet_drop_height: f32,
    /// Тело упало с этой высоты, м: громкий шум `body_fall_high`.
    pub loud_drop_height: f32,
    /// Уступ для укладки: высота площадки над полом под ступнями героя, м.
    pub ledge_min_height: f32,
    pub ledge_max_height: f32,
    /// Глубина площадки по взгляду от переднего края, м.
    pub ledge_min_depth: f32,
    /// Свободно с каждой стороны от точки укладки, м.
    pub ledge_side_clearance: f32,
}

impl Validate for CarryTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        s.up_to("speed_factor", self.speed_factor, 1.0);
        s.positive("pickup_time", self.pickup_time);
        s.positive("drop_time", self.drop_time);
        s.positive("throw_time", self.throw_time);
        s.positive("fatal_drop_height", self.fatal_drop_height);
        s.positive("quiet_drop_height", self.quiet_drop_height);
        s.positive("loud_drop_height", self.loud_drop_height);
        s.less(
            ("quiet_drop_height", self.quiet_drop_height),
            ("loud_drop_height", self.loud_drop_height),
        );
        // Тело, которое погибает от падения, не падает тихо.
        s.ordered(
            ("loud_drop_height", self.loud_drop_height),
            ("fatal_drop_height", self.fatal_drop_height),
        );
        s.positive("ledge_min_height", self.ledge_min_height);
        s.positive("ledge_max_height", self.ledge_max_height);
        s.less(
            ("ledge_min_height", self.ledge_min_height),
            ("ledge_max_height", self.ledge_max_height),
        );
        s.positive("ledge_min_depth", self.ledge_min_depth);
        s.non_negative("ledge_side_clearance", self.ledge_side_clearance);
    }
}

/// Подкат (`player.toml` → `[slide]`): присед на бегу. Скорости горизонтальные, м/с.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SlideTuning {
    /// Подкат начинается, только если скорость не ниже этой.
    pub min_entry_speed: f32,
    /// Прибавка скорости в начале подката с земли (при приземлении в подкат прибавки нет).
    pub boost: f32,
    /// Прибавка не поднимает скорость выше этой.
    pub max_entry_speed: f32,
    /// Равномерное торможение в подкате, м/с².
    pub deceleration: f32,
    /// Медленнее этого подкат кончается.
    pub exit_speed: f32,
    /// Подкат не длиннее этого, с.
    pub max_duration: f32,
    /// Насколько быстро можно довернуть направление подката, °/с.
    pub steer_rate_deg: f32,
    /// Всего подкат доворачивается не больше чем на столько от начального направления, градусы.
    pub max_steer_deg: f32,
    /// Склон круче этого (и не круче `slope_max_deg`) разгоняет подкат вниз, градусы.
    pub slope_min_deg: f32,
    pub slope_max_deg: f32,
    /// После конца подката новый не начнётся раньше, с.
    pub cooldown: f32,
}

/// Автоподъём на ступени и бордюры.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StepTuning {
    /// Ступень не выше этого, м.
    pub max_height: f32,
    /// Площадка ступени не мельче этого, м.
    pub min_depth: f32,
    /// Насколько перед капсулой искать верх ступени, м.
    pub probe_ahead: f32,
    /// Боковые пробы ставятся на этой доле радиуса капсулы.
    pub side_probe: f32,
    /// Прилипание к полу при спуске (`floor_snap_length` тела), м.
    pub snap_down: f32,
}

/// Окна-входы зданий. Числа проверки данных уровня: на передвижение не влияют.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningsTuning {
    /// Наименьшая глубина ниши окна-входа, м: стена здания с такими окнами (`shell.wall_thickness`)
    /// не тоньше — тело в приседе помещается в нишу.
    pub window_niche_min_depth: f32,
    /// Наименьшая высота подоконника окна-входа над полом комнаты, в которую оно ведёт, м: ниже —
    /// это уже ступень.
    pub window_sill_min_height: f32,
    /// Наибольшая высота подоконника над полом комнаты, м: выше — выход изнутри неудобен. Снаружи
    /// высоту подоконника ограничивают правила подъёма, не это поле.
    pub window_sill_max_height: f32,
}

impl Validate for OpeningsTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        s.positive("window_niche_min_depth", self.window_niche_min_depth);
        s.positive("window_sill_min_height", self.window_sill_min_height);
        s.positive("window_sill_max_height", self.window_sill_max_height);
        s.ordered(
            ("window_sill_min_height", self.window_sill_min_height),
            ("window_sill_max_height", self.window_sill_max_height),
        );
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CameraTuning {
    pub fov_deg: f32,
    /// Радиан поворота на пиксель движения мыши.
    pub mouse_sensitivity: f32,
    pub pitch_limit_deg: f32,
    pub lean_distance: f32,
    pub lean_roll_deg: f32,
    /// Пружина выглядывания: жёсткость, 1/с².
    pub lean_stiffness: f32,
    /// Пружина выглядывания: затухание, 1/с. ζ = damping / (2√stiffness) строго в (0, 1).
    pub lean_damping: f32,
    /// За сколько секунд тело плавно поворачивается к уступу или жертве.
    pub snap_turn_time: f32,
}

/// Ощущения камеры (`player.toml` → `[view]`): покачивание, проседание, поле зрения, крен.
/// Только показ: на правила игры эти числа не влияют.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ViewTuning {
    pub walk_bob_vertical: f32,
    pub walk_bob_lateral: f32,
    pub walk_bob_roll_deg: f32,
    pub run_bob_vertical: f32,
    pub run_bob_lateral: f32,
    pub run_bob_roll_deg: f32,
    pub sneak_bob_vertical: f32,
    pub sneak_bob_lateral: f32,
    pub sneak_bob_roll_deg: f32,
    pub bob_blend_rate: f32,
    pub idle_sway: f32,
    pub idle_sway_hz: f32,
    pub landing_min_impact: f32,
    pub landing_dip_per_impact: f32,
    pub landing_dip_max: f32,
    pub landing_pitch_per_impact_deg: f32,
    pub landing_pitch_max_deg: f32,
    pub landing_spring_hz: f32,
    pub landing_damping: f32,
    pub jump_dip: f32,
    pub hang_catch_dip: f32,
    pub step_smoothing_rate: f32,
    pub step_smoothing_min: f32,
    pub run_fov_add_deg: f32,
    pub crouch_fov_add_deg: f32,
    pub fov_rate: f32,
    pub strafe_roll_deg: f32,
    pub tilt_rate: f32,
    /// В подкате глаза ниже глаз в приседе на столько, м.
    pub slide_eye_drop: f32,
    /// Крен камеры в подкате, градусы.
    pub slide_roll_deg: f32,
    /// Прибавка поля зрения в подкате, градусы.
    pub slide_fov_add_deg: f32,
    /// Скорость входа камеры в позу подката и выхода из неё, 1/с.
    pub slide_blend_rate: f32,
}

/// Насколько игрока легко заметить в разных состояниях (множитель к скорости набора подозрения).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExposureTuning {
    pub standing: f32,
    pub crouching: f32,
    /// Добавка к заметности на обычном ходу (медленный шаг — без добавки).
    pub walking_bonus: f32,
    /// Добавка к заметности в рывке.
    pub running_bonus: f32,
    /// Заметность в подкате (без добавки бега).
    pub sliding: f32,
    /// Множитель заметности, пока игрок висит на уступе.
    pub hanging: f32,
    /// Во время рывка телепорта и подъёма на уступ.
    pub traversing: f32,
    /// Пока управление заблокировано (тихое убийство).
    pub locked: f32,
}

/// Надписи обучения — переходное, до `PromptService` (М19).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HintTuning {
    /// Надпись считается увиденной, пробыв на экране столько секунд: мелькнувшая на кадр
    /// покажется снова.
    pub seen_seconds: f32,
}

impl Validate for PlayerTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        let b = &self.body;
        let mut sb = s.scope("body");
        sb.positive("radius", b.radius);
        sb.positive("stand_height", b.stand_height);
        sb.positive("crouch_height", b.crouch_height);
        sb.ordered(
            ("crouch_height", b.crouch_height),
            ("stand_height", b.stand_height),
        );
        sb.ordered(
            ("radius*2", b.radius * 2.0),
            ("crouch_height", b.crouch_height),
        );
        sb.ordered(
            ("crouch_eye_height", b.crouch_eye_height),
            ("stand_eye_height", b.stand_eye_height),
        );
        sb.ordered(
            ("stand_eye_height", b.stand_eye_height),
            ("stand_height", b.stand_height),
        );
        sb.ordered(
            ("crouch_eye_height", b.crouch_eye_height),
            ("crouch_height", b.crouch_height),
        );
        sb.positive("stance_transition_time", b.stance_transition_time);
        // Глаза в подкате опускаются ниже глаз в приседе, но не до пола.
        s.scope("view").less(
            ("slide_eye_drop", self.view.slide_eye_drop),
            ("body.crouch_eye_height", b.crouch_eye_height),
        );

        let l = &self.locomotion;
        let mut sl = s.scope("locomotion");
        sl.positive("slow_walk_speed", l.slow_walk_speed);
        sl.positive("walk_speed", l.walk_speed);
        sl.positive("run_speed", l.run_speed);
        sl.positive("crouch_speed", l.crouch_speed);
        sl.ordered(
            ("slow_walk_speed", l.slow_walk_speed),
            ("walk_speed", l.walk_speed),
        );
        sl.ordered(("walk_speed", l.walk_speed), ("run_speed", l.run_speed));
        sl.positive("speed_limit_blend_rate", l.speed_limit_blend_rate);
        sl.positive("gravity", l.gravity);
        sl.positive("ground_accel_rate", l.ground_accel_rate);
        sl.positive("ground_friction", l.ground_friction);
        sl.positive("stop_speed", l.stop_speed);
        // На целевой скорости w за секунду прибавляется rate·w, а трение отнимает friction·w:
        // при rate ≤ friction целевая скорость недостижима.
        sl.less(
            ("ground_friction", l.ground_friction),
            ("ground_accel_rate", l.ground_accel_rate),
        );
        sl.non_negative("air_acceleration", l.air_acceleration);
        sl.positive("jump_velocity", l.jump_velocity);
        sl.positive("max_fall_speed", l.max_fall_speed);
        sl.non_negative("coyote_time", l.coyote_time);
        sl.non_negative("jump_buffer_time", l.jump_buffer_time);
        sl.non_negative("landing_brake_min_height", l.landing_brake_min_height);
        sl.open_unit("landing_brake", l.landing_brake);

        self.direction.validate(&mut s.scope("direction"));
        let f = &self.fall_damage;
        let mut sf = s.scope("fall_damage");
        sf.positive("min_height", f.min_height);
        sf.less(
            ("min_height", f.min_height),
            ("lethal_height", f.lethal_height),
        );
        // Обычный прыжок на тот же уровень не ранит.
        sf.less(
            ("locomotion.jump_apex", l.jump_apex()),
            ("min_height", f.min_height),
        );
        // Тело на плечах разделяет падение героя и цело ниже `min_height`: иначе нести
        // было бы опаснее, чем сбросить.
        sf.less(
            ("carry.fatal_drop_height", self.carry.fatal_drop_height),
            ("min_height", f.min_height),
        );
        self.carry.validate(&mut s.scope("carry"));

        let sd = &self.slide;
        let mut ssd = s.scope("slide");
        sd.validate(&mut ssd);
        // Подкат начинается на бегу: порог не выше скорости бега, иначе бегом его не начать.
        ssd.ordered(
            ("min_entry_speed", sd.min_entry_speed),
            ("locomotion.run_speed", l.run_speed),
        );
        // Выход может быть чуть медленнее приседа (выход 2,5 при приседе 2,9 — после подката
        // тело разгоняется), но не медленнее медленного шага: иначе подкат «ползёт».
        ssd.ordered(
            ("locomotion.slow_walk_speed", l.slow_walk_speed),
            ("exit_speed", sd.exit_speed),
        );

        let st = &self.steps;
        let mut ss = s.scope("steps");
        ss.positive("max_height", st.max_height);
        ss.positive("min_depth", st.min_depth);
        ss.positive("probe_ahead", st.probe_ahead);
        ss.unit("side_probe", st.side_probe);
        ss.positive("snap_down", st.snap_down);
        // Иначе тело, поднявшись на ступень, не «доедет» вниз со ступени той же высоты.
        ss.ordered(("max_height", st.max_height), ("snap_down", st.snap_down));

        self.openings.validate(&mut s.scope("openings"));

        let c = &self.camera;
        let mut sc = s.scope("camera");
        sc.angle("fov_deg", c.fov_deg, 179.0);
        sc.positive("mouse_sensitivity", c.mouse_sensitivity);
        sc.angle("pitch_limit_deg", c.pitch_limit_deg, 89.9);
        sc.non_negative("lean_distance", c.lean_distance);
        sc.non_negative("lean_roll_deg", c.lean_roll_deg);
        sc.positive("lean_stiffness", c.lean_stiffness);
        sc.positive("lean_damping", c.lean_damping);
        // Пружина считается аналитически для недодемпфированного случая.
        sc.open_unit(
            "lean_damping / (2·√lean_stiffness)",
            c.lean_damping / (2.0 * c.lean_stiffness.sqrt()),
        );
        sc.positive("snap_turn_time", c.snap_turn_time);

        self.view.validate(&mut s.scope("view"));

        let e = &self.exposure;
        let mut se = s.scope("exposure");
        se.non_negative("standing", e.standing);
        se.non_negative("crouching", e.crouching);
        se.non_negative("walking_bonus", e.walking_bonus);
        se.non_negative("running_bonus", e.running_bonus);
        se.ordered(
            ("walking_bonus", e.walking_bonus),
            ("running_bonus", e.running_bonus),
        );
        se.non_negative("sliding", e.sliding);
        se.non_negative("hanging", e.hanging);
        se.non_negative("traversing", e.traversing);
        se.non_negative("locked", e.locked);
        s.scope("hints")
            .positive("seen_seconds", self.hints.seen_seconds);
    }
}

/// Связи подката с передвижением проверяет `PlayerTuning`.
impl Validate for SlideTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        s.positive("min_entry_speed", self.min_entry_speed);
        s.non_negative("boost", self.boost);
        s.positive("deceleration", self.deceleration);
        s.positive("exit_speed", self.exit_speed);
        s.positive("max_duration", self.max_duration);
        s.non_negative("steer_rate_deg", self.steer_rate_deg);
        if !(self.max_steer_deg.is_finite() && (0.0..=180.0).contains(&self.max_steer_deg)) {
            s.fail(
                "max_steer_deg",
                format!("должно быть в [0, 180]°, сейчас {}", self.max_steer_deg),
            );
        }
        s.angle("slope_min_deg", self.slope_min_deg, 90.0);
        s.angle("slope_max_deg", self.slope_max_deg, 90.0);
        s.less(
            ("slope_min_deg", self.slope_min_deg),
            ("slope_max_deg", self.slope_max_deg),
        );
        s.non_negative("cooldown", self.cooldown);
        s.ordered(
            ("min_entry_speed", self.min_entry_speed),
            ("max_entry_speed", self.max_entry_speed),
        );
        // Подкат кончается медленнее, чем начинается.
        s.less(
            ("exit_speed", self.exit_speed),
            ("min_entry_speed", self.min_entry_speed),
        );
    }
}

impl Validate for DirectionTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        s.positive("blend_deg", self.blend_deg);
        let half = self.blend_deg * 0.5;
        // Зоны «вперёд — вбок — назад» идут по порядку, переходы не налезают друг на друга и на края.
        s.less(
            ("blend_deg / 2", half),
            ("side_from_deg", self.side_from_deg),
        );
        s.ordered(
            (
                "side_from_deg + blend_deg",
                self.side_from_deg + self.blend_deg,
            ),
            ("back_from_deg", self.back_from_deg),
        );
        s.ordered(
            ("back_from_deg + blend_deg / 2", self.back_from_deg + half),
            ("180", 180.0),
        );
        for (field, value) in [
            ("slow_walk_side", self.slow_walk_side),
            ("slow_walk_back", self.slow_walk_back),
            ("walk_side", self.walk_side),
            ("walk_back", self.walk_back),
            ("run_side", self.run_side),
            ("run_back", self.run_back),
            ("crouch_side", self.crouch_side),
            ("crouch_back", self.crouch_back),
        ] {
            if !(value.is_finite() && value > 0.0 && value <= 1.0) {
                s.fail(field, format!("должно быть в (0, 1], сейчас {value}"));
            }
        }
    }
}

impl Validate for ViewTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        for (field, value) in [
            ("walk_bob_vertical", self.walk_bob_vertical),
            ("walk_bob_lateral", self.walk_bob_lateral),
            ("walk_bob_roll_deg", self.walk_bob_roll_deg),
            ("run_bob_vertical", self.run_bob_vertical),
            ("run_bob_lateral", self.run_bob_lateral),
            ("run_bob_roll_deg", self.run_bob_roll_deg),
            ("sneak_bob_vertical", self.sneak_bob_vertical),
            ("sneak_bob_lateral", self.sneak_bob_lateral),
            ("sneak_bob_roll_deg", self.sneak_bob_roll_deg),
            ("idle_sway", self.idle_sway),
            ("landing_min_impact", self.landing_min_impact),
            ("landing_dip_per_impact", self.landing_dip_per_impact),
            ("landing_dip_max", self.landing_dip_max),
            (
                "landing_pitch_per_impact_deg",
                self.landing_pitch_per_impact_deg,
            ),
            ("landing_pitch_max_deg", self.landing_pitch_max_deg),
            ("jump_dip", self.jump_dip),
            ("hang_catch_dip", self.hang_catch_dip),
            ("step_smoothing_min", self.step_smoothing_min),
            ("run_fov_add_deg", self.run_fov_add_deg),
            ("strafe_roll_deg", self.strafe_roll_deg),
            ("slide_eye_drop", self.slide_eye_drop),
            ("slide_roll_deg", self.slide_roll_deg),
            ("slide_fov_add_deg", self.slide_fov_add_deg),
        ] {
            s.non_negative(field, value);
        }
        for (field, value) in [
            ("bob_blend_rate", self.bob_blend_rate),
            ("idle_sway_hz", self.idle_sway_hz),
            ("landing_spring_hz", self.landing_spring_hz),
            ("step_smoothing_rate", self.step_smoothing_rate),
            ("fov_rate", self.fov_rate),
            ("tilt_rate", self.tilt_rate),
            ("slide_blend_rate", self.slide_blend_rate),
        ] {
            s.positive(field, value);
        }
        // Знак свободный (присед может сужать или расширять поле зрения), но число должно быть числом.
        if !self.crouch_fov_add_deg.is_finite() {
            s.fail("crouch_fov_add_deg", "должно быть конечным числом");
        }
        // Формула импульса пружины рассчитана на недодемпфированный случай.
        s.open_unit("landing_damping", self.landing_damping);
    }
}
