//! `challenges/<id>.toml`: чтение общим загрузчиком уровня и проверка с путём до
//! поля. Фикстура — `minimal/challenges/trial.toml`.

use stealth_core::level::{
    self, AwarenessLevel, ChallengeFile, FailWhen, RawLevel, ScoreMetric, ScoreTerm,
};
use stealth_core::traversal::BlinkOutcome;

use crate::support::{assert_problem, assert_valid, copy_fixture, minimal, problems};

const FILE: &str = "challenges/trial.toml";

fn trial(raw: &mut RawLevel) -> &mut ChallengeFile {
    raw.challenges
        .iter_mut()
        .find(|c| c.id == "trial")
        .expect("в фикстуре есть испытание trial")
}

fn read_errors(dir: &std::path::Path) -> Vec<String> {
    match level::load_dir(dir) {
        Err(stealth_core::ConfigError::Invalid(list)) => list,
        Ok(_) => panic!("ожидались ошибки чтения"),
        Err(other) => panic!("ожидался список ошибок, а пришло: {other}"),
    }
}

#[test]
fn fixture_challenge_is_read_and_valid() {
    let mut raw = minimal();
    assert_eq!(raw.challenges.len(), 1);
    let c = trial(&mut raw);
    assert_eq!(c.seed, 7);
    assert_eq!(c.limits.blinks, Some(0));
    assert_eq!(c.limits.takedowns, None);
    assert_eq!(
        c.fail,
        [
            FailWhen::Awareness {
                level: AwarenessLevel::Suspicious
            },
            FailWhen::BlinkOutcome {
                outcome: BlinkOutcome::Fall
            },
        ]
    );
    assert_eq!(
        c.score.terms[1],
        ScoreTerm {
            metric: ScoreMetric::WastedPresses,
            k: -200.0
        }
    );
    assert_valid(&raw);
}

#[test]
fn level_without_challenges_folder_has_none() {
    let dir = copy_fixture("minimal");
    std::fs::remove_dir_all(dir.join("challenges")).expect("папка удаляется");
    let raw = level::load_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert!(raw.challenges.is_empty());
}

#[test]
fn challenge_file_name_matches_its_id() {
    let dir = copy_fixture("minimal");
    std::fs::rename(dir.join(FILE), dir.join("challenges/other.toml")).expect("переименовывается");
    let errors = read_errors(&dir);
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("challenges/other.toml: ") && e.contains("trial")),
        "{errors:#?}"
    );
}

#[test]
fn unknown_field_in_challenge_is_an_error_with_file() {
    let dir = copy_fixture("minimal");
    crate::support::edit(&dir, FILE, |t| t.replace("seed = 7", "seed = 7\nlives = 3"));
    let errors = read_errors(&dir);
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("challenges/trial.toml: ") && e.contains("lives")),
        "{errors:#?}"
    );
}

#[test]
fn unknown_awareness_level_is_an_error() {
    let dir = copy_fixture("minimal");
    crate::support::edit(&dir, FILE, |t| t.replace("\"suspicious\"", "\"curious\""));
    let errors = read_errors(&dir);
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("challenges/trial.toml: ") && e.contains("curious")),
        "{errors:#?}"
    );
}

#[test]
fn time_limit_is_positive_and_finite() {
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let mut raw = minimal();
        trial(&mut raw).limits.time_s = bad;
        assert_problem(&raw, &[FILE, "limits.time_s"]);
    }
}

#[test]
fn challenge_needs_a_title_and_a_required_objective() {
    let mut raw = minimal();
    let c = trial(&mut raw);
    c.title = " ".into();
    c.objectives[0].required = false;
    assert_problem(&raw, &[FILE, "title"]);
    assert_problem(&raw, &[FILE, "objectives", "обязательной"]);
}

#[test]
fn objectives_are_checked_as_in_mission() {
    let mut raw = minimal();
    trial(&mut raw).objectives[0].target = Some("nobody".into());
    assert_problem(&raw, &[FILE, "objectives[0]", "target", "nobody"]);
}

#[test]
fn reach_area_is_extraction_or_own_area() {
    let mut raw = minimal();
    trial(&mut raw).objectives[1].area = Some("extraction".into());
    assert_valid(&raw);
    trial(&mut raw).objectives[1].area = Some("pier".into());
    assert_problem(&raw, &[FILE, "objectives[1]", "area", "pier", "dock"]);
}

#[test]
fn areas_are_unique_boxes_not_named_extraction() {
    let mut raw = minimal();
    let c = trial(&mut raw);
    let mut twin = c.areas[0].clone();
    twin.min[1] = 5.0;
    c.areas.push(twin);
    let mut named = c.areas[0].clone();
    named.id = "extraction".into();
    c.areas.push(named);
    let list = problems(&raw);
    assert!(
        list.iter()
            .any(|p| p.contains(FILE) && p.contains("areas[1]") && p.contains("повтор")),
        "{list:#?}"
    );
    assert!(
        list.iter()
            .any(|p| p.contains("areas[1]") && p.contains("min")),
        "{list:#?}"
    );
    assert!(
        list.iter()
            .any(|p| p.contains("areas[2]") && p.contains("extraction")),
        "{list:#?}"
    );
}

