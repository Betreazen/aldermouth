//! Двери героя: `Interact` на двери, ответ `query_interact`, шум по походке,
//! сторона створки, удержание. Тело героя двигает упрощённый «движок»: ступни сдвигаются на
//! скорость за кадр, пол — плоскость y = 0.

use std::sync::Arc;

use glam::Vec3;

use super::*;
use crate::locomotion::LocomotionInput;
use crate::noise::{NoiseEvent, NoiseThreat};
use crate::test_support::{self, BoxWorld};
use crate::vision::Eye;

const DT: f64 = 1.0 / 60.0;
const DOOR: &str = "house.d1";
const LOCKED: &str = "house.d2";
const KEY: &str = "k_parlor";
/// Середина проёма двери на пороге; лицевая сторона — +Z, створка сцены ходит вперёд.
const AT: Vec3 = Vec3::new(10.0, 0.0, 0.0);
const FAR: Vec3 = Vec3::new(-50.0, 0.0, 0.0);
/// Кадров разгона до нажатия: походка устоялась.
const WARMUP: usize = 30;

/// Дверь шириной 1,2 м, створка ходит вперёд на свою ширину, проём — 0,15 м назад.
fn swing_zone(center: Vec3) -> DoorZone {
    DoorZone {
        center,
        along: Vec3::X,
        facing: Vec3::Z,
        half_width: 0.6,
        front: 1.2,
        back: 0.15,
    }
}

fn world() -> World {
    let mut w = World::new(Arc::new(test_support::tuning()), RunSeed(11));
    w.add_door(ContentId::new(DOOR), swing_zone(AT), None)
        .expect("дверь");
    let locked_at = AT + Vec3::X * 6.0;
    w.add_door(
        ContentId::new(LOCKED),
        swing_zone(locked_at),
        Some(ContentId::new(KEY)),
    )
    .expect("запертая дверь");
    w
}

fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-80.0, -1.0, -80.0), Vec3::new(80.0, 0.0, 80.0))
}

fn guard(w: &mut World, content: &str, at: Vec3) -> AgentIndex {
    let pose = Pose {
        position: at,
        forward: Vec3::NEG_Z,
    };
    let agent = w
        .spawn_agent(
            ContentId::new(content),
            ArchetypeId::new("guard"),
            pose,
            Vec::new(),
        )
        .expect("охранник");
    let report = AgentPose {
        pose,
        eye: Eye {
            position: at + Vec3::Y * 1.62,
            forward: Vec3::NEG_Z,
        },
        chest: at + Vec3::Y * 0.9,
        reached: false,
    };
    w.report_agent_pose(agent, report).expect("поза");
    w.drain_events();
    agent
}

/// Тело в `at`: охранник выведен из строя сценарием.
fn body(w: &mut World, at: Vec3) {
    let agent = guard(w, "body", at);
    w.push(Command::Incapacitate { agent }).expect("устранение");
    w.tick(TickDelta::unscaled(DT).expect("шаг"), &ground());
    w.drain_events();
}

/// Походка героя на кадр: `wish` — направление движения (ноль — стоит).
fn gait(wish: Vec3, run: bool, slow: bool, crouch: bool) -> PlayerIntent {
    PlayerIntent {
        locomotion: LocomotionInput {
            wish_dir: wish,
            facing: Vec3::NEG_Z,
            run,
            slow,
            crouch,
            ..LocomotionInput::default()
        },
        moving: wish != Vec3::ZERO,
        ..PlayerIntent::default()
    }
}

fn walk() -> PlayerIntent {
    gait(Vec3::X, false, false, false)
}

/// Кадр героя в порядке игры: шаг, движение тела, отчёт тела и цели, такт мира. Возвращает шаг и
/// события такта.
/// Тело героя в упрощённом «движке».
#[derive(Debug, Clone, Copy)]
struct Hero {
    feet: Vec3,
    velocity: Vec3,
}

impl Hero {
    fn at(feet: Vec3) -> Self {
        Self {
            feet,
            velocity: Vec3::ZERO,
        }
    }
}

