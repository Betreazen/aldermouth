//! Эталон текстов ошибок настроек.
//!
//! Тексты — интерфейс для геймдизайнера: перенос кода и замена ручных проверок помощниками `Scope`
//! их не меняют. Тест не зависит от поставляемых чисел и комментариев в TOML:
//! - ошибки проверки — поставляемые настройки, одно поле (или оба участника связи) меняется в коде,
//!   полный текст ошибки сверяется с константой;
//! - ошибки разбора — дерево поставляемых настроек портится и записывается обратно в TOML; сверяются
//!   начало текста и ключевая часть сообщения `toml`/`serde`, без номеров строк и цитат.

use crate::config::GameTuning;
use crate::error::ConfigError;
use crate::test_support::{shipped_tuning_dir, tuning};

/// Полный текст ошибки проверки после правки `edit` поставляемых настроек.
fn invalid(edit: impl FnOnce(&mut GameTuning)) -> String {
    let mut t = tuning();
    edit(&mut t);
    let result = t.validate();
    assert!(
        matches!(result, Err(ConfigError::Invalid(_))),
        "ожидалась ошибка проверки: {result:?}"
    );
    result.unwrap_err().to_string()
}

fn problem(line: &str) -> String {
    format!("недопустимые настройки:\n  - {line}")
}

/// Текст ошибки загрузки, если дерево поставляемых настроек испортить правкой `edit`.
fn parse_error(edit: impl FnOnce(&mut toml::Table)) -> String {
    let mut tree = toml::Table::try_from(tuning()).unwrap();
    edit(&mut tree);
    match GameTuning::load_with(|domain| toml::to_string(&tree[domain]).map_err(|e| e.to_string()))
    {
        Ok(_) => panic!("ожидалась ошибка разбора"),
        Err(e) => {
            assert!(matches!(e, ConfigError::Parse { .. }), "{e:?}");
            e.to_string()
        }
    }
}

fn table<'a>(tree: &'a mut toml::Table, path: &[&str]) -> &'a mut toml::Table {
    path.iter().fold(tree, |t, key| {
        t.get_mut(*key)
            .and_then(toml::Value::as_table_mut)
            .unwrap_or_else(|| panic!("нет раздела «{key}»"))
    })
}

fn assert_parse_error(text: &str, domain: &str, key_part: &str) {
    let prefix = format!("ошибка в файле настроек «{domain}»: TOML parse error");
    assert!(text.starts_with(&prefix), "{text}");
    assert!(text.contains(key_part), "нет «{key_part}» в {text}");
}

#[test]
fn parse_error_texts_are_stable() {
    let text = parse_error(|tree| {
        table(tree, &["simulation", "perception"]).insert("sensor_upadte_hz".into(), 3.0.into());
    });
    assert_parse_error(&text, "simulation", "unknown field `sensor_upadte_hz`");

    let text = parse_error(|tree| {
        table(tree, &["player", "locomotion"]).remove("walk_speed");
    });
    assert_parse_error(&text, "player", "missing field `walk_speed`");

    let text = parse_error(|tree| {
        table(tree, &["player", "locomotion"]).insert("walk_speed".into(), "быстро".into());
    });
    assert_parse_error(&text, "player", "invalid type: string \"быстро\"");

    let text = parse_error(|tree| {
        table(tree, &["simulation", "perception"])
            .insert("max_sensor_updates_per_tick".into(), 8.5.into());
    });
    assert_parse_error(&text, "simulation", "invalid type: floating point `8.5`");

    let text = parse_error(|tree| {
        table(tree, &["noise", "threat"]).insert("footstep".into(), "tiny".into());
    });
    assert_parse_error(&text, "noise", "unknown variant `tiny`");

    // поле переименовано; старое имя в данных называет себя и новое имя среди ожидаемых.
    let text = parse_error(|tree| {
        let hearing = table(tree, &["perception", "profiles", "guard", "hearing"]);
        let share = hearing
            .remove("movement_edge_gain")
            .expect("поле в поставке");
        hearing.insert("footstep_edge_gain".into(), share);
    });
    assert_parse_error(&text, "perception", "unknown field `footstep_edge_gain`");
    assert!(
        text.contains("`movement_edge_gain`"),
        "нет нового имени в {text}"
    );
}

