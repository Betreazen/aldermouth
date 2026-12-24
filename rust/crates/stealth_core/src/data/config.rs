//! Схема настроек игры.
//!
//! Все числа баланса и ощущений живут в TOML-файлах (`game/data/tuning/*.toml`), а не в коде.
//! Каждый файл — один домен (`player`, `perception`, …). Поля обязательны: значения по умолчанию в коде
//! нет, поэтому забытое поле — ошибка загрузки, а не тихое «0». Неизвестные поля тоже ошибка
//! (`deny_unknown_fields`), чтобы опечатка в имени не терялась.
//!
//! Единицы в данных — человеческие: метры, секунды, градусы. Перевод в радианы делают методы-хелперы.
//!
//! Типы каждого домена и их проверка живут в своём модуле (`data/<домен>.rs`); здесь — список
//! доменов, загрузка, проверка связей между доменами и реэкспорт типов по прежним путям
//! (`stealth_core::config::PlayerTuning` и т. п.). Новый домен — модуль и одна строка в
//! `domains!`.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub use super::abilities::*;
pub use super::guards::*;
pub use super::interaction::*;
pub use super::lamps::*;
pub use super::noise::*;
pub use super::perception::*;
pub use super::player::*;
pub use super::simulation::*;
pub(crate) use super::validate::Validate;
pub use super::validate::{Scope, Validator};
pub use super::world::*;
use crate::error::{ConfigError, ConfigResult};

/// Список доменов: поле [`GameTuning`], имя файла `<домен>.toml` и тип настроек. Из него же
/// строятся [`DOMAIN_FILES`], разбор и проверка каждого домена, поэтому они не расходятся.
macro_rules! domains {
    ($($domain:ident: $tuning:ty),+ $(,)?) => {
        /// Имена файлов доменов. Это часть схемы: загрузчик ищет `<имя>.toml` в каталоге настроек.
        pub const DOMAIN_FILES: [&str; [$(stringify!($domain)),+].len()] = [$(stringify!($domain)),+];

        /// Все настройки игры, собранные из файлов доменов. `Serialize` даёт то же дерево, что и
        /// файлы: по нему слой движка отдаёт значения по пути (`player.locomotion.walk_speed`).
        #[derive(Debug, Clone, PartialEq, Serialize)]
        pub struct GameTuning {
            $(pub $domain: $tuning,)+
        }

        impl GameTuning {
            /// Разбирает каждый домен из текста, который отдаёт `text`.
            fn parse_domains(
                mut text: impl FnMut(&str) -> ConfigResult<String>,
            ) -> ConfigResult<Self> {
                Ok(Self {
                    $($domain: parse(stringify!($domain), &text(stringify!($domain))?)?,)+
                })
            }

            /// Проверяет каждый домен отдельно; связи между доменами — в `validate_cross_references`.
            fn validate_domains(&self, v: &mut Validator) {
                $(self.$domain.validate(&mut v.scope(stringify!($domain)));)+
            }
        }
    };
}

domains! {
    player: PlayerTuning,
    perception: PerceptionTuning,
    noise: NoiseTuning,
    guards: GuardTuning,
    abilities: AbilityTuning,
    simulation: SimulationTuning,
    lamps: LampTuning,
    world: WorldTuning,
    interaction: InteractionTuning,
}

impl GameTuning {
    /// Собирает настройки, запрашивая текст каждого домена у `read`.
    ///
    /// `read` получает имя домена (без расширения) и возвращает содержимое файла. Так ядро не знает,
    /// откуда берутся файлы: из `res://` в игре или с диска в тестах.
    pub fn load_with<F>(mut read: F) -> ConfigResult<Self>
    where
        F: FnMut(&str) -> Result<String, String>,
    {
        let tuning = Self::parse_domains(|domain| {
            read(domain).map_err(|reason| ConfigError::Read {
                domain: domain.to_owned(),
                reason,
            })
        })?;
        tuning.validate()?;
        Ok(tuning)
    }