fn frame(w: &mut World, hero: &mut Hero, intent: PlayerIntent) -> (PlayerStep, Vec<EventRecord>) {
    let space = ground();
    let body = PlayerBody {
        feet: hero.feet,
        velocity: hero.velocity,
        on_floor: true,
        floor_normal: Vec3::Y,
    };
    let step = w.player_step(intent, body, DT, &space).expect("шаг игрока");
    if let PlayerMotion::Walk { velocity, .. } = step.motion {
        hero.velocity = Vec3::new(velocity.x, 0.0, velocity.z);
        hero.feet += hero.velocity * DT as f32;
    }
    let feet = hero.feet;
    let pose = PlayerPose {
        feet,
        eye: feet + Vec3::Y * 1.65,
        aim: Vec3::NEG_Z,
    };
    w.report_player_pose(pose, DT, &space).expect("отчёт тела");
    w.report_target(
        TargetKey::Player,
        "player",
        feet,
        1.0,
        [("Chest", feet + Vec3::Y)],
    )
    .expect("цель игрока");
    let report = w.tick(TickDelta::unscaled(DT).expect("шаг"), &space);
    assert!(report.problems.is_empty(), "проблемы такта: {report:?}");
    (step, w.drain_events())
}

/// Разгон походкой `intent`, затем F на двери `door` в кадре той же походки.
fn press_door_after(
    w: &mut World,
    feet: &mut Hero,
    intent: PlayerIntent,
    door: &str,
) -> Vec<EventRecord> {
    for _ in 0..WARMUP {
        frame(w, feet, intent);
    }
    press(w, feet, intent, door).1
}

fn press(
    w: &mut World,
    feet: &mut Hero,
    intent: PlayerIntent,
    door: &str,
) -> (PlayerStep, Vec<EventRecord>) {
    w.push(Command::Interact {
        target: InteractTarget::door(door),
    })
    .expect("команда F");
    frame(w, feet, intent)
}

/// Шумы такта: вид, место, радиус, класс.
fn noises(events: &[EventRecord]) -> Vec<(NoiseEvent, Vec3, f32, Option<NoiseThreat>)> {
    events
        .iter()
        .filter_map(|r| match r.event {
            WorldEvent::Noise {
                event,
                position,
                radius,
                threat,
                ..
            } => Some((event, position, radius, threat)),
            _ => None,
        })
        .collect()
}

fn door_noises(events: &[EventRecord]) -> Vec<(NoiseEvent, Vec3, f32, Option<NoiseThreat>)> {
    let door_kinds = [
        NoiseEvent::DoorOpen,
        NoiseEvent::DoorOpenQuiet,
        NoiseEvent::DoorSlam,
    ];
    noises(events)
        .into_iter()
        .filter(|(e, ..)| door_kinds.contains(e))
        .collect()
}

/// События двери такта: открыта и сторона створки.
fn door_changes(events: &[EventRecord]) -> Vec<(bool, DoorSwing)> {
    events
        .iter()
        .filter_map(|r| match r.event {
            WorldEvent::DoorStateChanged { open, swing, .. } => Some((open, swing)),
            _ => None,
        })
        .collect()
}

fn refusals(events: &[EventRecord]) -> Vec<InteractRefusal> {
    events
        .iter()
        .filter_map(|r| match r.event {
            WorldEvent::InteractRefused { refusal, .. } => Some(refusal),
            _ => None,
        })
        .collect()
}

fn status(w: &World, door: &str) -> DoorStatus {
    w.door(&ContentId::new(door)).expect("дверь").status()
}

fn answer(w: &World, door: &str) -> InteractAnswer {
    w.query_interact(&InteractTarget::door(door))
        .expect("ответ")
}

/// Перед дверью (лицевая сторона), в 2 м, левее середины — идёт вдоль двери.
fn front_start() -> Vec3 {
    AT + Vec3::new(-1.0, 0.0, 2.0)
}

/// ход и стоя — `door_open` 3,0 м, присед и медленный шаг — `door_open_quiet` 1,0 м; оба
/// минорные. Источник — середина проёма на высоте груди стоя, радиус и класс — из `noise.toml`.
#[test]
fn door_noise_follows_gait() {
    let t = test_support::tuning();
    let chest = AT + Vec3::Y * (t.player.body.height(false) * 0.5);
    let cases = [
        (walk(), NoiseEvent::DoorOpen),
        (gait(Vec3::ZERO, false, false, false), NoiseEvent::DoorOpen),
        (gait(Vec3::X, false, false, true), NoiseEvent::DoorOpenQuiet),
        (gait(Vec3::X, false, true, false), NoiseEvent::DoorOpenQuiet),
        (
            gait(Vec3::ZERO, false, true, false),
            NoiseEvent::DoorOpenQuiet,
        ),
    ];
    for (intent, expected) in cases {
        let mut w = world();
        let mut feet = Hero::at(front_start());
        let events = press_door_after(&mut w, &mut feet, intent, DOOR);
        let radius = t.noise.event_radius(expected).expect("радиус в noise.toml");
        assert_eq!(
            door_noises(&events),
            [(expected, chest, radius, Some(NoiseThreat::Minor))],
            "походка {:?}",
            intent.locomotion
        );
        assert_eq!(status(&w, DOOR), DoorStatus::Open);
    }
    assert_eq!(t.noise.event_radius(NoiseEvent::DoorOpen), Some(3.0));
    assert_eq!(t.noise.event_radius(NoiseEvent::DoorOpenQuiet), Some(1.0));
}