#[test]
fn range_error_texts_are_stable() {
    let cases: Vec<(String, String)> = vec![
        (
            invalid(|t| t.simulation.perception.sensor_update_hz = 0.0),
            problem("simulation.perception.sensor_update_hz: должно быть > 0, сейчас 0"),
        ),
        (
            invalid(|t| t.player.locomotion.coyote_time = -0.1),
            problem("player.locomotion.coyote_time: должно быть ≥ 0, сейчас -0.1"),
        ),
        (
            invalid(|t| t.noise.propagation.occlusion_factor = 1.5),
            problem("noise.propagation.occlusion_factor: должно быть в [0, 1], сейчас 1.5"),
        ),
        (
            invalid(|t| t.player.locomotion.landing_brake = 1.0),
            problem("player.locomotion.landing_brake: должно быть в (0, 1), сейчас 1"),
        ),
        (
            invalid(|t| t.player.camera.fov_deg = 400.0),
            problem("player.camera.fov_deg: угол должен быть в (0, 179]°, сейчас 400"),
        ),
        (
            invalid(|t| {
                t.player.locomotion.ground_friction = 8.0;
                t.player.locomotion.ground_accel_rate = 8.0;
            }),
            problem("player.locomotion.ground_accel_rate: должно быть > ground_friction (8 ≥ 8)"),
        ),
        (
            invalid(|t| {
                t.abilities.blink.max_air_rise = 1.0;
                t.abilities.blink.max_rise = 0.5;
            }),
            problem("abilities.blink.max_rise: должно быть ≥ max_air_rise (1 > 0.5)"),
        ),
        (
            invalid(|t| t.player.slide.max_steer_deg = 200.0),
            problem("player.slide.max_steer_deg: должно быть в [0, 180]°, сейчас 200"),
        ),
        (
            invalid(|t| t.player.direction.walk_side = 1.5),
            problem("player.direction.walk_side: должно быть в (0, 1], сейчас 1.5"),
        ),
        (
            invalid(|t| t.player.view.crouch_fov_add_deg = f32::NAN),
            problem("player.view.crouch_fov_add_deg: должно быть конечным числом"),
        ),
        (
            invalid(|t| t.abilities.blink.travel_ease_power = 0.5),
            problem("abilities.blink.travel_ease_power: должно быть ≥ 1, сейчас 0.5"),
        ),
        (
            invalid(|t| t.abilities.blink.travel_ease_power = f32::NAN),
            problem("abilities.blink.travel_ease_power: должно быть ≥ 1, сейчас NaN"),
        ),
        (
            invalid(|t| t.abilities.mantle.rise_ease_power = 0.5),
            problem("abilities.mantle.rise_ease_power: должно быть ≥ 1, сейчас 0.5"),
        ),
        (
            invalid(|t| t.abilities.takedown.snap_ease_power = 0.5),
            problem("abilities.takedown.snap_ease_power: должно быть ≥ 1, сейчас 0.5"),
        ),
        (
            invalid(|t| t.abilities.mantle.low_opening_duration_scale = 0.5),
            problem("abilities.mantle.low_opening_duration_scale: должно быть ≥ 1, сейчас 0.5"),
        ),
        (
            invalid(|t| t.abilities.mantle.low_opening_duration_scale = f32::INFINITY),
            problem("abilities.mantle.low_opening_duration_scale: должно быть ≥ 1, сейчас inf"),
        ),
        (
            invalid(|t| {
                t.abilities.ledge.surface_skin = 0.02;
                t.abilities.mantle.height_tolerance = 0.02;
            }),
            problem(
                "abilities.mantle.height_tolerance: должно быть < ledge.surface_skin (0.02 ≥ 0.02)",
            ),
        ),
        (
            invalid(|t| {
                t.abilities.ledge.surface_skin = 0.02;
                t.abilities.mantle.forward_reach = 0.02;
            }),
            problem(
                "abilities.mantle.forward_reach: должно быть > ledge.surface_skin: дальше от стены вис не найти (0.02 ≤ 0.02)",
            ),
        ),
        (
            invalid(|t| t.abilities.takedown.allowed_states.clear()),
            problem(
                "abilities.takedown.allowed_states: список пуст: тихое убийство станет невозможным",
            ),
        ),
        (
            invalid(|t| t.simulation.perception.max_sensor_updates_per_tick = 0),
            problem("simulation.perception.max_sensor_updates_per_tick: должно быть ≥ 1"),
        ),
        (
            invalid(|t| t.simulation.perception.max_vision_rays_per_tick = 0),
            problem("simulation.perception.max_vision_rays_per_tick: должно быть ≥ 1"),
        ),
        (
            invalid(|t| t.simulation.perception.max_hearing_rays_per_tick = 0),
            problem("simulation.perception.max_hearing_rays_per_tick: должно быть ≥ 1"),
        ),
        (
            invalid(|t| target_samples(t).clear()),
            problem("perception.targets.body.samples: нужна хотя бы одна точка"),
        ),
        (
            invalid(|t| {
                target_samples(t).insert("Torso".into(), 0.0);
            }),
            problem("perception.targets.body.samples.Torso: должно быть > 0, сейчас 0"),
        ),
        (
            invalid(|t| {
                t.noise.events.remove("shout");
            }),
            problem("noise.events: нет радиуса для события «shout»"),
        ),
        (
            invalid(|t| {
                t.noise.threat.remove("footstep");
            }),
            problem("noise.threat: нет класса угрозы для шума «footstep»"),
        ),
        (
            invalid(|t| {
                let threat = t.noise.threat.remove("body_fall").unwrap();
                t.noise.threat.insert("body_fal".into(), threat);
            }),
            "недопустимые настройки:\n  - noise.threat: нет класса угрозы для шума «body_fall»\n  \
             - noise.threat: неизвестный шум «body_fal»"
                .to_owned(),
        ),
        (
            invalid(|t| {
                let guard = t.perception.profiles.get_mut("guard").unwrap();
                guard.hearing.minor_cap = 1.0;
                guard.awareness.alert_threshold = 1.0;
            }),
            problem(
                "perception.profiles.guard.hearing.awareness.alert_threshold: должно быть > \
                 minor_cap (1 ≥ 1)",
            ),
        ),
    ];
    for (actual, expected) in cases {
        assert_eq!(actual, expected);
    }
}

