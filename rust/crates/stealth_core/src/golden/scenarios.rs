//! Сценарии эталонных трасс: передвижение, ступени, падения, подкат, забирание, телепорт, вис,
//! выглядывание.
//!
//! Взгляд во всех сценариях — вперёд (−Z), старт — на полу. Числа берутся из поставляемых настроек.

use std::collections::BTreeSet;

use glam::Vec3;

use super::sim::{Controls, Scenario, run_trace};
use super::{TraceRow, assert_trace, compare_with_file, traces_dir, update_requested};
use crate::moves::TraverseClock;
use crate::test_support::{BoxWorld, tuning};

/// Все эталоны. Новый сценарий без записи здесь падает; файл без записи — сирота.
const TRACES: &[&str] = &[
    "rest",
    "walk_accel",
    "run_accel",
    "slow_walk",
    "crouch_walk",
    "run_to_walk_limit",
    "strafe_penalty",
    "backpedal_penalty",
    "jump_flat",
    "coyote_and_buffer",
    "step_up_0_3",
    "step_down_0_3",
    "cliff_2m",
    "fall_8m",
    "fall_12m",
    "fall_17m",
    "landing_noise_3m",
    "slide_flat",
    "slide_slope_20",
    "mantle_low_1_2",
    "mantle_mid_1_6",
    "mantle_high_2_0",
    "mantle_press_1_99",
    "mantle_press_2_01",
    "vault_at_run_1_0",
    "low_opening_crouch",
    "blink_roof_4m",
    "blink_too_high_7m",
    "blink_hang_6_5m",
    "blink_hang_edge_6_85",
    "blink_no_hang_edge_6_95",
    "hang_crouch_release",
    "hang_under_blocked_edge",
    "lean_spring",
];

fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
}

/// Площадка высотой `height` под стартом; край — на z = −1, дальше по −Z пол на высоте 0.
fn platform(height: f32) -> BoxWorld {
    ground().with_box(Vec3::new(-5.0, 0.0, -1.0), Vec3::new(5.0, height, 5.0))
}

/// Ящик высотой `height` и глубиной `depth`, передняя грань на z = −0,6.
fn crate_box(height: f32, depth: f32) -> BoxWorld {
    ground().with_box(
        Vec3::new(-1.0, 0.0, -0.6 - depth),
        Vec3::new(1.0, height, -0.6),
    )
}

/// Ход вперёд (−Z).
fn forward() -> Controls {
    Controls::toward(Vec3::NEG_Z)
}

fn idle() -> Controls {
    Controls::default()
}

fn scenario(
    world: BoxWorld,
    start: Vec3,
    seconds: f32,
    input: impl Fn(u32) -> Controls + 'static,
) -> Scenario {
    Scenario::new(tuning(), world, start, seconds, input)
}

/// Сверяет строки с эталоном `name`, который обязан быть в [`TRACES`].
fn check_rows(name: &str, rows: &[TraceRow]) {
    assert!(TRACES.contains(&name), "эталона `{name}` нет в TRACES");
    assert_trace(name, rows);
}

/// Прогоняет сценарий и сверяет с эталоном `name`.
fn check(name: &str, scenario: &Scenario) {
    check_rows(name, &run_trace(name, scenario));
}

/// Первый такт не раньше `from`, в состоянии которого есть метка, начинающаяся с `prefix`.
fn first_tick_with(rows: &[TraceRow], from: u32, prefix: &str) -> u32 {
    rows.iter()
        .filter(|r| r.tick >= from)
        .find(|r| r.state.split(',').any(|t| t.starts_with(prefix)))
        .map(|r| r.tick)
        .unwrap_or_else(|| panic!("нет такта с меткой {prefix} начиная с {from}"))
}

/// Ящик для забирания: ход к нему с z = 2, нажатие прыжка на такте `MANTLE_JUMP_AT` у грани и
/// удержание `MANTLE_JUMP_HOLD` тактов (как держит кнопку игрок: край ловится и в полёте).
const MANTLE_JUMP_AT: u32 = 30;
const MANTLE_JUMP_HOLD: u32 = 10;

fn approach_and_jump(tick: u32) -> Controls {
    Controls {
        jump_pressed: tick == MANTLE_JUMP_AT,
        jump_held: (MANTLE_JUMP_AT..=MANTLE_JUMP_AT + MANTLE_JUMP_HOLD).contains(&tick),
        ..forward()
    }
}