/// F на рывке — хлопок `door_slam`, мажорный, 8 м — и на открытии, и на закрытии.
#[test]
fn sprint_door_is_major_slam() {
    let t = test_support::tuning();
    let mut w = world();
    let mut feet = Hero::at(front_start());
    let run = gait(Vec3::X, true, false, false);
    let opened = press_door_after(&mut w, &mut feet, run, DOOR);
    let closed = press(&mut w, &mut feet, run, DOOR).1;
    for events in [opened, closed] {
        let slam: Vec<_> = door_noises(&events)
            .into_iter()
            .map(|(e, _, r, threat)| (e, r, threat))
            .collect();
        assert_eq!(
            slam,
            [(NoiseEvent::DoorSlam, 8.0, Some(NoiseThreat::Major))]
        );
    }
    assert_eq!(t.noise.event_radius(NoiseEvent::DoorSlam), Some(8.0));
}

/// автозакрытие — смена двери без шума для охраны.
#[test]
fn auto_close_is_not_ai_noise() {
    let mut w = world();
    let mut feet = Hero::at(front_start());
    let opened = press_door_after(
        &mut w,
        &mut feet,
        gait(Vec3::ZERO, false, false, false),
        DOOR,
    );
    assert_eq!(door_changes(&opened).len(), 1, "герой открыл");
    feet = Hero::at(FAR);
    let mut all = Vec::new();
    let limit = (w.tuning().world.doors.auto_close_after / DT) as usize + 10;
    for _ in 0..limit {
        all.extend(frame(&mut w, &mut feet, gait(Vec3::ZERO, false, false, false)).1);
    }
    assert_eq!(door_changes(&all).len(), 1, "дверь закрылась сама");
    assert_eq!(status(&w, DOOR), DoorStatus::Closed);
    assert!(
        noises(&all).is_empty(),
        "автозакрытие не шумит: {:?}",
        noises(&all)
    );
}

/// дверь, которую открыл охранник, — не событие для другой охраны: шума нет, слушатель рядом
/// спокоен.
#[test]
fn guard_door_not_heard_by_guards() {
    let mut w = world();
    let opener = guard(&mut w, "opener", AT + Vec3::Z * 1.5);
    let listener = guard(&mut w, "listener", AT - Vec3::Z * 1.5);
    let mut feet = Hero::at(FAR);
    w.push(Command::OpenDoor {
        agent: opener,
        door: ContentId::new(DOOR),
    })
    .expect("команда охранника");
    let mut all = Vec::new();
    for _ in 0..30 {
        all.extend(frame(&mut w, &mut feet, gait(Vec3::ZERO, false, false, false)).1);
    }
    assert_eq!(
        door_changes(&all).first().map(|c| c.0),
        Some(true),
        "дверь открыта"
    );
    assert!(
        noises(&all).is_empty(),
        "дверь охраны не шумит: {:?}",
        noises(&all)
    );
    let calm = w.agent_awareness(listener).expect("слушатель");
    assert_eq!(calm.suspicion, 0.0, "слушатель спокоен");
}

/// запертая дверь — отказ `Locked` только игроку: событие отказа, без шума, дверь
/// заперта. Ответ ядра заранее тот же.
#[test]
fn locked_door_makes_no_ai_noise() {
    let mut w = world();
    let mut feet = Hero::at(AT + Vec3::new(6.0, 0.0, 1.5));
    let idle = gait(Vec3::ZERO, false, false, false);
    frame(&mut w, &mut feet, idle);
    let refused = answer(&w, LOCKED);
    assert_eq!(refused.verb, InteractVerb::Open);
    assert_eq!(refused.refusal, Some(InteractRefusal::Locked));
    assert!(!refused.allowed());
    let events = press_door_after(&mut w, &mut feet, walk(), LOCKED);
    assert_eq!(refusals(&events), [InteractRefusal::Locked]);
    assert!(
        door_noises(&events).is_empty(),
        "без шума: {:?}",
        door_noises(&events)
    );
    assert!(door_changes(&events).is_empty());
    assert_eq!(status(&w, LOCKED), DoorStatus::Locked);
}

