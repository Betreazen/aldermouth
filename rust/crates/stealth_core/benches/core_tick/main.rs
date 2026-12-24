//! Замер такта ядра. Запуск — `tools/perf/core_bench.sh`.
//!
//! Сценарии:
//! - `world_tick_empty/N` — такт `World` с N агентами без целей и шумов. С агенты в такте
//!   воспринимают и думают (восприятие и мозг каждый такт), такт был скелетом М14:
//!   рост против базы ожидаем — это цена охраны в ядре без лучей;
//! - `guard_tick/N` — такт восприятия и мозга охраны по сцене, повторяющей прежний путь директора:
//!   датчики обновляет планировщик по `simulation.toml [perception]`, лучи — по уровню сцены;
//! - `guard_tick_all_sensors/N` — то же, но каждый датчик каждый такт: верхняя граница.
//!
//! `criterion` даёт среднее с доверительным интервалом и свои базы (`--save-baseline`). Бюджет
//! задан ещё и 99-м перцентилем такта, поэтому после `criterion` идёт проход хвоста:
//! каждый такт меряется отдельно на одинаковой ленте эпизодов ([`report`]).

mod report;
mod scene;

use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use criterion::{BenchmarkId, Criterion};
use stealth_core::GameTuning;
use stealth_core::config::PerceptionBudget;
use stealth_core::glam::Vec3;
use stealth_core::traversal::{BodyShape, LineChannel, RayHit, SpatialQuery};
use stealth_core::world::{ArchetypeId, ContentId, Pose, RunSeed, TickDelta, World};

use report::{Stats, Summary};
use scene::{Scene, TICK_DT};

/// Активных агентов: демо — до 40, запас под район полной игры — до 80 активных
const AGENT_COUNTS: [usize; 4] = [20, 40, 60, 80];
/// Эпизод: столько тактов сцена живёт до перезапуска — 60 с модельного времени при 60 Гц.
/// Перезапуск идёт вне замера, поэтому длина прогона `criterion` не меняет смесь состояний охраны.
const EPISODE_TICKS: u32 = 3600;
/// Проход хвоста: эпизодов на сценарий и тактов разогрева перед ними.
const TAIL_EPISODES: u32 = 5;
const TAIL_WARMUP_TICKS: u32 = 600;
/// Тактов пустого `World` в одной пачке прохода хвоста: такт короче разрешения таймера.
const WORLD_BATCH: u32 = 64;
/// Запас частоты «всех датчиков»: кредит планировщика упирается в число датчиков каждый такт,
/// и погрешность `f32` не отнимает ни одного обновления.
const ALL_SENSORS_RATE_MARGIN: f32 = 2.0;
/// Архетип агентов пустого `World` из поставляемого `guards.toml`.
const WORLD_ARCHETYPE: &str = "guard";
/// Шаг агентов пустого `World` по оси X, м: позы различны, на такт не влияют.
const WORLD_SPACING: f32 = 2.0;

/// Как обновляются датчики охраны.
#[derive(Clone, Copy)]
enum Sensors {
    /// Поставляемый бюджет: `sensor_update_hz` и потолок обновлений за такт.
    Scheduled,
    /// Каждый датчик каждый такт.
    All,
}

impl Sensors {
    fn group(self) -> &'static str {
        match self {
            Self::Scheduled => "guard_tick",
            Self::All => "guard_tick_all_sensors",
        }
    }

    fn budget(self, tuning: &GameTuning) -> PerceptionBudget {
        match self {
            Self::Scheduled => tuning.simulation.perception.clone(),
            Self::All => PerceptionBudget {
                sensor_update_hz: ALL_SENSORS_RATE_MARGIN / TICK_DT,
                max_sensor_updates_per_tick: u32::MAX,
                max_vision_rays_per_tick: u32::MAX,
                max_hearing_rays_per_tick: u32::MAX,
            },
        }
    }
}

/// Сцена, которая перезапускается каждые [`EPISODE_TICKS`] тактов.
struct EpisodeRunner {
    initial: Scene,
    current: Scene,
    ticks: u32,
}

impl EpisodeRunner {
    fn new(scene: Scene) -> Self {
        Self {
            current: scene.clone(),
            initial: scene,
            ticks: 0,
        }
    }

    /// Один такт; время — только самого такта, без перезапуска эпизода.
    fn tick_timed(&mut self) -> Duration {
        if self.ticks == EPISODE_TICKS {
            self.current = self.initial.clone();
            self.ticks = 0;
        }
        self.ticks += 1;
        let start = Instant::now();
        black_box(&mut self.current).tick();
        start.elapsed()
    }
}

fn main() {
    let tuning = Arc::new(load_tuning());
    let mut c = Criterion::default().configure_from_args();
    bench_world_tick(&mut c, &tuning);
    bench_guard_tick(&mut c, &tuning, Sensors::Scheduled);
    bench_guard_tick(&mut c, &tuning, Sensors::All);
    c.final_summary();
    if is_full_bench_run() {
        report::finish(tail_pass(&tuning));
    }
}

/// Проход хвоста — только в прогоне замера: `cargo test --benches` запускает бинарник без
/// `--bench`, а `--list` и `--test` ничего не меряют. Фильтр сценариев `criterion` хвост не сужает:
/// он всегда проходит все сценарии, чтобы сводка сравнивалась с базой целиком.
fn is_full_bench_run() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    args.iter().any(|a| a == "--bench") && !args.iter().any(|a| a == "--list" || a == "--test")
}