/// Прицел из глаз стоящего в начале координат игрока в точку `target`.
fn aim_from_origin(target: Vec3) -> Vec3 {
    let eye = Vec3::Y * tuning().player.body.stand_eye_height;
    (target - eye).normalize()
}

/// Крыша высотой `height`: передняя стена на z = −5.
fn roof(height: f32) -> BoxWorld {
    ground().with_box(Vec3::new(-5.0, 0.0, -10.0), Vec3::new(5.0, height, -5.0))
}

const BLINK_AT: u32 = 10;

/// Рывок на такте `BLINK_AT` с прицелом в стену на 0,5 м ниже края крыши высотой `edge`.
fn blink_below_edge(edge: f32) -> impl Fn(u32) -> Controls {
    let aim = aim_from_origin(Vec3::new(0.0, edge - 0.5, -5.0));
    move |tick| Controls {
        blink_aim: (tick == BLINK_AT).then_some(aim),
        ..idle()
    }
}

/// Рывок к крыше высотой `edge`, затем на такте `at` ввод `then`.
fn blink_then(edge: f32, at: u32, then: Controls) -> impl Fn(u32) -> Controls {
    let blink = blink_below_edge(edge);
    move |tick| if tick == at { then } else { blink(tick) }
}

// --- Каркас --------------------------------------------------------------------------------------

/// Покой: нулевой ввод 60 тактов.
#[test]
fn rest() {
    check("rest", &scenario(ground(), Vec3::ZERO, 1.0, |_| idle()));
}

/// Каждый файл в `traces/` — эталон из [`TRACES`], и у каждого эталона есть файл.
#[test]
fn every_trace_file_has_a_scenario() {
    if update_requested() {
        return; // эталоны сейчас перезаписываются
    }
    let files: BTreeSet<String> = std::fs::read_dir(traces_dir())
        .expect("каталог эталонов")
        .map(|entry| entry.expect("запись каталога").path())
        .filter(|path| path.extension().is_some_and(|e| e == "trace"))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .collect();
    let known: BTreeSet<String> = TRACES.iter().map(|n| (*n).to_owned()).collect();
    assert_eq!(files, known, "файлы эталонов и список TRACES расходятся");
}

/// Трасса ловит изменение: ход быстрее на 0,1 м/с (в памяти, без правки TOML) — сравнение с
/// эталоном `walk_accel` не проходит, а расхождение называет такт, поле, «ожидалось» и «получено».
#[test]
fn golden_detects_change() {
    if update_requested() {
        return; // эталоны сейчас перезаписываются: сравнивать не с чем
    }
    let mut changed = tuning();
    changed.player.locomotion.walk_speed += 0.1;
    let rows = run_trace(
        "walk_accel",
        &Scenario::new(changed, ground(), Vec3::ZERO, 2.0, |_| forward()),
    );
    let mismatches = compare_with_file("walk_accel", &rows);
    assert!(
        !mismatches.is_empty(),
        "изменение скорости хода не замечено"
    );
    let first = mismatches[0].to_string();
    assert!(mismatches[0].tick.is_some(), "{first}");
    for part in ["такт", "поле", "ожидалось", "получено"] {
        assert!(first.contains(part), "в сообщении нет «{part}»: {first}");
    }
    // А без изменения та же трасса с эталоном совпадает.
    let same = run_trace(
        "walk_accel",
        &scenario(ground(), Vec3::ZERO, 2.0, |_| forward()),
    );
    assert_eq!(compare_with_file("walk_accel", &same), Vec::new());
}

// --- Передвижение --------------------------------------------------------------------------------

#[test]
fn walk_accel() {
    check(
        "walk_accel",
        &scenario(ground(), Vec3::ZERO, 2.0, |_| forward()),
    );
}

#[test]
fn run_accel() {
    check(
        "run_accel",
        &scenario(ground(), Vec3::ZERO, 2.0, |_| forward().run()),
    );
}

#[test]
fn slow_walk() {
    check(
        "slow_walk",
        &scenario(ground(), Vec3::ZERO, 2.0, |_| forward().slow()),
    );
}

#[test]
fn crouch_walk() {
    check(
        "crouch_walk",
        &scenario(ground(), Vec3::ZERO, 2.0, |_| forward().crouch()),
    );
}

/// Рывок 1 с, затем рывок отпущен: предел скорости снижается плавно.
#[test]
fn run_to_walk_limit() {
    let input = |tick: u32| {
        if tick < 60 {
            forward().run()
        } else {
            forward()
        }
    };
    check(
        "run_to_walk_limit",
        &scenario(ground(), Vec3::ZERO, 2.0, input),
    );
}

