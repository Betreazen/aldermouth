//! `mission.toml` (М17): схема целей и триггеров, ссылки на охрану и области, порядок
//! `requires`.

use stealth_core::level::{Objective, ObjectiveKind, Trigger, TriggerAction, TriggerOn};

use crate::support::{assert_problem, assert_valid, copy_fixture, minimal, problems};

/// Цель «устранить охранника фикстуры».
fn eliminate(id: &str, target: &str) -> Objective {
    Objective {
        id: id.into(),
        title: "HUD_OBJECTIVE_ELIMINATE".into(),
        kind: ObjectiveKind::Eliminate,
        required: true,
        requires: Vec::new(),
        target: Some(target.into()),
        item: None,
        area: None,
    }
}

fn flag_on_down(guard: &str, flag: &str) -> Trigger {
    Trigger {
        on: TriggerOn::AgentDown { id: guard.into() },
        actions: vec![TriggerAction::SetFlag { flag: flag.into() }],
    }
}

#[test]
fn fixture_mission_is_valid_with_target_and_trigger() {
    let mut raw = minimal();
    raw.mission
        .objectives
        .insert(0, eliminate("kill", "fish_cutter"));
    raw.mission.objectives[1].requires = vec!["kill".into()];
    raw.mission
        .triggers
        .push(flag_on_down("fish_cutter", "cutter_down"));
    assert_valid(&raw);
}

#[test]
fn objective_needs_a_title() {
    let mut raw = minimal();
    raw.mission.objectives[0].title = " ".into();
    assert_problem(&raw, &["mission.toml", "objectives[0]", "title"]);
}

#[test]
fn mission_needs_a_title() {
    let mut raw = minimal();
    raw.mission.title = String::new();
    assert_problem(&raw, &["mission.toml", "title"]);
}

#[test]
fn eliminate_target_is_a_guard_of_the_level() {
    let mut raw = minimal();
    raw.mission.objectives.push(eliminate("kill", "nobody"));
    assert_problem(&raw, &["objectives[1]", "target", "nobody"]);
}

#[test]
fn eliminate_needs_target_and_nothing_else() {
    let mut raw = minimal();
    let mut kill = eliminate("kill", "fish_cutter");
    kill.target = None;
    kill.area = Some("extraction".into());
    raw.mission.objectives.push(kill);
    assert_problem(&raw, &["objectives[1]", "target", "eliminate"]);
    assert_problem(&raw, &["objectives[1]", "area", "eliminate"]);
}

#[test]
fn reach_area_is_a_known_area() {
    let mut raw = minimal();
    raw.mission.objectives[0].area = Some("pier_boat".into());
    assert_problem(&raw, &["objectives[0]", "area", "pier_boat", "extraction"]);
}

#[test]
fn reach_needs_area_and_nothing_else() {
    let mut raw = minimal();
    raw.mission.objectives[0].area = None;
    raw.mission.objectives[0].item = Some("k1_nail".into());
    assert_problem(&raw, &["objectives[0]", "area", "reach"]);
    assert_problem(&raw, &["objectives[0]", "item", "reach"]);
}

#[test]
fn collect_is_not_executed_yet() {
    let mut raw = minimal();
    let mut take = eliminate("take", "fish_cutter");
    take.kind = ObjectiveKind::Collect;
    take.target = None;
    take.item = Some("k1_nail".into());
    raw.mission.objectives.push(take);
    assert_problem(&raw, &["objectives[1]", "kind", "collect", "ItemTaken"]);
}

#[test]
fn requires_names_an_objective_above() {
    let mut raw = minimal();
    raw.mission
        .objectives
        .push(eliminate("kill", "fish_cutter"));
    raw.mission.objectives[0].requires = vec!["kill".into()];
    assert_problem(&raw, &["objectives[0]", "requires", "kill", "выше"]);
}

#[test]
fn requires_cannot_name_itself_or_repeat() {
    let mut raw = minimal();
    raw.mission.objectives[0].requires = vec!["extract".into()];
    assert_problem(&raw, &["objectives[0]", "requires", "extract"]);
    let mut raw = minimal();
    raw.mission
        .objectives
        .insert(0, eliminate("kill", "fish_cutter"));
    raw.mission.objectives[1].requires = vec!["kill".into(), "kill".into()];
    assert_problem(&raw, &["objectives[1]", "requires", "повтор"]);
}

#[test]
fn mission_needs_a_required_objective() {
    let mut raw = minimal();
    raw.mission.objectives[0].required = false;
    assert_problem(&raw, &["mission.toml", "objectives", "обязательн"]);
}

#[test]
fn trigger_event_names_a_guard_and_does_something() {
    let mut raw = minimal();
    let mut trigger = flag_on_down("ghost", "x");
    trigger.actions.clear();
    raw.mission.triggers.push(trigger);
    assert_problem(&raw, &["triggers[0]", "on.id", "ghost"]);
    assert_problem(&raw, &["triggers[0]", "do", "пуст"]);
}

#[test]
fn trigger_flag_is_not_blank() {
    let mut raw = minimal();
    raw.mission.triggers.push(flag_on_down("fish_cutter", " "));
    assert_problem(&raw, &["triggers[0]", "do[0].flag"]);
}

#[test]
fn trigger_text_parses_with_one_action_kind() {
    let dir = copy_fixture("minimal");
    let path = dir.join("mission.toml");
    let text = std::fs::read_to_string(&path).expect("читается");
    let with_trigger = text.replace(
        "triggers = []",
        "triggers = [{ on = { event = \"agent_down\", id = \"fish_cutter\" }, \
         do = [{ action = \"set_flag\", flag = \"cutter_down\" }] }]",
    );
    std::fs::write(&path, &with_trigger).expect("пишется");
    let raw = stealth_core::level::load_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        raw.mission.triggers,
        vec![flag_on_down("fish_cutter", "cutter_down")]
    );
    assert!(problems(&raw).is_empty());

    let unknown = with_trigger.replace("set_flag", "show_hint");
    std::fs::write(&path, unknown).expect("пишется");
    let err = stealth_core::level::load_dir(&dir).expect_err("неизвестное действие — ошибка");
    assert!(err.to_string().contains("show_hint"), "{err}");
}