/// Степень ease-out — конечное число ≥ 1. До ручные проверки пропускали `inf` (сравнивали
/// только с NaN и с 1); общий помощник `Scope::at_least` отклоняет его, как и остальные помощники.
#[test]
fn infinite_ease_power_is_rejected() {
    let inf = |field: &str| problem(&format!("{field}: должно быть ≥ 1, сейчас inf"));
    assert_eq!(
        invalid(|t| t.abilities.blink.travel_ease_power = f32::INFINITY),
        inf("abilities.blink.travel_ease_power")
    );
    assert_eq!(
        invalid(|t| t.abilities.mantle.rise_ease_power = f32::INFINITY),
        inf("abilities.mantle.rise_ease_power")
    );
    assert_eq!(
        invalid(|t| t.abilities.takedown.snap_ease_power = f32::INFINITY),
        inf("abilities.takedown.snap_ease_power")
    );
}

/// `guards.toml [navigation]`: положительные числа, уклон в (0, 90], радиус и рост кратны ячейке.
#[test]
fn navigation_tuning_is_checked() {
    assert_eq!(
        invalid(|t| t.guards.navigation.agent_radius = 0.0),
        problem("guards.navigation.agent_radius: должно быть > 0, сейчас 0")
    );
    assert_eq!(
        invalid(|t| t.guards.navigation.agent_max_slope_deg = 91.0),
        problem("guards.navigation.agent_max_slope_deg: угол должен быть в (0, 90]°, сейчас 91")
    );
    assert_eq!(
        invalid(|t| t.guards.navigation.agent_height = f32::NAN),
        problem("guards.navigation.agent_height: должно быть > 0, сейчас NaN")
    );
    assert_eq!(
        invalid(|t| t.guards.navigation.agent_radius = 0.4),
        problem(
            "guards.navigation.agent_radius: 0.4 не кратно cell_size (0.25): запекание навмеша \
             округлит его вверх"
        )
    );
}

fn target_samples(t: &mut GameTuning) -> &mut std::collections::BTreeMap<String, f32> {
    &mut t.perception.targets.get_mut("body").unwrap().samples
}