#[test]
fn start_lies_inside_level_bounds() {
    let mut raw = minimal();
    let start = trial(&mut raw).start.as_mut().expect("старт задан");
    start.position = [500.0, 0.0, 0.0];
    start.facing = [0.0, 0.0];
    assert_problem(&raw, &[FILE, "start.position"]);
    assert_problem(&raw, &[FILE, "start.facing"]);
}

#[test]
fn score_numbers_are_finite_and_metrics_unique() {
    let mut raw = minimal();
    let c = trial(&mut raw);
    c.score.base = f64::NAN;
    c.score.terms[0].k = f64::INFINITY;
    c.score.terms.push(ScoreTerm {
        metric: ScoreMetric::TimeS,
        k: -1.0,
    });
    assert_problem(&raw, &[FILE, "score.base"]);
    assert_problem(&raw, &[FILE, "score.terms[0].k"]);
    assert_problem(&raw, &[FILE, "score.terms[2]", "time_s"]);
}

#[test]
fn fail_conditions_are_not_repeated() {
    let mut raw = minimal();
    let c = trial(&mut raw);
    let first = c.fail[0];
    c.fail.push(first);
    assert_problem(&raw, &[FILE, "fail[2]", "повтор"]);
}

#[test]
fn trigger_of_challenge_names_a_guard() {
    let mut raw = minimal();
    trial(&mut raw).triggers.push(level::Trigger {
        on: level::TriggerOn::AgentDown {
            id: "nobody".into(),
        },
        actions: vec![level::TriggerAction::SetFlag { flag: "x".into() }],
    });
    assert_problem(&raw, &[FILE, "triggers[0]", "nobody"]);
}

#[test]
fn time_limit_is_between_one_tick_and_a_day() {
    for bad in [0.01, 86_400.5] {
        let mut raw = minimal();
        trial(&mut raw).limits.time_s = bad;
        assert_problem(&raw, &[FILE, "limits.time_s"]);
    }
    for good in [1.0 / 60.0, 86_400.0] {
        let mut raw = minimal();
        trial(&mut raw).limits.time_s = good;
        assert_valid(&raw);
    }
}

#[test]
fn score_numbers_are_bounded_by_a_million() {
    let mut raw = minimal();
    let c = trial(&mut raw);
    c.score.base = 1.0e6 + 1.0;
    c.score.terms[0].k = -1.0e6 - 1.0;
    assert_problem(&raw, &[FILE, "score.base"]);
    assert_problem(&raw, &[FILE, "score.terms[0].k"]);
    let mut raw = minimal();
    let c = trial(&mut raw);
    c.score.base = -1.0e6;
    c.score.terms[1].k = 1.0e6;
    assert_valid(&raw);
}

#[test]
fn landed_low_height_is_finite_and_not_negative() {
    for bad in [-0.1, f64::NAN] {
        let mut raw = minimal();
        trial(&mut raw)
            .fail
            .push(FailWhen::LandedLow { above_start: bad });
        assert_problem(&raw, &[FILE, "fail[2].above_start"]);
    }
    let mut raw = minimal();
    trial(&mut raw)
        .fail
        .push(FailWhen::LandedLow { above_start: 0.5 });
    assert_valid(&raw);
}

/// охрана испытания — список id из `placement.toml`; не задан — вся охрана уровня.
#[test]
fn guards_list_is_optional_and_names_placement_guards() {
    let mut raw = minimal();
    assert_eq!(
        trial(&mut raw).guards,
        None,
        "в фикстуре поля нет — вся охрана"
    );
    trial(&mut raw).guards = Some(vec!["fish_cutter".into()]);
    assert_valid(&raw);
    trial(&mut raw).guards = Some(vec![
        "fish_cutter".into(),
        "nobody".into(),
        "fish_cutter".into(),
    ]);
    assert_problem(&raw, &[FILE, "guards[1]", "nobody"]);
    assert_problem(&raw, &[FILE, "guards[2]", "повтор"]);
}

/// цель «устранить» — среди охраны испытания, иначе цель не исполнима.
#[test]
fn eliminate_target_must_be_active() {
    let mut raw = minimal();
    trial(&mut raw).guards = Some(Vec::new());
    assert_problem(
        &raw,
        &[FILE, "objectives[0]", "target", "fish_cutter", "guards"],
    );
}

/// охранник триггера — среди охраны испытания, иначе триггер не сработает.
#[test]
fn trigger_guard_must_be_active() {
    let mut raw = minimal();
    let c = trial(&mut raw);
    // Цель «устранить» снята: проверяется только триггер.
    c.objectives.remove(0);
    c.guards = Some(Vec::new());
    c.triggers.push(level::Trigger {
        on: level::TriggerOn::AgentDown {
            id: "fish_cutter".into(),
        },
        actions: Vec::new(),
    });
    assert_problem(&raw, &[FILE, "triggers[0]", "fish_cutter", "guards"]);
    let list = problems(&raw);
    assert!(
        !list
            .iter()
            .any(|p| p.contains("objectives") && p.contains("guards")),
        "{list:#?}"
    );
}

#[test]
fn guards_list_is_read_from_file() {
    let dir = copy_fixture("minimal");
    crate::support::edit(&dir, FILE, |t| {
        t.replace("seed = 7", "seed = 7\nguards = [\"fish_cutter\"]")
    });
    let raw = level::load_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        raw.challenges[0].guards,
        Some(vec!["fish_cutter".to_owned()])
    );
}