/// F не останавливает героя — в кадре нажатия и после он идёт той же скоростью.
#[test]
fn hero_moves_while_door_opens() {
    let mut w = world();
    let mut feet = Hero::at(front_start());
    for _ in 0..WARMUP {
        frame(&mut w, &mut feet, walk());
    }
    let before = feet;
    let (step, events) = press(&mut w, &mut feet, walk(), DOOR);
    assert_eq!(door_changes(&events).len(), 1, "дверь пошла");
    let PlayerMotion::Walk { velocity, .. } = step.motion else {
        panic!("герой не стоит: {:?}", step.motion);
    };
    assert!(velocity.length() > 1.0, "скорость хода: {velocity}");
    for _ in 0..10 {
        frame(&mut w, &mut feet, walk());
    }
    assert!(feet.feet.distance(before.feet) > 0.5, "герой ушёл вперёд");
    assert_eq!(w.player().mode(), &PlayerMode::Ground);
}

/// повторное F во время хода створки разворачивает её: открыта → закрыта в следующем кадре,
/// и снова открыта.
#[test]
fn second_press_reverses_leaf() {
    let mut w = world();
    let mut feet = Hero::at(front_start());
    let idle = gait(Vec3::ZERO, false, false, false);
    let opened = press_door_after(&mut w, &mut feet, idle, DOOR);
    assert_eq!(door_changes(&opened), [(true, DoorSwing::Back)]);
    assert_eq!(answer(&w, DOOR).verb, InteractVerb::Close);
    let closed = press(&mut w, &mut feet, idle, DOOR).1;
    assert_eq!(door_changes(&closed), [(false, DoorSwing::Back)]);
    let again = press(&mut w, &mut feet, idle, DOOR).1;
    assert_eq!(door_changes(&again), [(true, DoorSwing::Back)]);
}

/// створка открывается от героя: спереди — назад, сзади — вперёд. Охрана — как задала сцена.
#[test]
fn leaf_swings_away_from_hero() {
    let idle = gait(Vec3::ZERO, false, false, false);
    for (start, swing) in [
        (AT + Vec3::Z * 1.5, DoorSwing::Back),
        (AT - Vec3::Z * 1.5, DoorSwing::Front),
    ] {
        let mut w = world();
        let mut feet = Hero::at(start);
        let events = press_door_after(&mut w, &mut feet, idle, DOOR);
        assert_eq!(door_changes(&events), [(true, swing)], "герой в {start}");
    }
    let mut w = world();
    let opener = guard(&mut w, "opener", AT + Vec3::Z * 1.5);
    w.push(Command::OpenDoor {
        agent: opener,
        door: ContentId::new(DOOR),
    })
    .expect("команда охранника");
    let mut feet = Hero::at(FAR);
    let events = frame(&mut w, &mut feet, idle).1;
    assert_eq!(
        door_changes(&events),
        [(true, DoorSwing::Front)],
        "охрана — сторона сцены"
    );
}

/// тело в зоне хода створки — дверь не закрывается (отказ `Blocked`, без шума). Зона
/// идёт за стороной створки: тело перед дверью держит её, только когда створка ходит вперёд.
#[test]
fn body_in_swing_keeps_door_open() {
    let idle = gait(Vec3::ZERO, false, false, false);
    // Герой сзади — створка вперёд; тело в 0,5 м перед дверью — в ходе створки.
    let mut w = world();
    body(&mut w, AT + Vec3::Z * 0.5);
    let mut feet = Hero::at(AT - Vec3::Z * 1.5);
    press_door_after(&mut w, &mut feet, idle, DOOR);
    assert_eq!(answer(&w, DOOR).refusal, Some(InteractRefusal::Blocked));
    let events = press(&mut w, &mut feet, idle, DOOR).1;
    assert_eq!(refusals(&events), [InteractRefusal::Blocked]);
    assert!(door_noises(&events).is_empty());
    assert_eq!(status(&w, DOOR), DoorStatus::Open);
    // Герой спереди — створка назад; то же тело вне хода створки: дверь закрывается.
    let mut w = world();
    body(&mut w, AT + Vec3::Z * 0.5);
    let mut feet = Hero::at(AT + Vec3::new(0.3, 0.0, 1.5));
    press_door_after(&mut w, &mut feet, idle, DOOR);
    let events = press(&mut w, &mut feet, idle, DOOR).1;
    assert!(refusals(&events).is_empty(), "{:?}", refusals(&events));
    assert_eq!(status(&w, DOOR), DoorStatus::Closed);
}

