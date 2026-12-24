//! Эталонные трассы перемещения (шаг миграции М2, риск).
//!
//! Сборка до миграции: коммит `636958b9b299993aa6ae05c524579e5bb43128bd` (код перемещения из
//! `bdd3a30`). Экспорт игры с него — образец «на ощупь» для сравнения при М15–М16.
//!
//! Каждая трасса — сценарий: лента ввода по тактам → модели ядра (`LocomotionModel`, `traversal`,
//! `ViewFeel`, `LeanSpring`) → упрощённое тело ([`sim`]) → строка состояния на каждый такт. Строки
//! сверяются с файлом `traces/<имя>.trace` с допуском [`TOLERANCE`] по каждому числу. Эталоны
//! записаны на нынешнем коде: перенос перемещения в `World` (М16) не должен их менять.
//!
//! **Числа — из живых настроек.** Трассы читают поставляемые `game/data/tuning/*.toml`. Правка этих
//! файлов — осознанное обновление трасс в том же коммите: `UPDATE_GOLDEN=1 tools/cargo.sh test -p
//! stealth_core golden` и проверка diff эталонов. Замороженной копии настроек нет.
//!
//! Перезаписать эталоны (только при осознанном изменении поведения):
//! `UPDATE_GOLDEN=1 tools/cargo.sh test -p stealth_core golden`.
//!
//! Формат строки: `такт x y z vx vy vz состояние` через пробел, числа — `{:.6}`, позиция — ступни.
//! Состояние — метки через запятую без пробелов; метка `ключ=число` сравнивается как число с
//! допуском. Метки (коды — стабильные коды ядра для Godot):
//! - шаг модели передвижения: `gait` (`Gait::code`), `crouch`, `air`, `jump`, `step`, `phase`
//!   (фаза шага), `parity` (нога, 0/1), `wish` (желаемая скорость), `footstep`, `slide_noise`,
//!   `impact` (скорость удара), `land` (высота падения), `landing_noise`, `fall_damage`
//!   (`FallDamage::code`), `severity`, `exposure`, `snap` (скачок по высоте от ступени);
//! - перемещения: `mantle_start`, `mantle_kind` (`MantleKind::code`), `duration`, `crouch_only`,
//!   `mantle`/`blink` (код типа подъёма или исхода рывка) с `progress`, `blink_start`
//!   (`BlinkOutcome::code`), `crouched`, `blink_arrive`, `blink_none`, `hang`;
//! - камера (`ViewPose`): `cam_x`, `cam_y`, `pitch`, `roll`, `fov`, `eye`, событие ощущений
//!   `feel_event` (`ViewEvent::*_CODE`); выглядывание: `lean`, `lean_offset`, `lean_roll`.

mod scenarios;
mod sim;

use std::fmt;
use std::path::PathBuf;

use glam::Vec3;

/// Допуск сравнения каждого числа трассы.
const TOLERANCE: f32 = 1e-4;

/// Переменная среды: `1` — перезаписать эталоны вместо сравнения.
const UPDATE_VAR: &str = "UPDATE_GOLDEN";

/// Сколько расхождений показывать в сообщении о провале.
const SHOWN_MISMATCHES: usize = 12;

/// Имена числовых полей строки по порядку.
const FIELDS: [&str; 6] = ["x", "y", "z", "vx", "vy", "vz"];

/// Каталог эталонов.
fn traces_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/golden/traces")
}

/// Состояние тела после такта.
#[derive(Debug, Clone, PartialEq)]
struct TraceRow {
    tick: u32,
    /// Ступни.
    pos: Vec3,
    vel: Vec3,
    /// Режим шага, подката, падения или перемещения и события такта (см. шапку модуля).
    state: String,
}

impl TraceRow {
    fn numbers(&self) -> [f32; 6] {
        let (p, v) = (self.pos, self.vel);
        [p.x, p.y, p.z, v.x, v.y, v.z]
    }

    fn to_line(&self) -> String {
        let numbers: Vec<String> = self.numbers().iter().map(|n| format!("{n:.6}")).collect();
        format!("{} {} {}", self.tick, numbers.join(" "), self.state)
    }
}

