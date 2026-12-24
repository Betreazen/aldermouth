//! Сводка прогона, сравнение с базой и доля бюджета.
//!
//! Вердикт к базе — по среднему `criterion` (`<target>/criterion/<сценарий>/new/estimates.json`):
//! оно устойчиво к помехам. Проход хвоста (среднее, p99) на занятом ПК уезжает на десятки процентов
//! при том же коде (A/A), поэтому он — справка без вердикта.
//!
//! Переменные окружения (их ставит `tools/perf/core_bench.sh`):
//! - `PERF_BASE` — файл базы для сравнения; пусто — без сравнения;
//! - `PERF_SAVE` — куда ещё записать сводку (новая база или первый прогон A/A);
//! - `PERF_MACHINE` — бюджет какой машины из `tools/perf/budgets.toml`: `dev_pc` (по умолчанию)
//!   или `weak`.
//!
//! Сводка всегда пишется в `<target>/perf/core_tick.json` (`<target>` — `CARGO_TARGET_DIR` или
//! `rust/target`). Это справка, а не проверка: код выхода
//! от превышения не меняется (бенчмарки сборку не валят).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const DEFAULT_MACHINE: &str = "dev_pc";
const NANOS_PER_MICRO: f64 = 1_000.0;
const MICROS_PER_MILLI: f64 = 1_000.0;
const PERCENT: f64 = 100.0;
const PERCENT_USIZE: usize = 100;
/// 99-й перцентиль — второе число бюджета такта.
const TAIL_PERCENTILE: usize = 99;
/// Бюджет такта относится к такту, как в игре; пустой `World` и «все датчики» — справка.
const BUDGETED_GROUP: &str = "guard_tick/";

/// Числа одного сценария; время — в микросекундах.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stats {
    pub agents: usize,
    pub ticks: usize,
    pub mean_us: f64,
    pub p50_us: f64,
    pub p99_us: f64,
    pub max_us: f64,
    pub rays_mean: f64,
    pub rays_max: u32,
    /// Больше всего неспокойных охранников за проход: сцена действительно будит восприятие.
    pub aware_guards_max: usize,
    /// Среднее такта по `criterion`, мкс. Нет в сводке, если `criterion` сценарий не мерил.
    #[serde(default)]
    pub criterion_mean_us: Option<f64>,
}

impl Stats {
    pub fn from_ticks(agents: usize, mut times: Vec<Duration>, rays: &[u32], aware: usize) -> Self {
        times.sort_unstable();
        let micros = |d: Duration| d.as_nanos() as f64 / NANOS_PER_MICRO;
        let total: f64 = times.iter().copied().map(micros).sum();
        let ticks = times.len();
        let rays_total: u64 = rays.iter().map(|&r| u64::from(r)).sum();
        Self {
            agents,
            ticks,
            mean_us: total / ticks.max(1) as f64,
            p50_us: percentile(&times, 50).map_or(0.0, micros),
            p99_us: percentile(&times, TAIL_PERCENTILE).map_or(0.0, micros),
            max_us: times.last().copied().map_or(0.0, micros),
            rays_mean: rays_total as f64 / rays.len().max(1) as f64,
            rays_max: rays.iter().copied().max().unwrap_or(0),
            aware_guards_max: aware,
            criterion_mean_us: None,
        }
    }
}

/// Перцентиль по ближайшему рангу из отсортированного ряда.
fn percentile(sorted: &[Duration], percent: usize) -> Option<Duration> {
    let rank = (sorted.len() * percent).div_ceil(PERCENT_USIZE);
    sorted.get(rank.max(1) - 1).copied()
}

/// Сводка прогона: где мерили и числа по сценариям.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Summary {
    pub host: String,
    pub scenarios: BTreeMap<String, Stats>,
}

impl Summary {
    pub fn new() -> Self {
        Self {
            host: host_name(),
            scenarios: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, id: String, stats: Stats) {
        self.scenarios.insert(id, stats);
    }
}

#[derive(Debug, Deserialize)]
struct Budgets {
    regression: Regression,
    core_tick: BTreeMap<String, Vec<TickBudget>>,
}

#[derive(Debug, Deserialize)]
struct Regression {
    noise_pct: f64,
}

#[derive(Debug, Deserialize)]
struct TickBudget {
    agents: usize,
    mean_ms: f64,
    p99_ms: f64,
}

/// Добавляет средние `criterion`, пишет сводку и печатает сравнение с базой и бюджетом.
pub fn finish(mut summary: Summary) {
    let target = target_dir();
    for (id, stats) in &mut summary.scenarios {
        stats.criterion_mean_us = criterion_mean_us(&target, id);
    }
    let summary = &summary;
    save(summary, &target.join("perf/core_tick.json"));
    if let Some(path) = env_path("PERF_SAVE") {
        save(summary, &path);
    }
    let root = repo_root();
    let budgets = load_budgets(&root.join("tools/perf/budgets.toml"));
    let base = env_path("PERF_BASE").and_then(|p| load_summary(&p));
    let machine = std::env::var("PERF_MACHINE").unwrap_or_else(|_| DEFAULT_MACHINE.to_owned());
    print_table(summary, base.as_ref(), budgets.as_ref(), &machine);
}

/// Каталог сборки: `CARGO_TARGET_DIR` или `rust/target` — там же пишет `criterion`.
fn target_dir() -> PathBuf {
    env_path("CARGO_TARGET_DIR").unwrap_or_else(|| repo_root().join("rust/target"))
}

/// Среднее последнего прогона `criterion` для сценария, мкс.
fn criterion_mean_us(target: &Path, id: &str) -> Option<f64> {
    let path = target.join("criterion").join(id).join("new/estimates.json");
    let text = std::fs::read_to_string(&path).ok()?;
    let estimates: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| eprintln!("{} не прочитан: {e}", path.display()))
        .ok()?;
    let nanos = estimates.get("mean")?.get("point_estimate")?.as_f64()?;
    Some(nanos / NANOS_PER_MICRO)
}