/// Ход 1 с, затем рывок 1 с в направлении `wish` при взгляде вперёд.
fn penalty(wish: Vec3) -> Scenario {
    let input = move |tick: u32| {
        let c = Controls::toward(wish);
        if tick < 60 { c } else { c.run() }
    };
    scenario(ground(), Vec3::ZERO, 2.0, input)
}

/// Вбок (90° от взгляда).
#[test]
fn strafe_penalty() {
    check("strafe_penalty", &penalty(Vec3::X));
}

/// Назад (180° от взгляда).
#[test]
fn backpedal_penalty() {
    check("backpedal_penalty", &penalty(Vec3::Z));
}

/// Прыжок на месте, затем прыжок с хода.
#[test]
fn jump_flat() {
    let input = |tick: u32| match tick {
        5 => idle().jump(),
        0..80 => idle(),
        110 => forward().jump(),
        _ => forward(),
    };
    check("jump_flat", &scenario(ground(), Vec3::ZERO, 3.0, input));
}

/// Сход с края площадки 1 м и прыжок через 3 такта (время койота); нажатие прыжка за 3 такта до
/// приземления (буфер). Такты нажатий находятся предварительными прогонами того же сценария.
#[test]
fn coyote_and_buffer() {
    let run = |presses: Vec<u32>| {
        let input = move |tick: u32| {
            if presses.contains(&tick) {
                forward().jump()
            } else {
                forward()
            }
        };
        let s = scenario(platform(1.0), Vec3::new(0.0, 1.0, 0.0), 2.0, input);
        run_trace("coyote_and_buffer", &s)
    };
    let left = first_tick_with(&run(Vec::new()), 0, "air");
    let coyote = left + 3;
    let landed = first_tick_with(&run(vec![coyote]), coyote + 1, "land=");
    check_rows("coyote_and_buffer", &run(vec![coyote, landed - 3]));
}

// --- Ступени и падения ---------------------------------------------------------------------------

/// Ступень 0,3 м вверх: `plan_step_up` до сдвига, скачок по высоте — в `snap`.
#[test]
fn step_up_0_3() {
    let world = ground().with_box(Vec3::new(-5.0, 0.0, -10.0), Vec3::new(5.0, 0.3, -1.0));
    check(
        "step_up_0_3",
        &scenario(world, Vec3::new(0.0, 0.0, 1.0), 1.5, |_| forward()),
    );
}

/// Сход с площадки `height` на ходу.
fn walk_off(height: f32, seconds: f32) -> Scenario {
    scenario(
        platform(height),
        Vec3::new(0.0, height, 0.0),
        seconds,
        |_| forward(),
    )
}

/// Ступенька 0,3 м вниз: `plan_step_down` после сдвига ставит тело на нижний пол.
#[test]
fn step_down_0_3() {
    check("step_down_0_3", &walk_off(0.3, 1.5));
}

/// Обрыв 2 м: `plan_step_down` отказывает (глубже `snap_down`), тело падает.
#[test]
fn cliff_2m() {
    check("cliff_2m", &walk_off(2.0, 1.5));
}

#[test]
fn fall_8m() {
    check("fall_8m", &walk_off(8.0, 2.5));
}

#[test]
fn fall_12m() {
    check("fall_12m", &walk_off(12.0, 2.5));
}

#[test]
fn fall_17m() {
    check("fall_17m", &walk_off(17.0, 2.5));
}

/// Приземление с 3 м: шум.
#[test]
fn landing_noise_3m() {
    check("landing_noise_3m", &walk_off(3.0, 2.0));
}

// --- Подкат --------------------------------------------------------------------------------------

/// Рывок 0,8 с, затем присед на бегу — подкат до конца.
fn slide_input(tick: u32) -> Controls {
    if tick < 48 {
        forward().run()
    } else {
        forward().run().crouch()
    }
}

#[test]
fn slide_flat() {
    check(
        "slide_flat",
        &scenario(ground(), Vec3::ZERO, 3.0, slide_input),
    );
}

/// Подкат вниз по склону 20° (склон задан нормалью пола; спуск вниз по −Z).
#[test]
fn slide_slope_20() {
    let (sin, cos) = 20.0_f32.to_radians().sin_cos();
    let s = scenario(ground(), Vec3::ZERO, 3.0, slide_input)
        .with_floor_normal(Vec3::new(0.0, cos, -sin));
    check("slide_slope_20", &s);
}