/// Связи между доменами: оба участника задаются здесь, в тексте — эти числа.
#[test]
fn link_error_texts_are_stable() {
    let cases: Vec<(String, String)> = vec![
        (
            invalid(|t| {
                t.player.steps.max_height = 0.6;
                t.player.steps.snap_down = 0.6;
                t.abilities.mantle.min_height = 0.55;
            }),
            problem(
                "player.steps.abilities.mantle.min_height: должно быть > max_height (0.6 ≥ 0.55)",
            ),
        ),
        (
            invalid(|t| {
                // Вершина прыжка v² / 2g = 36 / 24 = 1,5 м.
                t.player.locomotion.jump_velocity = 6.0;
                t.player.locomotion.gravity = 12.0;
                t.noise.landing.min_fall_height = 1.5;
            }),
            problem(
                "noise.landing.min_fall_height: должно быть > player.locomotion.jump_apex \
                 (1.5 ≥ 1.5)",
            ),
        ),
        (
            invalid(|t| {
                t.player.locomotion.run_speed = 6.0;
                t.abilities.mantle.vault_min_speed = 9.0;
            }),
            problem(
                "abilities.mantle.player.locomotion.run_speed: должно быть ≥ vault_min_speed \
                 (9 > 6)",
            ),
        ),
        (
            invalid(|t| {
                t.player.locomotion.walk_speed = 4.0;
                t.abilities.mantle.vault_min_speed = 3.0;
            }),
            problem(
                "abilities.mantle.vault_min_speed: должно быть > player.locomotion.walk_speed \
                 (4 ≥ 3)",
            ),
        ),
        (
            invalid(|t| {
                t.player.body.radius = 0.4;
                t.abilities.ledge.surface_skin = 0.02;
                t.abilities.takedown.pose_distance = 0.5;
            }),
            problem(
                "abilities.takedown.pose_distance: должно быть ≥ 2·player.body.radius + \
                 abilities.ledge.surface_skin (0.82 > 0.5)",
            ),
        ),
        (
            invalid(|t| {
                t.guards.archetypes.get_mut("guard").unwrap().perception = "ghost".into();
            }),
            problem("guards.archetypes.guard.perception: нет профиля восприятия «ghost»"),
        ),
        (
            invalid(|t| {
                t.guards.archetypes.get_mut("guard").unwrap().behaviour = "ghost".into();
            }),
            problem("guards.archetypes.guard.behaviour: нет профиля поведения «ghost»"),
        ),
    ];
    for (actual, expected) in cases {
        assert_eq!(actual, expected);
    }
}

#[test]
fn unknown_id_and_read_error_texts_are_stable() {
    let t = tuning();
    let texts = [
        t.archetype("ghost").unwrap_err().to_string(),
        t.perception_profile("ghost").unwrap_err().to_string(),
        t.behaviour_profile("ghost").unwrap_err().to_string(),
        t.target_profile("ghost").unwrap_err().to_string(),
    ];
    assert_eq!(
        texts,
        [
            "неизвестный архетип охранника: «ghost»",
            "неизвестный профиль восприятия: «ghost»",
            "неизвестный профиль поведения: «ghost»",
            "неизвестный профиль цели восприятия: «ghost»",
        ]
    );

    let read = GameTuning::load_with(|d| {
        if d == "noise" {
            Err("нет файла".to_owned())
        } else {
            std::fs::read_to_string(shipped_tuning_dir().join(format!("{d}.toml")))
                .map_err(|e| e.to_string())
        }
    });
    assert!(matches!(read, Err(ConfigError::Read { .. })));
    assert_eq!(
        read.unwrap_err().to_string(),
        "не удалось прочитать настройки «noise»: нет файла"
    );
}

/// Спуск с края в вис: время и дальность > 0, дальность не больше предела, порог
/// «назад» в (0, 1], грудь тела в висе ниже края.
#[test]
fn lower_to_hang_limits_are_checked() {
    let cases: Vec<(String, String)> = vec![
        (
            invalid(|t| t.abilities.ledge.lower_to_hang_time = 0.0),
            problem("abilities.ledge.lower_to_hang_time: должно быть > 0, сейчас 0"),
        ),
        (
            invalid(|t| t.abilities.ledge.lower_to_hang_time = -0.5),
            problem("abilities.ledge.lower_to_hang_time: должно быть > 0, сейчас -0.5"),
        ),
        (
            invalid(|t| t.abilities.ledge.lower_max_edge_distance = 0.0),
            problem("abilities.ledge.lower_max_edge_distance: должно быть в (0, 1], сейчас 0"),
        ),
        (
            invalid(|t| t.abilities.ledge.lower_max_edge_distance = -0.1),
            problem("abilities.ledge.lower_max_edge_distance: должно быть в (0, 1], сейчас -0.1"),
        ),
        (
            invalid(|t| t.abilities.ledge.lower_max_edge_distance = 1.5),
            problem("abilities.ledge.lower_max_edge_distance: должно быть в (0, 1], сейчас 1.5"),
        ),
        (
            invalid(|t| t.abilities.ledge.lower_back_threshold = 0.0),
            problem("abilities.ledge.lower_back_threshold: должно быть в (0, 1], сейчас 0"),
        ),
        (
            invalid(|t| t.abilities.ledge.lower_back_threshold = 1.5),
            problem("abilities.ledge.lower_back_threshold: должно быть в (0, 1], сейчас 1.5"),
        ),
        (
            invalid(|t| t.abilities.ledge.hang_drop = 0.8),
            problem(
                "abilities.ledge.hang_drop: должно быть > player.body.stand_height / 2 (0.9 ≥ 0.8)",
            ),
        ),
    ];
    for (actual, expected) in cases {
        assert_eq!(actual, expected);
    }
}