    /// Читает настройки из каталога `dir` с диска (`<домен>.toml`). Для тестов и инструментов;
    /// игра читает файлы через Godot.
    pub fn load_dir(dir: &Path) -> ConfigResult<Self> {
        Self::load_with(|domain| {
            let path = dir.join(format!("{domain}.toml"));
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
        })
    }

    /// Проверяет диапазоны и связи между полями. Вызывается при каждой загрузке.
    pub fn validate(&self) -> ConfigResult<()> {
        let mut v = Validator::default();
        self.validate_domains(&mut v);
        self.validate_cross_references(&mut v);
        v.finish()
    }

    fn validate_cross_references(&self, v: &mut Validator) {
        let steps = &self.player.steps;
        let mantle = &self.abilities.mantle;
        // Ступень, которую тело берёт само, должна быть ниже уступа, на который забираются руками.
        v.scope("player.steps").less(
            ("max_height", steps.max_height),
            ("abilities.mantle.min_height", mantle.min_height),
        );
        let l = &self.player.locomotion;
        // Обычный прыжок на тот же уровень бесшумен: шум приземления — только с большей высоты.
        v.scope("noise.landing").less(
            ("player.locomotion.jump_apex", l.jump_apex()),
            ("min_fall_height", self.noise.landing.min_fall_height),
        );
        // Перемахивание на бегу должно быть достижимо рывком.
        v.scope("abilities.mantle").ordered(
            ("vault_min_speed", mantle.vault_min_speed),
            ("player.locomotion.run_speed", l.run_speed),
        );
        // …но не обычным ходом: само, без нажатия, перемахивают только на бегу.
        v.scope("abilities.mantle").less(
            ("player.locomotion.walk_speed", l.walk_speed),
            ("vault_min_speed", mantle.vault_min_speed),
        );
        // Обычный прыжок не тормозит при приземлении.
        v.scope("player.locomotion").less(
            ("jump_apex", l.jump_apex()),
            ("landing_brake_min_height", l.landing_brake_min_height),
        );
        // Наименьший низкий проём ниже роста стоя: иначе «только в приседе» не бывает.
        v.scope("abilities.mantle").less(
            (
                "player.body.crouch_height + clearance",
                self.player.body.crouch_height + mantle.clearance,
            ),
            ("player.body.stand_height", self.player.body.stand_height),
        );
        // Спуск с края в вис ищет грань под краем на высоте груди тела в висе: грудь должна
        // быть ниже края.
        v.scope("abilities.ledge").less(
            (
                "player.body.stand_height / 2",
                self.player.body.stand_height * 0.5,
            ),
            ("hang_drop", self.abilities.ledge.hang_drop),
        );
        // В позе тихого убийства капсулы игрока и жертвы не должны пересекаться (радиус охранника —
        // данные сцены, его проверяет интеграционный тест).
        let body = &self.player.body;
        v.scope("abilities.takedown").ordered(
            (
                "2·player.body.radius + abilities.ledge.surface_skin",
                2.0 * body.radius + self.abilities.ledge.surface_skin,
            ),
            ("pose_distance", self.abilities.takedown.pose_distance),
        );
        for (id, archetype) in &self.guards.archetypes {
            let mut s = v.scope(&format!("guards.archetypes.{id}"));
            if !self.perception.profiles.contains_key(&archetype.perception) {
                s.fail(
                    "perception",
                    format!("нет профиля восприятия «{}»", archetype.perception),
                );
            }
            if !self.guards.behaviours.contains_key(&archetype.behaviour) {
                s.fail(
                    "behaviour",
                    format!("нет профиля поведения «{}»", archetype.behaviour),
                );
            }
        }
    }

    /// Те же настройки деревом TOML (таблица доменов, как в файлах): по нему слой движка отдаёт
    /// значения по пути (`player.locomotion.walk_speed`).
    pub fn to_tree(&self) -> ConfigResult<toml::Value> {
        to_tree(self)
    }