/// Строка эталона, прочитанная из файла.
#[derive(Debug, Clone, PartialEq)]
struct ExpectedRow {
    tick: u32,
    numbers: [f32; 6],
    state: String,
}

/// Расхождение трассы с эталоном.
#[derive(Debug, Clone, PartialEq)]
struct Mismatch {
    /// Такт; `None` — расхождение не в строке (число строк, формат файла).
    tick: Option<u32>,
    field: String,
    expected: String,
    actual: String,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.tick {
            Some(tick) => write!(f, "такт {tick}, ")?,
            None => write!(f, "трасса, ")?,
        }
        write!(
            f,
            "поле {}: ожидалось {}, получено {}",
            self.field, self.expected, self.actual
        )
    }
}

fn trace_path(name: &str) -> PathBuf {
    traces_dir().join(format!("{name}.trace"))
}

fn update_requested() -> bool {
    std::env::var(UPDATE_VAR).is_ok_and(|v| v == "1")
}

/// Текст файла эталона: строка-шапка и строки трассы.
fn render(name: &str, rows: &[TraceRow]) -> String {
    let mut text = format!("# {name}: такт x y z vx vy vz состояние\n");
    for row in rows {
        text.push_str(&row.to_line());
        text.push('\n');
    }
    text
}

fn parse_line(line: &str) -> Result<ExpectedRow, String> {
    let mut parts = line.split(' ');
    let mut next = |what: &str| parts.next().ok_or_else(|| format!("нет поля {what}"));
    let tick = next("такт")?.parse().map_err(|e| format!("такт: {e}"))?;
    let mut numbers = [0.0; 6];
    for (slot, field) in numbers.iter_mut().zip(FIELDS) {
        *slot = next(field)?.parse().map_err(|e| format!("{field}: {e}"))?;
    }
    let state = next("состояние")?.to_owned();
    if let Some(extra) = parts.next() {
        return Err(format!("лишнее поле после состояния: {extra}"));
    }
    Ok(ExpectedRow {
        tick,
        numbers,
        state,
    })
}

/// Строки эталона без шапки и пустых строк. Ошибка — номер строки файла и причина.
fn parse(text: &str) -> Result<Vec<ExpectedRow>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
        .map(|(i, line)| parse_line(line).map_err(|e| format!("строка {}: {e}", i + 1)))
        .collect()
}

fn mismatch(tick: Option<u32>, field: &str, expected: String, actual: String) -> Mismatch {
    Mismatch {
        tick,
        field: field.to_owned(),
        expected,
        actual,
    }
}

/// Числа совпадают с допуском. NaN не совпадает ни с чем, даже с NaN.
fn within(expected: f32, actual: f32) -> bool {
    (expected - actual).abs() <= TOLERANCE
}

/// Совпадают ли метки состояния: `ключ=число` — с допуском, остальные — точно.
fn tokens_match(expected: &str, actual: &str) -> bool {
    match (expected.split_once('='), actual.split_once('=')) {
        (Some((ek, ev)), Some((ak, av))) if ek == ak => {
            match (ev.parse::<f32>(), av.parse::<f32>()) {
                (Ok(e), Ok(a)) => within(e, a),
                _ => ev == av,
            }
        }
        _ => expected == actual,
    }
}

fn compare_row(expected: &ExpectedRow, row: &TraceRow, out: &mut Vec<Mismatch>) {
    let tick = Some(row.tick);
    if expected.tick != row.tick {
        out.push(mismatch(
            tick,
            "такт",
            expected.tick.to_string(),
            row.tick.to_string(),
        ));
    }
    for ((field, e), a) in FIELDS.iter().zip(expected.numbers).zip(row.numbers()) {
        if !within(e, a) {
            out.push(mismatch(tick, field, format!("{e:.6}"), format!("{a:.6}")));
        }
    }
    let (e_tokens, a_tokens): (Vec<&str>, Vec<&str>) = (
        expected.state.split(',').collect(),
        row.state.split(',').collect(),
    );
    let same = e_tokens.len() == a_tokens.len()
        && e_tokens
            .iter()
            .zip(&a_tokens)
            .all(|(e, a)| tokens_match(e, a));
    if !same {
        out.push(mismatch(
            tick,
            "состояние",
            expected.state.clone(),
            row.state.clone(),
        ));
    }
}