/// живой агент в зоне хода створки — дверь не закрывается.
#[test]
fn agent_in_swing_keeps_door_open() {
    let mut w = world();
    let mut feet = Hero::at(AT - Vec3::Z * 1.5);
    let idle = gait(Vec3::ZERO, false, false, false);
    press_door_after(&mut w, &mut feet, idle, DOOR);
    guard(&mut w, "in_swing", AT + Vec3::Z * 0.6);
    let events = press(&mut w, &mut feet, idle, DOOR).1;
    assert_eq!(refusals(&events), [InteractRefusal::Blocked]);
    assert_eq!(status(&w, DOOR), DoorStatus::Open);
}

/// Ответ ядра совпадает с исполнением: «Открыть» — дверь открывается, «Закрыть» — закрывается;
/// неизвестная дверь — ошибка и в вопросе, и в команде.
#[test]
fn query_matches_command() {
    let mut w = world();
    let mut feet = Hero::at(front_start());
    let idle = gait(Vec3::ZERO, false, false, false);
    for _ in 0..WARMUP {
        frame(&mut w, &mut feet, idle);
    }
    let open = answer(&w, DOOR);
    assert_eq!((open.verb, open.allowed()), (InteractVerb::Open, true));
    press(&mut w, &mut feet, idle, DOOR);
    assert_eq!(status(&w, DOOR), DoorStatus::Open);
    let close = answer(&w, DOOR);
    assert_eq!((close.verb, close.allowed()), (InteractVerb::Close, true));
    press(&mut w, &mut feet, idle, DOOR);
    assert_eq!(status(&w, DOOR), DoorStatus::Closed);
    let unknown = InteractTarget::door("nope");
    assert_eq!(
        w.query_interact(&unknown),
        Err(WorldError::UnknownDoor(ContentId::new("nope")))
    );
    assert_eq!(
        w.push(Command::Interact { target: unknown }),
        Err(WorldError::UnknownDoor(ContentId::new("nope")))
    );
}

/// Занятый герой (поза устранения) — отказ `Busy`: подсказки нет, событий и шума нет, дверь стоит.
#[test]
fn busy_hero_does_nothing_and_gets_no_event() {
    let mut w = world();
    let mut feet = Hero::at(front_start());
    let idle = gait(Vec3::ZERO, false, false, false);
    let victim = guard(&mut w, "victim", AT + Vec3::new(-20.0, 0.0, 0.0));
    w.start_player_takedown(victim, feet.feet, feet.feet, Vec3::NEG_Z)
        .expect("сценарное устранение");
    frame(&mut w, &mut feet, idle);
    assert_eq!(answer(&w, DOOR).refusal, Some(InteractRefusal::Busy));
    let events = press(&mut w, &mut feet, idle, DOOR).1;
    assert!(
        refusals(&events).is_empty(),
        "занятому событие отказа не нужно"
    );
    assert!(door_changes(&events).is_empty() && door_noises(&events).is_empty());
    assert_eq!(status(&w, DOOR), DoorStatus::Closed);
}

/// Где герой, неизвестно (ни отчёта тела, ни цели): тихий отказ `OutOfReach`, дверь стоит.
#[test]
fn unknown_hero_position_is_out_of_reach() {
    let mut w = world();
    assert_eq!(answer(&w, DOOR).refusal, Some(InteractRefusal::OutOfReach));
    w.push(Command::Interact {
        target: InteractTarget::door(DOOR),
    })
    .expect("команда F");
    w.tick(TickDelta::unscaled(DT).expect("шаг"), &ground());
    assert!(w.drain_events().is_empty(), "ни события, ни шума");
    assert_eq!(status(&w, DOOR), DoorStatus::Closed);
}

