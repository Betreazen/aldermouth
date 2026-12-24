//! `challenges/<id>.toml`: название, старт в границах уровня, области, цели и
//! триггеры — как у миссии (`mission::goals`), время, слагаемые счёта, условия провала. Совпадение
//! id с именем файла проверяет загрузчик.

use super::at;
use super::geometry::aabb;
use super::index::Index;
use super::mission::{EXTRACTION_AREA, goals};
use super::points::{heading, in_bounds};
use crate::config::{Scope, Validator};
use crate::level::schema::{
    CHALLENGES_DIR, ChallengeFile, FailWhen, ObjectiveKind, RawLevel, TriggerOn,
};

/// Время испытания не короче одного такта физики игры (60 Гц, `physics/common/physics_ticks_per_second`
/// по умолчанию): короче — оно кончилось бы в первом же такте. Граница проверки данных, не число игры.
const MIN_TIME_S: f64 = 1.0 / 60.0;
/// Время испытания не длиннее суток: дольше — опечатка в данных.
const MAX_TIME_S: f64 = 86_400.0;
/// Потолок `base` и `k` по модулю: счёт `base + Σ k·метрика` при таких числах остаётся конечным и
/// читаемым в строке итога.
const MAX_SCORE_NUMBER: f64 = 1.0e6;

pub(super) fn check(raw: &RawLevel, ix: &Index<'_>, v: &mut Validator) {
    for c in &raw.challenges {
        let file = format!("{CHALLENGES_DIR}/{}.toml", c.id);
        header(&file, c, raw, v);
        let areas = areas(&file, c, v);
        goals(&file, &c.objectives, &c.triggers, ix, &areas, v);
        unique_objectives(&file, c, v);
        guards(&file, c, ix, v);
        rules(&mut v.scope(&file), c);
    }
}

fn header(file: &str, c: &ChallengeFile, raw: &RawLevel, v: &mut Validator) {
    let mut s = v.scope(file);
    if c.title.trim().is_empty() {
        s.fail("title", "пустой ключ названия испытания");
    }
    if let Some(start) = &c.start {
        in_bounds(&mut s, "start.position", start.position, &raw.level.bounds);
        heading(&mut s, "start.facing", start.facing);
    }
}

/// Области: id не пустой, не повторяется и не `extraction`, `min < max`. Возвращает известные цели
/// `reach` области: `extraction` и свои.
fn areas<'a>(file: &str, c: &'a ChallengeFile, v: &mut Validator) -> Vec<&'a str> {
    let mut known = vec![EXTRACTION_AREA];
    for (i, area) in c.areas.iter().enumerate() {
        let mut s = v.scope(&at(file, "areas", i, &area.id));
        let id = area.id.as_str();
        if id.trim().is_empty() {
            s.fail("id", "пустой id области");
        } else if id == EXTRACTION_AREA {
            s.fail("id", "имя «extraction» занято коробкой level.toml");
        } else if known.contains(&id) {
            s.fail("id", format!("повтор области «{id}»"));
        } else {
            known.push(id);
        }
        aabb(&mut s, ("min", area.min), ("max", area.max));
    }
    known
}

/// Id целей испытания не повторяются (у `mission.toml` это делает `index`).
fn unique_objectives(file: &str, c: &ChallengeFile, v: &mut Validator) {
    for (i, o) in c.objectives.iter().enumerate() {
        if c.objectives[..i].iter().any(|p| p.id == o.id) {
            v.scope(&at(file, "objectives", i, &o.id))
                .fail("id", format!("повтор цели «{}»", o.id));
        }
    }
}

/// Время, счёт и условия провала.
fn rules(s: &mut Scope<'_>, c: &ChallengeFile) {
    let time = c.limits.time_s;
    if !(MIN_TIME_S..=MAX_TIME_S).contains(&time) {
        s.fail(
            "limits.time_s",
            format!("время должно быть от одного такта ({MIN_TIME_S:.4} с) до {MAX_TIME_S} с, сейчас {time}"),
        );
    }
    score_number(s, "score.base", c.score.base);
    for (i, term) in c.score.terms.iter().enumerate() {
        score_number(s, &format!("score.terms[{i}].k"), term.k);
        if c.score.terms[..i].iter().any(|t| t.metric == term.metric) {
            let name = term.metric.key();
            s.fail(
                &format!("score.terms[{i}]"),
                format!("повтор метрики «{name}»"),
            );
        }
    }
    for (i, when) in c.fail.iter().enumerate() {
        if c.fail[..i].contains(when) {
            s.fail(&format!("fail[{i}]"), "повтор условия провала");
        }
        if let FailWhen::LandedLow { above_start } = *when
            && !(above_start.is_finite() && above_start >= 0.0)
        {
            s.fail(
                &format!("fail[{i}].above_start"),
                format!(
                    "высота над стартом должна быть конечной и не меньше 0, сейчас {above_start}"
                ),
            );
        }
    }
}

/// Число формулы счёта конечно и не больше [`MAX_SCORE_NUMBER`] по модулю.
fn score_number(s: &mut Scope<'_>, field: &str, value: f64) {
    if !(value.is_finite() && value.abs() <= MAX_SCORE_NUMBER) {
        s.fail(
            field,
            format!("число должно быть конечным и не больше {MAX_SCORE_NUMBER:e} по модулю, сейчас {value}"),
        );
    }
}

/// Охрана испытания: каждый id — охранник `placement.toml`, без повторов; цель «устранить» и
/// охранник триггера — в списке, иначе цель не исполнима, а триггер не сработает.
fn guards(file: &str, c: &ChallengeFile, ix: &Index<'_>, v: &mut Validator) {
    let Some(active) = &c.guards else {
        return;
    };
    let mut s = v.scope(file);
    for (i, id) in active.iter().enumerate() {
        let field = format!("guards[{i}]");
        if !ix.guards.contains_key(id.as_str()) {
            s.fail(&field, format!("нет охранника «{id}» в placement.toml"));
        } else if active[..i].contains(id) {
            s.fail(&field, format!("повтор охранника «{id}»"));
        }
    }
    let inactive = |id: &str| !active.iter().any(|a| a == id);
    for (i, o) in c.objectives.iter().enumerate() {
        if let (ObjectiveKind::Eliminate, Some(target)) = (o.kind, &o.target)
            && ix.guards.contains_key(target.as_str())
            && inactive(target)
        {
            v.scope(&at(file, "objectives", i, &o.id)).fail(
                "target",
                format!("цель «{target}» не в охране испытания (guards)"),
            );
        }
    }
    for (i, t) in c.triggers.iter().enumerate() {
        let TriggerOn::AgentDown { id } = &t.on;
        if ix.guards.contains_key(id.as_str()) && inactive(id) {
            v.scope(&format!("{file}: triggers[{i}]")).fail(
                "on.id",
                format!("охранник «{id}» не в охране испытания (guards)"),
            );
        }
    }
}