// --- Забирание -----------------------------------------------------------------------------------

/// Подъём на ящик высотой `height`: ход к грани и прыжок, затем ход по ящику.
fn mantle_onto(height: f32) -> Scenario {
    scenario(
        crate_box(height, 6.0),
        Vec3::new(0.0, 0.0, 2.0),
        1.5,
        approach_and_jump,
    )
}

#[test]
fn mantle_low_1_2() {
    check("mantle_low_1_2", &mantle_onto(1.2));
}

#[test]
fn mantle_mid_1_6() {
    check("mantle_mid_1_6", &mantle_onto(1.6));
}

/// Шаг физики Godot: `delta` в `_physics_process` — `1/60` в `f64`; в часы пути он идёт без
/// приведения (`traverse_state.gd`: `_clock.advance(delta)`).
const GODOT_PHYSICS_DELTA: f64 = 1.0 / 60.0;

/// Сколько кадров длится путь `duration` секунд в игре: часы [`TraverseClock`] с шагом Godot.
fn game_traverse_frames(duration: f32) -> usize {
    let mut clock = TraverseClock::new(duration);
    (1..)
        .find(|_| {
            clock.advance(GODOT_PHYSICS_DELTA);
            clock.finished()
        })
        .expect("путь конечной длительности кончается")
}

/// Прогон считает время пути как игра: низкий и средний подъём (0,2 и 0,3 с) длятся в
/// прогоне столько же кадров, сколько в часах игры, — 13 и 19. На шаге `f32(1/60)` прогон кончал
/// их на кадр раньше (12 и 18): `f32(1/60)` чуть больше `1/60`.
#[test]
fn mantle_frames_match_game_clock() {
    let mantle = tuning().abilities.mantle;
    for (height, duration, frames) in [
        (1.2, mantle.low_duration, 13),
        (1.6, mantle.mid_duration, 19),
    ] {
        assert_eq!(
            game_traverse_frames(duration),
            frames,
            "часы игры: путь {duration} с"
        );
        let rows = run_trace("mantle_frames_match_game_clock", &mantle_onto(height));
        let traversed = rows
            .iter()
            .filter(|r| r.state.split(',').any(|t| t.starts_with("mantle=")))
            .count();
        assert_eq!(
            traversed, frames,
            "прогон: подъём на {height} м ({duration} с) длится не столько кадров, сколько в игре"
        );
    }
}

/// Край ровно 2,0 м (`mantle.max_height`) берётся с земли нажатием, без прыжка: верхняя граница
/// включительная. До исправления луч поиска начинался ровно на высоте верха и его не
/// видел, и подъём начинался тактом позже, уже в полёте (`bdd3a30`). Теперь луч стартует выше
/// предела на `ledge.surface_skin`, а округление терпит `mantle.height_tolerance`.
#[test]
fn mantle_high_2_0() {
    check("mantle_high_2_0", &mantle_onto(2.0));
}

/// Граница высокого подъёма с места: стоя у ящика высотой `height`, одно нажатие прыжка без
/// удержания и без хода.
fn press_at_crate(height: f32) -> Scenario {
    let input = |tick: u32| if tick == 10 { idle().jump() } else { idle() };
    scenario(crate_box(height, 6.0), Vec3::new(0.0, 0.0, 0.2), 1.5, input)
}

/// 1,99 м — подъём (высокий).
#[test]
fn mantle_press_1_99() {
    check("mantle_press_1_99", &press_at_crate(1.99));
}

/// 2,01 м — подъёма нет: обычный прыжок на месте.
#[test]
fn mantle_press_2_01() {
    check("mantle_press_2_01", &press_at_crate(2.01));
}

/// Перемахивание ящика 1,0 × 0,6 м на бегу и спрыгивание за ним.
#[test]
fn vault_at_run_1_0() {
    let s = scenario(crate_box(1.0, 0.6), Vec3::new(0.0, 0.0, 6.0), 2.0, |_| {
        forward().run()
    });
    check("vault_at_run_1_0", &s);
}

/// Проём 1,3 × 0,9 м над подоконником 0,9 м в стене толщиной 1,4 м: подъём в приседе, присед до
/// выхода из проёма, затем тело встаёт само.
#[test]
fn low_opening_crouch() {
    let (sill, h, w) = (0.9, 1.3, 0.9);
    let (face, back) = (-0.6, -2.0);
    let top = sill + h;
    let world = ground()
        .with_box(Vec3::new(-3.0, 0.0, -14.0), Vec3::new(3.0, sill, face))
        .with_box(Vec3::new(-3.0, top, back), Vec3::new(3.0, 5.0, face))
        .with_box(Vec3::new(-3.0, sill, back), Vec3::new(-w * 0.5, top, face))
        .with_box(Vec3::new(w * 0.5, sill, back), Vec3::new(3.0, top, face));
    check(
        "low_opening_crouch",
        &scenario(world, Vec3::new(0.0, 0.0, 2.0), 2.5, approach_and_jump),
    );
}