    /// Профиль архетипа охранника по идентификатору.
    pub fn archetype(&self, id: &str) -> ConfigResult<&GuardArchetype> {
        self.guards
            .archetypes
            .get(id)
            .ok_or_else(|| ConfigError::UnknownId {
                kind: "архетип охранника",
                id: id.to_owned(),
            })
    }

    pub fn perception_profile(&self, id: &str) -> ConfigResult<&PerceptionProfile> {
        self.perception
            .profiles
            .get(id)
            .ok_or_else(|| ConfigError::UnknownId {
                kind: "профиль восприятия",
                id: id.to_owned(),
            })
    }

    pub fn behaviour_profile(&self, id: &str) -> ConfigResult<&BehaviourProfile> {
        self.guards
            .behaviours
            .get(id)
            .ok_or_else(|| ConfigError::UnknownId {
                kind: "профиль поведения",
                id: id.to_owned(),
            })
    }

    /// Числа лампы по id пресета (`lamps.toml`).
    pub fn lamp(&self, id: &str) -> ConfigResult<&LampStats> {
        self.lamps
            .presets
            .get(id)
            .ok_or_else(|| ConfigError::UnknownId {
                kind: "пресет лампы",
                id: id.to_owned(),
            })
    }

    pub fn target_profile(&self, id: &str) -> ConfigResult<&TargetProfile> {
        self.perception
            .targets
            .get(id)
            .ok_or_else(|| ConfigError::UnknownId {
                kind: "профиль цели восприятия",
                id: id.to_owned(),
            })
    }
}

fn to_tree<T: Serialize>(value: &T) -> ConfigResult<toml::Value> {
    toml::Value::try_from(value).map_err(|e| ConfigError::Tree(e.to_string()))
}