/// ноша (`player.toml [carry]`), шаги с телом, шумы тел и три точки тела.
#[test]
fn carry_and_body_error_texts_are_stable() {
    let cases: Vec<(String, String)> = vec![
        (
            invalid(|t| t.player.carry.speed_factor = 0.0),
            problem("player.carry.speed_factor: должно быть в (0, 1], сейчас 0"),
        ),
        (
            invalid(|t| t.player.carry.pickup_time = 0.0),
            problem("player.carry.pickup_time: должно быть > 0, сейчас 0"),
        ),
        (
            invalid(|t| t.player.carry.loud_drop_height = 3.5),
            problem("player.carry.fatal_drop_height: должно быть ≥ loud_drop_height (3.5 > 3)"),
        ),
        (
            invalid(|t| t.player.carry.fatal_drop_height = 8.0),
            problem("player.fall_damage.min_height: должно быть > carry.fatal_drop_height (8 ≥ 8)"),
        ),
        (
            invalid(|t| t.player.carry.quiet_drop_height = 2.0),
            problem("player.carry.loud_drop_height: должно быть > quiet_drop_height (2 ≥ 2)"),
        ),
        (
            invalid(|t| t.player.carry.ledge_min_height = 1.7),
            problem("player.carry.ledge_max_height: должно быть > ledge_min_height (1.7 ≥ 1.7)"),
        ),
        (
            invalid(|t| t.player.carry.ledge_side_clearance = -0.1),
            problem("player.carry.ledge_side_clearance: должно быть ≥ 0, сейчас -0.1"),
        ),
        (
            invalid(|t| t.noise.footsteps.carry_radius_factor = 0.9),
            problem("noise.footsteps.carry_radius_factor: должно быть ≥ 1, сейчас 0.9"),
        ),
        (
            invalid(|t| t.noise.footsteps.carry_crouch_radius = -1.0),
            "недопустимые настройки:\n  - noise.footsteps.carry_crouch_radius: должно быть ≥ 0, \
             сейчас -1\n  - noise.footsteps.carry_crouch_radius: должно быть ≥ crouch_radius \
             (0 > -1)"
                .to_owned(),
        ),
        (
            invalid(|t| t.noise.footsteps.crouch_radius = 2.0),
            problem("noise.footsteps.carry_crouch_radius: должно быть ≥ crouch_radius (2 > 1.5)"),
        ),
        (
            invalid(|t| t.player.carry.ledge_max_height = f32::NAN),
            problem("player.carry.ledge_max_height: должно быть > 0, сейчас NaN"),
        ),
        (
            invalid(|t| {
                t.noise.events.remove("body_throw");
            }),
            problem("noise.events: нет радиуса для события «body_throw»"),
        ),
        (
            invalid(|t| {
                t.noise.threat.remove("body_drop_soft");
            }),
            problem("noise.threat: нет класса угрозы для шума «body_drop_soft»"),
        ),
        (
            invalid(|t| {
                target_samples(t).remove("Legs");
            }),
            problem(
                "perception.targets.body.samples: нет точки «Legs» — у тела три точки: Head, \
                 Torso, Legs",
            ),
        ),
    ];
    for (actual, expected) in cases {
        assert_eq!(actual, expected);
    }
}

/// запрет способности с ношей — обязательное поле данных способности, без значения по
/// умолчанию.
#[test]
fn missing_carry_permission_is_a_parse_error() {
    let text = parse_error(|tree| {
        table(tree, &["abilities", "blink"]).remove("allowed_while_carrying");
    });
    assert_parse_error(&text, "abilities", "missing field `allowed_while_carrying`");
}