// --- Телепорт и вис ------------------------------------------------------------------------------

/// Телепорт на крышу 4 м: прицел в стену чуть ниже края.
#[test]
fn blink_roof_4m() {
    check(
        "blink_roof_4m",
        &scenario(roof(4.0), Vec3::ZERO, 1.5, blink_below_edge(4.0)),
    );
}

/// Крыша 7 м выше досягаемого: ступни в висе были бы на 7 − `hang_drop` > `max_rise`, поэтому
/// `plan_blink` даёт прибытие в воздух — короткий рывок вперёд по земле.
#[test]
fn blink_too_high_7m() {
    check(
        "blink_too_high_7m",
        &scenario(roof(7.0), Vec3::ZERO, 1.5, blink_below_edge(7.0)),
    );
}

/// Крыша 6,5 м — вис на краю, затем подъём из виса по нажатию «вперёд».
#[test]
fn blink_hang_6_5m() {
    let forward_press = Controls {
        forward_pressed: true,
        ..idle()
    };
    check(
        "blink_hang_6_5m",
        &scenario(
            roof(6.5),
            Vec3::ZERO,
            2.0,
            blink_then(6.5, 40, forward_press),
        ),
    );
}

/// Граница виса телепортом: край 6,85 м — ступни в висе 4,95 м ≤ `max_rise`, вис есть.
#[test]
fn blink_hang_edge_6_85() {
    check(
        "blink_hang_edge_6_85",
        &scenario(roof(6.85), Vec3::ZERO, 1.0, blink_below_edge(6.85)),
    );
}

/// Граница виса телепортом: край 6,95 м — ступни в висе 5,05 м > `max_rise`, виса нет.
#[test]
fn blink_no_hang_edge_6_95() {
    check(
        "blink_no_hang_edge_6_95",
        &scenario(roof(6.95), Vec3::ZERO, 1.0, blink_below_edge(6.95)),
    );
}

/// Присед в висе отпускает уступ: тело падает с высоты виса на землю.
#[test]
fn hang_crouch_release() {
    check(
        "hang_crouch_release",
        &scenario(
            roof(6.5),
            Vec3::ZERO,
            2.0,
            blink_then(6.5, 40, idle().crouch()),
        ),
    );
}

/// Вис под закрытой кромкой: крыша 6,5 м, балка над кромкой снаружи (в 0,3–0,5 м от стены,
/// на 0,4 м выше кромки) — висящее тело она не задевает, а подъём через неё закрыт при любом отступе.
/// Рывок даёт вис; «вперёд» (такт 40) и прыжок (такт 50) не поднимают; присед (такт 60) — спрыгнуть.
#[test]
fn hang_under_blocked_edge() {
    let world = roof(6.5).with_box(Vec3::new(-5.0, 6.9, -4.7), Vec3::new(5.0, 7.1, -4.5));
    let blink = blink_below_edge(6.5);
    let input = move |tick: u32| match tick {
        40 => Controls {
            forward_pressed: true,
            ..idle()
        },
        50 => idle().jump(),
        60 => idle().crouch(),
        _ => blink(tick),
    };
    let rows = run_trace(
        "hang_under_blocked_edge",
        &scenario(world, Vec3::ZERO, 2.0, input),
    );
    let hang = first_tick_with(&rows, 0, "hang");
    assert!(hang < 40, "вис до нажатий: такт {hang}");
    assert!(
        rows.iter().all(|r| !r.state.contains("mantle_start")),
        "подъёма нет"
    );
    assert!(
        first_tick_with(&rows, 60, "release") == 60,
        "присед отпускает"
    );
    check_rows("hang_under_blocked_edge", &rows);
}

// --- Камера --------------------------------------------------------------------------------------

/// Выглядывание влево 0,5 с и возврат.
#[test]
fn lean_spring() {
    let input = |tick: u32| Controls {
        lean: if tick < 30 { -1.0 } else { 0.0 },
        ..idle()
    };
    check("lean_spring", &scenario(ground(), Vec3::ZERO, 1.0, input));
}