fn parse<T: for<'de> Deserialize<'de>>(domain: &str, text: &str) -> ConfigResult<T> {
    toml::from_str(text).map_err(|e| ConfigError::Parse {
        domain: domain.to_owned(),
        reason: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{shipped_tuning_dir, tuning};
    use std::collections::BTreeMap;

    fn read_shipped(domain: &str) -> String {
        std::fs::read_to_string(shipped_tuning_dir().join(format!("{domain}.toml"))).unwrap()
    }

    /// Загружает настройки, подменив текст одного домена.
    fn load_with_override(
        domain: &str,
        edit: impl Fn(String) -> String,
    ) -> ConfigResult<GameTuning> {
        GameTuning::load_with(|d| {
            let text = read_shipped(d);
            Ok(if d == domain { edit(text) } else { text })
        })
    }

    #[test]
    fn shipped_tuning_is_valid() {
        let t = tuning();
        assert!(t.archetype("guard").is_ok());
        assert!(t.target_profile("player").is_ok());
        assert!(t.target_profile("body").is_ok());
    }

    /// Дерево настроек повторяет файлы: каждый домен, записанный обратно в TOML, читается в то же
    /// значение. На этом держится доступ по пути из GDScript (`GameConfig.value`).
    #[test]
    fn serialized_tuning_round_trips_through_domain_files() {
        let t = tuning();
        let tree = toml::Table::try_from(&t).unwrap();
        let back = GameTuning::load_with(|domain| {
            toml::to_string(&tree[domain]).map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(back, t);
        let walk = &tree["player"]["locomotion"]["walk_speed"];
        assert_eq!(
            walk.as_float(),
            Some(f64::from(t.player.locomotion.walk_speed))
        );
    }

    /// Пути дробных чисел дерева, которые теряют точность в `f32`. Целые, строки и даты
    /// пропускаются: в параметры `f32` они не идут.
    fn lossy_float_paths(value: &toml::Value, path: &str, out: &mut Vec<String>) {
        match value {
            toml::Value::Float(f) => {
                if f64::from(*f as f32).to_bits() != f.to_bits() {
                    out.push(path.to_owned());
                }
            }
            toml::Value::Table(table) => {
                for (key, child) in table {
                    let child_path = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    lossy_float_paths(child, &child_path, out);
                }
            }
            toml::Value::Array(items) => {
                for (i, child) in items.iter().enumerate() {
                    lossy_float_paths(child, &format!("{path}[{i}]"), out);
                }
            }
            _ => {}
        }
    }

    /// Дробные числа дерева (`GameConfig.value`) — `f32` ядра, расширенные до `f64`. Поэтому
    /// GDScript передавал их в параметры `f32` фасадов без потерь, а ядро (перезарядка, часы пути в
    /// `world::player`) считает `f64::from(f32)` — так же, как прежний счёт GDScript
    /// в `float` (кадр конца перезарядки и подъёма, риск). Если поле настроек станет `f64` со
    /// значением вроде 1,2, тест упадёт раньше, чем молча сдвинутся кадры.
    #[test]
    fn tree_floats_survive_f32_round_trip() {
        let t = tuning();
        let tree = t.to_tree().unwrap();
        let mut lossy = Vec::new();
        lossy_float_paths(&tree, "", &mut lossy);
        assert!(lossy.is_empty(), "теряют точность в f32: {lossy:?}");

        // Пути, которые GDScript отдаёт в параметры `f32`.
        let abilities = &tree["abilities"];
        for (value, field) in [
            (&abilities["blink"]["cooldown"], t.abilities.blink.cooldown),
            (
                &abilities["blink"]["travel_time"],
                t.abilities.blink.travel_time,
            ),
            (
                &abilities["takedown"]["snap_time"],
                t.abilities.takedown.snap_time,
            ),
        ] {
            assert_eq!(value.as_float(), Some(f64::from(field)));
        }

        // Проверка ловит число, которого нет в `f32`.
        let mut probe = Vec::new();
        lossy_float_paths(&toml::Value::Float(1.2), "probe", &mut probe);
        assert_eq!(probe, ["probe"]);
    }

    /// Ветка отказа перевода в дерево: у TOML ключи — только строки.
    #[test]
    fn untranslatable_value_is_a_tree_error() {
        let bad = BTreeMap::from([((1u8, 2u8), 1.0f32)]);
        let r = to_tree(&bad);
        assert!(matches!(r, Err(ConfigError::Tree(_))), "{r:?}");
        assert!(tuning().to_tree().is_ok());
    }

    #[test]
    fn every_domain_file_exists() {
        for domain in DOMAIN_FILES {
            assert!(
                shipped_tuning_dir()
                    .join(format!("{domain}.toml"))
                    .is_file(),
                "{domain}"
            );
        }
    }

    #[test]
    fn missing_field_is_an_error() {
        let r = load_with_override("player", |t| t.replace("walk_speed = 4.0", ""));
        assert!(matches!(r, Err(ConfigError::Parse { .. })), "{r:?}");
    }

    #[test]
    fn unknown_field_is_an_error() {
        let r = load_with_override("simulation", |t| t + "\nsensor_upadte_hz = 3.0\n");
        assert!(matches!(r, Err(ConfigError::Parse { .. })), "{r:?}");
    }

    #[test]
    fn out_of_range_values_are_all_reported() {
        let r = load_with_override("player", |t| {
            t.replace("walk_speed = 4.0", "walk_speed = -1.0")
                .replace("fov_deg = 85.0", "fov_deg = 400.0")
        });
        let Err(ConfigError::Invalid(problems)) = r else {
            panic!("ожидалась ошибка валидации: {r:?}")
        };
        assert!(problems.iter().any(|p| p.contains("walk_speed")));
        assert!(problems.iter().any(|p| p.contains("fov_deg")));
    }

    #[test]
    fn dangling_archetype_reference_is_an_error() {
        let r = load_with_override("guards", |t| {
            t.replace("perception = \"guard\"", "perception = \"ghost\"")
        });
        let Err(ConfigError::Invalid(problems)) = r else {
            panic!("{r:?}")
        };
        assert!(problems.iter().any(|p| p.contains("ghost")));
    }

    #[test]
    fn post_search_suspicion_must_stay_below_alert() {
        let r = load_with_override("perception", |t| {
            t.replacen(
                "post_search_suspicion = 0.35",
                "post_search_suspicion = 1.0",
                1,
            )
        });
        let Err(ConfigError::Invalid(problems)) = r else {
            panic!("{r:?}")
        };
        assert!(problems.iter().any(|p| p.contains("alert_threshold")));
    }

    /// Битое значение даёт ошибку, в тексте которой есть имя поля.
    fn assert_rejected(domain: &str, from: &str, to: &str, field: &str) {
        let r = load_with_override(domain, |t| {
            assert!(t.contains(from), "в {domain}.toml нет «{from}»");
            t.replacen(from, to, 1)
        });
        let Err(ConfigError::Invalid(problems)) = r else {
            panic!("{from} → {to}: ожидалась ошибка валидации, получено {r:?}")
        };
        assert!(
            problems.iter().any(|p| p.contains(field)),
            "{from} → {to}: нет ошибки про {field}: {problems:?}"
        );
    }

    /// доля gain у края для шумов движения героя — в (0, 1]: ноль вернул бы неслышимые
    /// шаги у края, больше единицы — шаг у края громче, чем у источника.
    #[test]
    fn movement_edge_gain_is_in_unit_range() {
        for bad in ["0.0", "1.5", "-0.2"] {
            assert_rejected(
                "perception",
                "movement_edge_gain = 0.6 ",
                &format!("movement_edge_gain = {bad} "),
                "movement_edge_gain",
            );
        }
    }

    #[test]
    fn landing_spring_must_be_underdamped() {
        assert_rejected(
            "player",
            "landing_damping = 0.65",
            "landing_damping = 1.0",
            "landing_damping",
        );
    }

    #[test]
    fn step_must_be_lower_than_mantle() {
        assert_rejected(
            "player",
            "max_height = 0.5 ",
            "max_height = 0.6 ",
            "player.steps",
        );
    }

    #[test]
    fn takedown_pose_must_clear_both_capsules() {
        assert_rejected(
            "abilities",
            "pose_distance = 0.9",
            "pose_distance = 0.5",
            "pose_distance",
        );
    }

    #[test]
    fn acceleration_must_beat_friction() {
        assert_rejected(
            "player",
            "ground_accel_rate = 10.0",
            "ground_accel_rate = 8.0",
            "ground_accel_rate",
        );
    }

    #[test]
    fn snap_down_must_cover_step_height() {
        assert_rejected("player", "snap_down = 0.55", "snap_down = 0.3", "snap_down");
    }

    #[test]
    fn window_openings_are_validated() {
        assert_rejected(
            "player",
            "window_niche_min_depth = 0.5",
            "window_niche_min_depth = 0.0",
            "player.openings.window_niche_min_depth",
        );
        assert_rejected(
            "player",
            "window_sill_min_height = 0.6",
            "window_sill_min_height = -0.6",
            "player.openings.window_sill_min_height",
        );
        assert_rejected(
            "player",
            "window_sill_max_height = 1.5",
            "window_sill_max_height = 0.5",
            "player.openings.window_sill_max_height",
        );
    }

    #[test]
    fn blink_rules_are_validated() {
        assert_rejected(
            "abilities",
            "air_ground_probe = 2.0",
            "air_ground_probe = 0.5",
            "air_ground_probe",
        );
        assert_rejected(
            "abilities",
            "travel_ease_power = 3.0",
            "travel_ease_power = 0.5",
            "travel_ease_power",
        );
        assert_rejected(
            "abilities",
            "rise_fraction = 0.55",
            "rise_fraction = 1.0",
            "rise_fraction",
        );
        assert_rejected(
            "abilities",
            "aim_half_angle_deg = 40.0",
            "aim_half_angle_deg = 120.0",
            "aim_half_angle_deg",
        );
    }

    #[test]
    fn every_suspicious_noise_needs_a_threat_class() {
        assert_rejected("noise", "footstep = \"minor\"", "", "footstep");
        assert_rejected(
            "noise",
            "body_fall = \"major\"",
            "body_fal = \"major\"",
            "body_fal",
        );
        assert_rejected(
            "perception",
            "minor_cap = 0.6 ",
            "minor_cap = 1.0 ",
            "minor_cap",
        );
        assert_rejected(
            "guards",
            "hear_turn_delay = 0.5 ",
            "hear_turn_delay = 2.0 ",
            "reaction_delay",
        );
    }

    #[test]
    fn slide_rules_are_validated() {
        // Выход из подката быстрее входа: подкат кончился бы сразу.
        assert_rejected(
            "player",
            "exit_speed = 2.5",
            "exit_speed = 6.0",
            "exit_speed",
        );
        // Порог входа выше бега: бегом подкат не начать.
        assert_rejected(
            "player",
            "min_entry_speed = 5.2",
            "min_entry_speed = 7.0",
            "min_entry_speed",
        );
        // Выход медленнее медленного шага: подкат «ползёт».
        assert_rejected(
            "player",
            "exit_speed = 2.5",
            "exit_speed = 1.5",
            "exit_speed",
        );
        assert_rejected(
            "player",
            "slide_eye_drop = 0.12",
            "slide_eye_drop = 1.1",
            "slide_eye_drop",
        );
        assert_rejected(
            "abilities",
            "slide_engage_distance = 3.2",
            "slide_engage_distance = 2.0",
            "slide_engage_distance",
        );
        assert_rejected(
            "abilities",
            "attempt_reach_factor = 2.0",
            "attempt_reach_factor = 0.5",
            "attempt_reach_factor",
        );
        assert_rejected(
            "abilities",
            "attempt_height_delta = 2.0",
            "attempt_height_delta = 0.3",
            "attempt_height_delta",
        );
        assert_rejected("noise", "interval = 2.0", "interval = 0.0", "interval");
        assert_rejected(
            "player",
            "slope_max_deg = 40.0",
            "slope_max_deg = 5.0",
            "slope_max_deg",
        );
        assert_rejected(
            "player",
            "max_steer_deg = 45.0",
            "max_steer_deg = 200.0",
            "max_steer_deg",
        );
    }

    #[test]
    fn speed_modes_are_ordered() {
        assert_rejected(
            "player",
            "slow_walk_speed = 2.0",
            "slow_walk_speed = 5.0",
            "walk_speed",
        );
        assert_rejected(
            "player",
            "speed_limit_blend_rate = 8.0",
            "speed_limit_blend_rate = 0.0",
            "speed_limit_blend_rate",
        );
        assert_rejected("player", "gravity = 15.0", "gravity = -1.0", "gravity");
        assert_rejected(
            "player",
            "walking_bonus = 0.1",
            "walking_bonus = 0.5",
            "running_bonus",
        );
    }

    #[test]
    fn direction_zones_are_validated() {
        assert_rejected(
            "player",
            "back_from_deg = 140.0",
            "back_from_deg = 80.0",
            "back_from_deg",
        );
        assert_rejected(
            "player",
            "blend_deg = 20.0",
            "blend_deg = 150.0",
            "side_from_deg",
        );
        assert_rejected("player", "run_back = 0.55", "run_back = 0.0", "run_back");
        assert_rejected("player", "walk_side = 0.7", "walk_side = 1.5", "walk_side");
    }

    #[test]
    fn fall_damage_is_validated() {
        assert_rejected(
            "player",
            "lethal_height = 17.0",
            "lethal_height = 5.0",
            "lethal_height",
        );
        // Порог урона ниже вершины обычного прыжка: прыжок на месте ранил бы.
        assert_rejected(
            "player",
            "min_height = 8.0 ",
            "min_height = 1.0 ",
            "fall_damage.min_height",
        );
    }

    #[test]
    fn ordinary_jump_must_land_silently() {
        assert_rejected(
            "noise",
            "min_fall_height = 2.5",
            "min_fall_height = 1.5",
            "min_fall_height",
        );
        assert_rejected(
            "player",
            "jump_velocity = 7.7",
            "jump_velocity = 9.5",
            "min_fall_height",
        );
    }

    #[test]
    fn lean_spring_must_be_underdamped() {
        assert_rejected(
            "player",
            "lean_damping = 12.0",
            "lean_damping = 20.0",
            "lean_damping",
        );
    }

    #[test]
    fn mantle_and_blink_limits_are_validated() {
        assert_rejected(
            "abilities",
            "low_max_height = 1.25",
            "low_max_height = 1.7",
            "mid_max_height",
        );
        assert_rejected(
            "abilities",
            "grab_fall_speed_max = 20.0",
            "grab_fall_speed_max = 5.0",
            "grab_fall_speed_max",
        );
        assert_rejected(
            "abilities",
            "low_opening_duration_scale = 1.5",
            "low_opening_duration_scale = 0.5",
            "low_opening_duration_scale",
        );
        assert_rejected(
            "abilities",
            "vault_min_speed = 5.0",
            "vault_min_speed = 9.0",
            "vault_min_speed",
        );
        assert_rejected(
            "abilities",
            "vault_min_speed = 5.0",
            "vault_min_speed = 3.0",
            "vault_min_speed",
        );
        assert_rejected(
            "player",
            "landing_brake_min_height = 2.5",
            "landing_brake_min_height = 1.5",
            "landing_brake_min_height",
        );
        assert_rejected("abilities", "max_rise = 5.0", "max_rise = 0.5", "max_rise");
        for bad in ["height_tolerance = 0.02", "height_tolerance = -0.001"] {
            assert_rejected(
                "abilities",
                "height_tolerance = 0.005",
                bad,
                "height_tolerance",
            );
        }
    }

    #[test]
    fn missing_noise_event_is_an_error() {
        let r = load_with_override("noise", |t| t.replace("shout = 28.0", ""));
        let Err(ConfigError::Invalid(problems)) = r else {
            panic!("{r:?}")
        };
        assert!(problems.iter().any(|p| p.contains("shout")));
    }

    #[test]
    fn shipped_masking_profiles_are_read() {
        let t = tuning();
        let names: Vec<&str> = t.noise.masking.keys().map(String::as_str).collect();
        assert_eq!(names, ["clock", "crane", "surf"]);
        assert_eq!(t.noise.masking["surf"].rest_times.len(), 6);
    }

    #[test]
    fn masking_profiles_are_validated() {
        assert_rejected(
            "noise",
            "warning_time = 3.0",
            "warning_time = 0.0",
            "noise.masking.crane.warning_time",
        );
        assert_rejected(
            "noise",
            "active_time = 11.0",
            "active_time = -1.0",
            "noise.masking.clock.active_time",
        );
        assert_rejected(
            "noise",
            "radius = 8.0",
            "radius = 0.0",
            "noise.masking.surf.radius",
        );
        assert_rejected(
            "noise",
            "rest_times = [30.0]",
            "rest_times = []",
            "noise.masking.crane.rest_times",
        );
        assert_rejected(
            "noise",
            "rest_times = [5.0, 4.0,",
            "rest_times = [5.0, 0.0,",
            "noise.masking.surf.rest_times[1]",
        );
    }

    #[test]
    fn masking_profile_with_a_missing_field_is_a_parse_error() {
        let r = load_with_override("noise", |t| t.replacen("radius = 14.0", "", 1));
        assert!(matches!(r, Err(ConfigError::Parse { .. })), "{r:?}");
    }
}
