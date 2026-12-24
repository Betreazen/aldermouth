//! `mission.toml` (М17): ключи текстов, поля по виду цели, ссылки на охрану и области,
//! порядок `requires`, триггеры. Повтор id целей ловит `index`. Цели и триггеры испытаний
//! (`challenge.rs`) проверяются этими же функциями.

use super::at;
use super::index::Index;
use crate::config::{Scope, Validator};
use crate::level::schema::{Objective, ObjectiveKind, RawLevel, Trigger, TriggerAction, TriggerOn};

/// Файл миссии в путях ошибок.
const FILE: &str = "mission.toml";

/// Область `level.toml extraction` — цель `reach` миссии ведёт только сюда; испытание добавляет
/// свои области (`challenges/*.toml areas`).
pub const EXTRACTION_AREA: &str = "extraction";

pub(super) fn check(raw: &RawLevel, ix: &Index<'_>, v: &mut Validator) {
    let m = &raw.mission;
    if m.title.trim().is_empty() {
        v.scope(FILE).fail("title", "пустой ключ названия миссии");
    }
    goals(FILE, &m.objectives, &m.triggers, ix, &[EXTRACTION_AREA], v);
}

/// Цели и триггеры файла `file`: есть обязательная цель, у каждой — поля по виду, ссылки и
/// `requires`; у триггеров — охранник и действия. `areas` — области, известные цели `reach`.
pub(super) fn goals(
    file: &str,
    objectives: &[Objective],
    triggers: &[Trigger],
    ix: &Index<'_>,
    areas: &[&str],
    v: &mut Validator,
) {
    if !objectives.iter().any(|o| o.required) {
        v.scope(file).fail(
            "objectives",
            "нет ни одной обязательной цели (required = true): миссия кончилась бы сразу",
        );
    }
    for (i, o) in objectives.iter().enumerate() {
        let mut s = v.scope(&at(file, "objectives", i, &o.id));
        objective(&mut s, o, ix, areas);
        requires(&mut s, objectives, i);
    }
    for (i, t) in triggers.iter().enumerate() {
        let mut s = v.scope(&format!("{file}: triggers[{i}]"));
        trigger(&mut s, t, ix);
    }
}

fn objective(s: &mut Scope<'_>, o: &Objective, ix: &Index<'_>, areas: &[&str]) {
    if o.title.trim().is_empty() {
        s.fail("title", "пустой ключ текста задачи");
    }
    let kind = kind_name(o.kind);
    let expected = match o.kind {
        ObjectiveKind::Eliminate => "target",
        ObjectiveKind::Reach => "area",
        ObjectiveKind::Collect => {
            s.fail(
                "kind",
                "вид collect ядро ещё не исполняет: нет события ItemTaken (М17)",
            );
            "item"
        }
    };
    for (field, value) in [("target", &o.target), ("item", &o.item), ("area", &o.area)] {
        match (field == expected, value) {
            (true, None) => s.fail(field, format!("у цели вида {kind} поле обязательно")),
            (false, Some(_)) => s.fail(field, format!("у цели вида {kind} этого поля нет")),
            _ => {}
        }
    }
    if let (ObjectiveKind::Eliminate, Some(target)) = (o.kind, &o.target)
        && !ix.guards.contains_key(target.as_str())
    {
        s.fail(
            "target",
            format!("нет охранника «{target}» в placement.toml"),
        );
    }
    if let (ObjectiveKind::Reach, Some(area)) = (o.kind, &o.area)
        && !areas.contains(&area.as_str())
    {
        s.fail(
            "area",
            format!(
                "нет области «{area}»; известные области: {}",
                areas.join(", ")
            ),
        );
    }
}

/// `requires` — только цели выше по файлу (так циклов нет), без повторов.
fn requires(s: &mut Scope<'_>, objectives: &[Objective], i: usize) {
    let above = &objectives[..i];
    let list = &objectives[i].requires;
    for (j, id) in list.iter().enumerate() {
        if list[..j].contains(id) {
            s.fail("requires", format!("повтор цели «{id}»"));
        } else if !above.iter().any(|o| &o.id == id) {
            s.fail(
                "requires",
                format!("цель «{id}» должна быть выше по файлу (так нет циклов)"),
            );
        }
    }
}

fn trigger(s: &mut Scope<'_>, t: &Trigger, ix: &Index<'_>) {
    match &t.on {
        TriggerOn::AgentDown { id } => {
            if !ix.guards.contains_key(id.as_str()) {
                s.fail("on.id", format!("нет охранника «{id}» в placement.toml"));
            }
        }
    }
    if t.actions.is_empty() {
        s.fail("do", "пустой список действий");
    }
    for (j, action) in t.actions.iter().enumerate() {
        match action {
            TriggerAction::SetFlag { flag } => {
                if flag.trim().is_empty() {
                    s.fail(&format!("do[{j}].flag"), "пустое имя флага");
                }
            }
        }
    }
}

fn kind_name(kind: ObjectiveKind) -> &'static str {
    match kind {
        ObjectiveKind::Eliminate => "eliminate",
        ObjectiveKind::Collect => "collect",
        ObjectiveKind::Reach => "reach",
    }
}