/// Все расхождения трассы `rows` с текстом эталона `expected_text`.
fn compare(expected_text: &str, rows: &[TraceRow]) -> Vec<Mismatch> {
    let expected = match parse(expected_text) {
        Ok(expected) => expected,
        Err(e) => return vec![mismatch(None, "формат", "строки трассы".into(), e)],
    };
    let mut out = Vec::new();
    if expected.len() != rows.len() {
        out.push(mismatch(
            None,
            "число строк",
            expected.len().to_string(),
            rows.len().to_string(),
        ));
    }
    for (e, row) in expected.iter().zip(rows) {
        compare_row(e, row, &mut out);
    }
    out
}

/// Расхождения трассы с файлом-эталоном `traces/<name>.trace`.
fn compare_with_file(name: &str, rows: &[TraceRow]) -> Vec<Mismatch> {
    let path = trace_path(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "нет эталона {} ({e}); записать: {UPDATE_VAR}=1 tools/cargo.sh test -p stealth_core golden",
            path.display()
        )
    });
    compare(&text, rows)
}

/// Сверяет трассу с эталоном и падает при расхождении. При `UPDATE_GOLDEN=1` перезаписывает эталон.
fn assert_trace(name: &str, rows: &[TraceRow]) {
    if update_requested() {
        let path = trace_path(name);
        std::fs::write(&path, render(name, rows))
            .unwrap_or_else(|e| panic!("не записан эталон {}: {e}", path.display()));
        eprintln!("эталон перезаписан: {name}");
        return;
    }
    let mismatches = compare_with_file(name, rows);
    if mismatches.is_empty() {
        return;
    }
    let shown: Vec<String> = mismatches
        .iter()
        .take(SHOWN_MISMATCHES)
        .map(|m| format!("  {m}"))
        .collect();
    panic!(
        "трасса `{name}` разошлась с эталоном ({} расхождений):\n{}",
        mismatches.len(),
        shown.join("\n")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(tick: u32, x: f32, state: &str) -> TraceRow {
        TraceRow {
            tick,
            pos: Vec3::new(x, 0.0, 0.0),
            vel: Vec3::ZERO,
            state: state.to_owned(),
        }
    }

    #[test]
    fn rendered_trace_matches_itself() {
        let rows = [
            row(0, 1.0, "gait=0,exposure=1.000000"),
            row(1, -0.5, "hang"),
        ];
        assert!(compare(&render("self", &rows), &rows).is_empty());
    }

    #[test]
    fn compare_reports_tick_field_expected_and_actual() {
        let rows = [row(0, 1.0, "gait=1,footstep=8.000000")];
        let text = render("x", &rows);
        let shifted = [row(0, 1.001, "gait=1,footstep=8.00005")];
        let found = compare(&text, &shifted);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(
            found[0].to_string(),
            "такт 0, поле x: ожидалось 1.000000, получено 1.001000"
        );
        let other_state = [row(0, 1.0, "gait=2,footstep=8.000000")];
        assert_eq!(compare(&text, &other_state)[0].field, "состояние");
        let longer = [rows[0].clone(), row(1, 0.0, "hang")];
        assert_eq!(compare(&text, &longer)[0].field, "число строк");
    }

    /// NaN в трассе — всегда расхождение: и в числах строки, и в метках состояния.
    #[test]
    fn nan_never_matches() {
        let rows = [row(0, 1.0, "gait=0,wish=0.000000")];
        let text = render("nan", &rows);
        let nan_pos = [row(0, f32::NAN, "gait=0,wish=0.000000")];
        let found = compare(&text, &nan_pos);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].field, "x");
        let nan_token = [row(0, 1.0, "gait=0,wish=NaN")];
        assert_eq!(compare(&text, &nan_token)[0].field, "состояние");
        let nan_both = [row(0, f32::NAN, "gait=0,wish=0.000000")];
        assert!(!compare(&render("nan", &nan_both), &nan_both).is_empty());
    }

    #[test]
    fn extra_field_after_state_is_a_format_error() {
        let text = "0 0 0 0 0 0 0 gait=0 extra\n";
        let found = compare(text, &[row(0, 0.0, "gait=0")]);
        assert_eq!(found[0].field, "формат", "{found:?}");
    }
}