fn load_tuning() -> GameTuning {
    let dir = report::repo_root().join("game/data/tuning");
    GameTuning::load_dir(&dir).unwrap_or_else(|e| {
        panic!(
            "поставляемые настройки {} не загрузились: {e}",
            dir.display()
        )
    })
}

fn world_with(tuning: &Arc<GameTuning>, agents: usize) -> World {
    let mut world = World::new(Arc::clone(tuning), RunSeed(0));
    for k in 0..agents {
        let pose = Pose {
            position: Vec3::X * (k as f32 * WORLD_SPACING),
            forward: Vec3::NEG_Z,
        };
        world
            .spawn_agent(
                ContentId::new(format!("bench_guard_{k}")),
                ArchetypeId::new(WORLD_ARCHETYPE),
                pose,
                Vec::new(),
            )
            .unwrap_or_else(|e| panic!("агент {k}: {e}"));
    }
    world.drain_events();
    world
}

fn tick_delta() -> TickDelta {
    TickDelta::unscaled(f64::from(TICK_DT)).unwrap_or_else(|e| panic!("шаг такта: {e}"))
}

fn bench_world_tick(c: &mut Criterion, tuning: &Arc<GameTuning>) {
    let mut group = c.benchmark_group("world_tick_empty");
    let delta = tick_delta();
    for agents in AGENT_COUNTS {
        let mut world = world_with(tuning, agents);
        group.bench_with_input(BenchmarkId::from_parameter(agents), &agents, |b, _| {
            b.iter(|| black_box(&mut world).tick(black_box(delta), &OpenSpace));
        });
    }
    group.finish();
}

fn bench_guard_tick(c: &mut Criterion, tuning: &Arc<GameTuning>, sensors: Sensors) {
    let mut group = c.benchmark_group(sensors.group());
    for agents in AGENT_COUNTS {
        let scene = Scene::new(Arc::clone(tuning), agents, sensors.budget(tuning));
        let mut runner = EpisodeRunner::new(scene);
        group.bench_with_input(BenchmarkId::from_parameter(agents), &agents, |b, _| {
            b.iter_custom(|iters| (0..iters).map(|_| runner.tick_timed()).sum());
        });
    }
    group.finish();
}

/// Проход хвоста по всем сценариям на одинаковой ленте: разогрев, затем [`TAIL_EPISODES`] эпизодов.
fn tail_pass(tuning: &Arc<GameTuning>) -> Summary {
    let mut summary = Summary::new();
    for agents in AGENT_COUNTS {
        summary.insert(
            format!("world_tick_empty/{agents}"),
            tail_world(tuning, agents),
        );
    }
    for sensors in [Sensors::Scheduled, Sensors::All] {
        for agents in AGENT_COUNTS {
            summary.insert(
                format!("{}/{agents}", sensors.group()),
                tail_guards(tuning, agents, sensors),
            );
        }
    }
    summary
}

fn tail_ticks() -> usize {
    (TAIL_EPISODES * EPISODE_TICKS) as usize
}

/// Пустой такт короче разрешения таймера: меряется пачками по [`WORLD_BATCH`] тактов, в ряд идёт
/// среднее пачки. Поэтому p99 здесь — по пачкам, а не по отдельным тактам.
fn tail_world(tuning: &Arc<GameTuning>, agents: usize) -> Stats {
    let delta = tick_delta();
    let mut world = world_with(tuning, agents);
    for _ in 0..TAIL_WARMUP_TICKS {
        black_box(&mut world).tick(delta, &OpenSpace);
    }
    let times = (0..tail_ticks() / WORLD_BATCH as usize)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..WORLD_BATCH {
                black_box(&mut world).tick(black_box(delta), &OpenSpace);
            }
            start.elapsed() / WORLD_BATCH
        })
        .collect();
    Stats::from_ticks(agents, times, &[], 0)
}

/// Каждый такт охраны меряется отдельно.
fn tail_guards(tuning: &Arc<GameTuning>, agents: usize, sensors: Sensors) -> Stats {
    let scene = Scene::new(Arc::clone(tuning), agents, sensors.budget(tuning));
    let mut runner = EpisodeRunner::new(scene);
    for _ in 0..TAIL_WARMUP_TICKS {
        runner.tick_timed();
    }
    runner.ticks = EPISODE_TICKS; // лента хвоста начинается с нового эпизода
    let ticks = tail_ticks();
    let mut times = Vec::with_capacity(ticks);
    let mut rays = Vec::with_capacity(ticks);
    let mut aware = 0;
    for _ in 0..ticks {
        times.push(runner.tick_timed());
        rays.push(runner.current.rays());
        aware = aware.max(runner.current.aware_guards());
    }
    Stats::from_ticks(agents, times, &rays, aware)
}

/// Пространство без геометрии: лучи восприятия ничем не перекрыты.
struct OpenSpace;

impl SpatialQuery for OpenSpace {
    fn cast_ray(&self, _from: Vec3, _to: Vec3) -> Option<RayHit> {
        None
    }

    fn body_fits(&self, _feet: Vec3, _body: BodyShape) -> bool {
        true
    }

    fn line_blocked(&self, _from: Vec3, _to: Vec3, _channel: LineChannel) -> bool {
        false
    }
}