#[test]
fn interact_kind_codes_round_trip() {
    let door = InteractKind::Door;
    assert_eq!(InteractKind::from_code(door.code()), Some(door));
    assert_eq!(InteractKind::from_code(-1), None);
    assert_eq!(InteractKind::from_code(1), None);
}

/// Снимок мира без двери героя и без V прежний: новые поля пишутся, только когда они не по
/// умолчанию (створка обратна сцене, вид устранения — оглушение).
#[test]
fn snapshot_without_hero_door_has_no_new_fields() {
    let mut w = world();
    let opener = guard(&mut w, "opener", AT + Vec3::Z * 1.5);
    w.push(Command::OpenDoor {
        agent: opener,
        door: ContentId::new(DOOR),
    })
    .expect("команда охранника");
    w.tick(TickDelta::unscaled(DT).expect("шаг"), &ground());
    let json = serde_json::to_string(&w).expect("снимок");
    assert!(!json.contains("reversed"), "{json}");
    assert!(!json.contains("takedown_kind"), "{json}");
}

/// Ядро само проверяет досягаемость: далёкая дверь командой F не открывается — тихий отказ, без
/// события и шума; в ответе `allowed = false` без подсказки.
#[test]
fn far_door_does_not_open_by_command() {
    let mut w = world();
    let mut feet = Hero::at(AT + Vec3::new(0.0, 0.0, 10.0));
    let idle = gait(Vec3::ZERO, false, false, false);
    let events = press_door_after(&mut w, &mut feet, idle, DOOR);
    let far = answer(&w, DOOR);
    assert!(!far.allowed());
    assert_eq!(far.refusal, Some(InteractRefusal::OutOfReach));
    assert!(far.refusal.is_some_and(InteractRefusal::is_silent));
    assert!(refusals(&events).is_empty() && door_changes(&events).is_empty());
    assert!(door_noises(&events).is_empty());
    assert_eq!(status(&w, DOOR), DoorStatus::Closed);
}

/// герой сам в зоне хода створки — закрыть нельзя (`Blocked`), створка не закроется в
/// нём; шагнул из зоны — закрывается.
#[test]
fn hero_in_swing_cannot_close() {
    let mut w = world();
    let idle = gait(Vec3::ZERO, false, false, false);
    let mut feet = Hero::at(AT - Vec3::Z * 1.5);
    let opened = press_door_after(&mut w, &mut feet, idle, DOOR);
    assert_eq!(
        door_changes(&opened),
        [(true, DoorSwing::Front)],
        "створка вперёд"
    );
    let mut inside = Hero::at(AT + Vec3::Z * 0.5);
    frame(&mut w, &mut inside, idle);
    assert_eq!(answer(&w, DOOR).refusal, Some(InteractRefusal::Blocked));
    let events = press(&mut w, &mut inside, idle, DOOR).1;
    assert_eq!(refusals(&events), [InteractRefusal::Blocked]);
    assert_eq!(status(&w, DOOR), DoorStatus::Open);
    let mut out = Hero::at(AT - Vec3::Z * 1.0);
    frame(&mut w, &mut out, idle);
    press(&mut w, &mut out, idle, DOOR);
    assert_eq!(status(&w, DOOR), DoorStatus::Closed);
}

/// F в подкате — обычный `door_open` 3 м, не хлопок; скрежет подката шумит отдельно.
#[test]
fn slide_door_is_plain_open() {
    let t = test_support::tuning();
    let mut w = world();
    let mut feet = Hero::at(front_start() - Vec3::X * 2.0);
    // Бег лицом по ходу (боком рывок медленнее входа в подкат), затем присед на бегу.
    let along = |crouch: bool| {
        let mut intent = gait(Vec3::X, true, false, crouch);
        intent.locomotion.facing = Vec3::X;
        intent
    };
    for _ in 0..WARMUP {
        frame(&mut w, &mut feet, along(false));
    }
    let slide = along(true);
    frame(&mut w, &mut feet, slide);
    assert!(w.player().sliding(), "подкат начался");
    let events = press(&mut w, &mut feet, slide, DOOR).1;
    let kinds: Vec<_> = door_noises(&events)
        .into_iter()
        .map(|(e, _, r, th)| (e, r, th))
        .collect();
    let radius = t.noise.event_radius(NoiseEvent::DoorOpen).expect("радиус");
    assert_eq!(
        kinds,
        [(NoiseEvent::DoorOpen, radius, Some(NoiseThreat::Minor))]
    );
}