/// Корень репозитория: крейт лежит в `rust/crates/stealth_core`.
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Имя машины: на Windows — `COMPUTERNAME`; на Linux `HOSTNAME` часто не экспортирован, тогда
/// `/etc/hostname`.
fn host_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn save(summary: &Summary, path: &Path) {
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .map_err(|e| e.to_string())
        .and_then(|()| serde_json::to_string_pretty(summary).map_err(|e| e.to_string()))
        .and_then(|text| std::fs::write(path, text + "\n").map_err(|e| e.to_string()));
    match written {
        Ok(()) => println!("сводка: {}", path.display()),
        Err(e) => eprintln!("сводка не записана в {}: {e}", path.display()),
    }
}

fn load_summary(path: &Path) -> Option<Summary> {
    if !path.exists() {
        println!("базы {} нет — без сравнения", path.display());
        return None;
    }
    let parsed = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()));
    parsed
        .map_err(|e| eprintln!("база {} не прочитана: {e} — сравнения нет", path.display()))
        .ok()
}

fn load_budgets(path: &Path) -> Option<Budgets> {
    let parsed = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| toml::from_str(&text).map_err(|e| e.to_string()));
    parsed
        .map_err(|e| eprintln!("бюджеты {} не прочитаны: {e} — без бюджета", path.display()))
        .ok()
}

fn print_table(
    summary: &Summary,
    base: Option<&Summary>,
    budgets: Option<&Budgets>,
    machine: &str,
) {
    let noise = budgets.map(|b| b.regression.noise_pct);
    let limits = budgets.and_then(|b| b.core_tick.get(machine));
    if budgets.is_some() && limits.is_none() {
        eprintln!("в budgets.toml нет [[core_tick.{machine}]] — без бюджета");
    }
    println!();
    println!(
        "такт ядра, мкс; база: {}; бюджет: {machine}; шум: {}",
        base.map_or("нет".to_owned(), |b| b.host.clone()),
        noise.map_or("—".to_owned(), |n| format!("±{n}%"))
    );
    println!(
        "к базе — по среднему criterion; хвост (p99) — справка без вердикта; доля бюджета — \
         часть такта до М15 (без памяти, отряда, света, лучей Godot и вызовов gdext)"
    );
    println!(
        "{:<28} {:>9} {:>8} {:<10} {:>9} {:>9} {:>9} {:>8} {:>8}  доля бюджета ср/p99",
        "сценарий", "criterion", "Δ %", "к базе", "хвост ср", "p99", "макс", "Δp99 %", "лучи ср"
    );
    for (id, s) in &summary.scenarios {
        let old = base.and_then(|b| b.scenarios.get(id));
        let d_mean = old.and_then(|o| relative_change(s.criterion_mean_us?, o.criterion_mean_us?));
        let d_p99 = old.and_then(|o| relative_change(s.p99_us, o.p99_us));
        let limit = limits
            .filter(|_| id.starts_with(BUDGETED_GROUP))
            .and_then(|l| budget_for(l, s.agents));
        println!(
            "{:<28} {:>9} {:>8} {:<10} {:>9.3} {:>9.3} {:>9.3} {:>8} {:>8.1}  {}",
            id,
            s.criterion_mean_us
                .map_or("—".to_owned(), |m| format!("{m:.3}")),
            signed(d_mean),
            regression_verdict(d_mean, noise),
            s.mean_us,
            s.p99_us,
            s.max_us,
            signed(d_p99),
            s.rays_mean,
            budget_share(s, limit),
        );
    }
}

/// Изменение к старому значению, %. Нулевое старое — сравнения нет.
fn relative_change(new: f64, old: f64) -> Option<f64> {
    (old > 0.0).then(|| (new - old) / old * PERCENT)
}

fn signed(value: Option<f64>) -> String {
    value.map_or("—".to_owned(), |d| format!("{d:+.1}"))
}

/// Бюджет сценария с `agents` агентами: первый по возрастанию, у которого `agents` не меньше.
fn budget_for(limits: &[TickBudget], agents: usize) -> Option<&TickBudget> {
    limits
        .iter()
        .filter(|l| l.agents >= agents)
        .min_by_key(|l| l.agents)
}

fn regression_verdict(delta_mean: Option<f64>, noise: Option<f64>) -> &'static str {
    match (delta_mean, noise) {
        (Some(d), Some(n)) if d > n => "медленнее",
        (Some(d), Some(n)) if d < -n => "быстрее",
        (Some(_), Some(_)) => "в шуме",
        _ => "—",
    }
}

/// Доля строки бюджета, которую занимает измеренная часть такта: среднее (по `criterion`,
/// без него — по хвосту) и p99 хвоста. Строка бюджета — такт мира целиком, поэтому это не вердикт.
fn budget_share(s: &Stats, limit: Option<&TickBudget>) -> String {
    let Some(l) = limit else {
        return "—".to_owned();
    };
    let mean = s.criterion_mean_us.unwrap_or(s.mean_us);
    let share = |value_us: f64, limit_ms: f64| value_us / (limit_ms * MICROS_PER_MILLI) * PERCENT;
    format!(
        "{:.2}% / {:.2}%",
        share(mean, l.mean_ms),
        share(s.p99_us, l.p99_ms)
    )
}
