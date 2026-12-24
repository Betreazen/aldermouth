//! Игрок в мире: шумы тела в такте этого кадра, устранение в такте нажатия, исход
//! рывка, режимы. Тело двигает упрощённый «движок»: ступни сдвигаются на скорость за кадр, пол —
//! плоскость y = 0.

use std::sync::Arc;

use glam::Vec3;

use super::*;
use crate::awareness::AwarenessState;
use crate::noise::NoiseEvent;
use crate::test_support::{self, BoxWorld};
use crate::vision::Eye;
use crate::world::{
    Actor, AgentPose, ArchetypeId, ContentId, DownCause, EventRecord, Pose, RunSeed, TargetKey,
    TickDelta,
};

pub(super) const DT: f64 = 1.0 / 60.0;
const EYE: Vec3 = Vec3::new(0.0, 1.65, 0.0);

pub(super) fn world() -> World {
    World::new(Arc::new(test_support::tuning()), RunSeed(3))
}

fn tuning() -> GameTuning {
    test_support::tuning()
}

fn ground() -> BoxWorld {
    BoxWorld::default().with_box(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0))
}

/// Охранник в `at`, смотрит по `forward`; поза уже в мире, событие появления забрано.
fn guard(w: &mut World, content: &str, at: Vec3, forward: Vec3) -> AgentIndex {
    let agent = w
        .spawn_agent(
            ContentId::new(content),
            ArchetypeId::new("guard"),
            Pose {
                position: at,
                forward,
            },
            Vec::new(),
        )
        .expect("охранник");
    report_guard(w, agent, at, forward);
    w.drain_events();
    agent
}

fn report_guard(w: &mut World, agent: AgentIndex, at: Vec3, forward: Vec3) {
    w.report_agent_pose(
        agent,
        AgentPose {
            pose: Pose {
                position: at,
                forward,
            },
            eye: Eye {
                position: at + EYE,
                forward,
            },
            chest: at + Vec3::Y * 0.9,
            reached: false,
        },
    )
    .expect("поза охранника");
}

/// Цель восприятия игрока стоя в `feet`: точки профиля `player`.
fn report_seen_player(w: &mut World, feet: Vec3) {
    let points = [
        ("Head", feet + Vec3::Y * 1.62),
        ("Chest", feet + Vec3::Y * 0.9),
        ("Feet", feet + Vec3::Y * 0.35),
    ];
    w.report_target(TargetKey::Player, "player", feet, 1.0, points)
        .expect("цель игрока");
}

/// Тело игрока в упрощённом «движке».
#[derive(Debug, Clone, Copy)]
pub(super) struct Body {
    pub(super) feet: Vec3,
    pub(super) velocity: Vec3,
}

impl Body {
    pub(super) fn at(feet: Vec3) -> Self {
        Self {
            feet,
            velocity: Vec3::ZERO,
        }
    }
}

/// Итог одного кадра: шаг, отчёт и события такта этого кадра.
pub(super) struct Frame {
    pub(super) step: PlayerStep,
    pub(super) report: PlayerReport,
    pub(super) events: Vec<EventRecord>,
}

/// Кадр: шаг игрока, движение тела, отчёт тела, такт мира — в порядке кадра игры.
pub(super) fn frame(
    w: &mut World,
    space: &BoxWorld,
    body: &mut Body,
    intent: PlayerIntent,
    aim: Vec3,
) -> Frame {
    frame_at(w, space, body, intent, aim, DT)
}

/// Кадр с шагом `dt`.
fn frame_at(
    w: &mut World,
    space: &BoxWorld,
    body: &mut Body,
    intent: PlayerIntent,
    aim: Vec3,
    dt: f64,
) -> Frame {
    let (step, report) = player_half(w, space, body, intent, aim, dt);
    let tick = w.tick(TickDelta::unscaled(dt).expect("шаг"), space);
    assert!(tick.problems.is_empty(), "проблемы такта: {tick:?}");
    Frame {
        step,
        report,
        events: w.drain_events(),
    }
}

/// Кадр игрока без такта мира: шаг, движение тела, отчёт тела.
fn player_half(
    w: &mut World,
    space: &BoxWorld,
    body: &mut Body,
    intent: PlayerIntent,
    aim: Vec3,
    dt: f64,
) -> (PlayerStep, PlayerReport) {
    let on_floor = body.feet.y <= 0.0;
    let state = PlayerBody {
        feet: body.feet,
        velocity: body.velocity,
        on_floor,
        floor_normal: Vec3::Y,
    };
    let step = w.player_step(intent, state, dt, space).expect("шаг игрока");
    match step.motion {
        PlayerMotion::Walk { velocity, .. } | PlayerMotion::Drift { velocity } => {
            body.velocity = velocity;
            body.feet += velocity * dt as f32;
            if body.feet.y < 0.0 {
                body.feet.y = 0.0;
                body.velocity.y = 0.0;
            }
        }
        PlayerMotion::Place { feet } => body.feet = feet,
        PlayerMotion::Still => {}
    }
    if let Some(velocity) = step.cues.velocity {
        body.velocity = velocity;
    }
    let pose = PlayerPose {
        feet: body.feet,
        eye: body.feet + EYE,
        aim,
    };
    let report = w.report_player_pose(pose, dt, space).expect("отчёт тела");
    if let Some(velocity) = report.cues.velocity {
        body.velocity = velocity;
    }
    (step, report)
}

fn walk_forward() -> PlayerIntent {
    PlayerIntent {
        locomotion: LocomotionInput {
            wish_dir: Vec3::NEG_Z,
            facing: Vec3::NEG_Z,
            ..LocomotionInput::default()
        },
        moving: true,
        ..PlayerIntent::default()
    }
}

pub(super) fn idle() -> PlayerIntent {
    PlayerIntent {
        locomotion: LocomotionInput {
            facing: Vec3::NEG_Z,
            ..LocomotionInput::default()
        },
        ..PlayerIntent::default()
    }
}

fn press() -> PlayerIntent {
    PlayerIntent {
        attack_pressed: true,
        ..idle()
    }
}

fn downs(events: &[EventRecord]) -> Vec<WorldEvent> {
    events
        .iter()
        .filter(|r| matches!(r.event, WorldEvent::AgentDown { .. }))
        .map(|r| r.event.clone())
        .collect()
}

fn refusals(events: &[EventRecord]) -> usize {
    events
        .iter()
        .filter(|r| matches!(r.event, WorldEvent::TakedownRefused { .. }))
        .count()
}

/// Шумы тела игрока порождает ядро: радиус шага модели из `noise.toml`, класс — `[threat]`, место —
/// грудь после движения. Подписчики получают шум в такте этого же кадра.
#[test]
fn footsteps_are_heard_in_the_tick_of_the_step() {
    let mut w = world();
    let t = tuning();
    let mut body = Body::at(Vec3::ZERO);
    let mut heard = 0;
    for _ in 0..120 {
        let f = frame(&mut w, &ground(), &mut body, walk_forward(), Vec3::NEG_Z);
        let Some(radius) = f.step.locomotion.and_then(|s| s.footstep_radius) else {
            continue;
        };
        let expected = WorldEvent::Noise {
            event: NoiseEvent::Footstep,
            position: body.feet + Vec3::Y * (t.player.body.stand_height * 0.5),
            radius,
            threat: t.noise.threat_of(NoiseEvent::Footstep),
            source: None,
        };
        assert!(
            f.events.iter().any(|r| r.event == expected),
            "шаг в такте кадра: {:?}",
            f.events
        );
        heard += 1;
    }
    assert!(heard >= 2, "за 2 с ходьбы шагов несколько: {heard}");
}

/// Охранник падает в такте нажатия: `AgentDown` от игрока, затем шумы падения тела и устранения.
/// Игрок подтягивается в позу, блокируется на `takedown.duration` и возвращается на землю.
#[test]
fn takedown_downs_victim_in_the_tick_of_the_press() {
    let mut w = world();
    let t = tuning();
    let victim = guard(&mut w, "victim", Vec3::new(0.0, 0.0, -2.0), Vec3::NEG_Z);
    let mut body = Body::at(Vec3::ZERO);
    let f = frame(&mut w, &ground(), &mut body, press(), Vec3::NEG_Z);
    assert_eq!(
        downs(&f.events),
        [WorldEvent::AgentDown {
            agent: victim,
            kind: DownKind::Kill,
            cause: DownCause::Takedown,
            by: Some(Actor::Player),
        }],
        "в кадре нажатия"
    );
    let noises: Vec<NoiseEvent> = f
        .events
        .iter()
        .filter_map(|r| match r.event {
            WorldEvent::Noise { event, .. } => Some(event),
            _ => None,
        })
        .collect();
    assert_eq!(noises, [NoiseEvent::BodyFall, NoiseEvent::Takedown]);
    assert_eq!(f.report.takedown, TakedownView::None, "подсказка гаснет");
    assert_eq!(f.report.cues.velocity, Some(Vec3::ZERO));
    assert!(f.report.cues.turn.is_some(), "поворот к жертве");
    assert!(matches!(
        w.player().mode(),
        PlayerMode::Traverse {
            path: TraversePath::Approach { .. },
            ..
        }
    ));

    let mut approach = 0;
    while matches!(w.player().mode(), PlayerMode::Traverse { .. }) {
        frame(&mut w, &ground(), &mut body, idle(), Vec3::NEG_Z);
        approach += 1;
        assert!(approach < 60, "подход кончается");
    }
    let mut locked: usize = 0;
    while matches!(w.player().mode(), PlayerMode::Locked { .. }) {
        frame(&mut w, &ground(), &mut body, idle(), Vec3::NEG_Z);
        locked += 1;
        assert!(locked < 600, "блокировка кончается");
    }
    let expected = (f64::from(t.abilities.takedown.duration) / DT).round() as usize;
    assert!(
        locked.abs_diff(expected) <= 1,
        "блокировка {locked} кадров, ждали ≈ {expected}"
    );
    assert_eq!(w.player().mode(), &PlayerMode::Ground);
}

/// ЛКМ (`attack`) при подсказке убивает, V (`knockout`) оглушает — то же правило
/// устранения, другой вид исхода. Без подсказки (жертва вне досягаемости) обе клавиши ничего не
/// делают: ни устранения, ни подхода.
#[test]
fn takedown_keys_follow_r66() {
    let knockout = PlayerIntent {
        knockout_pressed: true,
        ..idle()
    };
    for (intent, kind) in [(press(), DownKind::Kill), (knockout, DownKind::KnockOut)] {
        let mut w = world();
        let victim = guard(&mut w, "victim", Vec3::new(0.0, 0.0, -2.0), Vec3::NEG_Z);
        let mut body = Body::at(Vec3::ZERO);
        let f = frame(&mut w, &ground(), &mut body, intent, Vec3::NEG_Z);
        assert_eq!(
            downs(&f.events),
            [WorldEvent::AgentDown {
                agent: victim,
                kind,
                cause: DownCause::Takedown,
                by: Some(Actor::Player),
            }],
            "клавиша вида {kind:?}"
        );

        let mut w = world();
        guard(&mut w, "far", Vec3::new(0.0, 0.0, -20.0), Vec3::NEG_Z);
        let mut body = Body::at(Vec3::ZERO);
        for k in 0..30 {
            let pressed = if k == 0 { intent } else { idle() };
            let f = frame(&mut w, &ground(), &mut body, pressed, Vec3::NEG_Z);
            assert!(downs(&f.events).is_empty(), "без подсказки устранения нет");
        }
        assert_eq!(w.player().mode(), &PlayerMode::Ground, "подхода нет");
    }
}

/// ЛКМ и V в одном кадре — оглушение, обратимый исход.
#[test]
fn same_frame_kill_and_knockout_is_knockout() {
    let mut w = world();
    let victim = guard(&mut w, "victim", Vec3::new(0.0, 0.0, -2.0), Vec3::NEG_Z);
    let mut body = Body::at(Vec3::ZERO);
    let both = PlayerIntent {
        attack_pressed: true,
        knockout_pressed: true,
        ..idle()
    };
    let f = frame(&mut w, &ground(), &mut body, both, Vec3::NEG_Z);
    assert_eq!(
        downs(&f.events),
        [WorldEvent::AgentDown {
            agent: victim,
            kind: DownKind::KnockOut,
            cause: DownCause::Takedown,
            by: Some(Actor::Player),
        }]
    );
}

/// ЛКМ при зажатом прицеле телепорта (ПКМ) рывок не запускает и прицел не сбивает; отпуск ПКМ
/// — рывок, как без ЛКМ.
#[test]
fn attack_while_aiming_does_not_blink() {
    let mut w = world();
    let space = ground();
    let mut body = Body::at(Vec3::ZERO);
    let aim = aim_at(Vec3::new(0.0, 0.0, -6.0));
    let held = PlayerIntent {
        blink_held: true,
        ..idle()
    };
    frame(&mut w, &space, &mut body, held, aim);
    let attack = PlayerIntent {
        attack_pressed: true,
        ..held
    };
    for _ in 0..3 {
        let f = frame(&mut w, &space, &mut body, attack, aim);
        assert!(f.report.blink_marker.is_some(), "прицел держится");
        assert!(f.report.cues.fov_kick.is_none(), "рывка нет");
        assert_eq!(w.player().mode(), &PlayerMode::Ground);
    }
    let released = frame(&mut w, &space, &mut body, idle(), aim);
    assert!(
        released.report.cues.fov_kick.is_some(),
        "отпуск ПКМ — рывок"
    );
}

/// жертва, допустимая в такте нажатия, следующим тактом не отбирается. Цель восприятия на
/// виду перед охранником поднимает его до тревоги в такте K; нажатие со спины в кадре K (жертва
/// оценена по осведомлённости после такта K − 1) даёт устранение в такте K, отказа нет. Цель
/// здесь нарочно не там, где тело игрока: так набор подозрения идёт ровно в такте нажатия.
#[test]
fn victim_allowed_at_press_is_not_taken_by_that_tick() {
    let victim_at = Vec3::new(0.0, 0.0, -2.0);
    let seen_at = victim_at + Vec3::new(0.0, 0.0, -3.0);
    let allowed =
        |state: AwarenessState| tuning().abilities.takedown.allowed_states.contains(&state);
    let run = |press_at: Option<usize>| {
        let mut w = world();
        let victim = guard(&mut w, "victim", victim_at, Vec3::NEG_Z);
        let mut body = Body::at(Vec3::ZERO);
        for k in 0..600 {
            report_seen_player(&mut w, seen_at);
            let intent = if Some(k) == press_at { press() } else { idle() };
            // Нажатие только в кадре K: до него игрок далеко и жертву не выбирает.
            body.feet = if press_at.is_some_and(|p| k >= p) {
                Vec3::ZERO
            } else {
                Vec3::new(30.0, 0.0, 30.0)
            };
            let f = frame(&mut w, &ground(), &mut body, intent, Vec3::NEG_Z);
            let state = w
                .agents()
                .get(victim)
                .expect("агент")
                .command()
                .display
                .awareness;
            if press_at.is_none() && !allowed(state) {
                return (k, f.events);
            }
            if Some(k) == press_at {
                return (k, f.events);
            }
        }
        panic!("жертва так и не встревожилась");
    };
    let (alert_tick, _) = run(None);
    assert!(alert_tick > 0, "до тревоги есть кадры");
    let (k, events) = run(Some(alert_tick));
    assert_eq!(k, alert_tick);
    assert_eq!(downs(&events).len(), 1, "устранение в такте нажатия");
    assert_eq!(refusals(&events), 0, "отказа нет");
}

/// нажатие с намеченной, но неготовой жертвой — ровно один отказ, событием в такте истечения
/// буфера.
#[test]
fn unready_press_is_refused_once() {
    let mut w = world();
    let victim = guard(&mut w, "victim", Vec3::new(0.0, 0.0, -2.0), Vec3::Z);
    let mut body = Body::at(Vec3::ZERO);
    let mut refused = Vec::new();
    for k in 0..60 {
        let intent = if k == 0 { press() } else { idle() };
        let f = frame(&mut w, &ground(), &mut body, intent, Vec3::NEG_Z);
        if k == 0 {
            assert!(matches!(
                f.report.takedown,
                TakedownView::Blocked {
                    reason: TakedownBlock::NotBehind,
                    ..
                }
            ));
        }
        refused.extend(f.events.into_iter().filter_map(|r| match r.event {
            WorldEvent::TakedownRefused { victim, reason } => Some((k, victim, reason)),
            _ => None,
        }));
    }
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(
        (refused[0].1, refused[0].2),
        (victim, TakedownBlock::NotBehind)
    );
    assert!(
        refused[0].0 > 0,
        "отказ — когда буфер истёк, а не в кадр нажатия"
    );
}

/// Прицел телепорта с нажатием и отпусканием: рывок, по прибытии — шум прибытия и исход рывка.
fn blink_outcome(space: &BoxWorld, aim: Vec3) -> (BlinkOutcome, World) {
    let mut w = world();
    let mut body = Body::at(Vec3::ZERO);
    let held = PlayerIntent {
        blink_held: true,
        ..idle()
    };
    let aiming = frame(&mut w, space, &mut body, held, aim);
    assert!(aiming.report.blink_marker.is_some(), "метка прицела");
    let released = frame(&mut w, space, &mut body, idle(), aim);
    assert!(released.report.blink_marker.is_none(), "метка скрыта");
    assert!(
        released.report.cues.fov_kick.is_some(),
        "толчок поля зрения"
    );
    for _ in 0..60 {
        let f = frame(&mut w, space, &mut body, idle(), aim);
        let finished = f.events.iter().find_map(|r| match r.event {
            WorldEvent::BlinkFinished { outcome, .. } => Some(outcome),
            _ => None,
        });
        if let Some(outcome) = finished {
            assert!(
                f.events.iter().any(|r| matches!(
                    r.event,
                    WorldEvent::Noise {
                        event: NoiseEvent::BlinkArrival,
                        ..
                    }
                )),
                "шум прибытия в том же такте"
            );
            return (outcome, w);
        }
    }
    panic!("рывок не кончился");
}

fn aim_at(point: Vec3) -> Vec3 {
    (point - EYE).normalize()
}

/// Исход каждого рывка — событие ядра (И3): встал, повис, падает.
#[test]
fn every_blink_reports_its_outcome() {
    let (stand, w) = blink_outcome(&ground(), aim_at(Vec3::new(0.0, 0.0, -6.0)));
    assert_eq!(stand, BlinkOutcome::Stand);
    assert_eq!(w.player().mode(), &PlayerMode::Ground);

    let wall = ground().with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0));
    let (hang, w) = blink_outcome(&wall, aim_at(Vec3::new(0.0, 3.6, -11.0)));
    assert_eq!(hang, BlinkOutcome::Hang);
    assert!(matches!(w.player().mode(), PlayerMode::Hang { .. }));

    let cliff = BoxWorld::default()
        .with_box(Vec3::new(-50.0, -1.0, -1.0), Vec3::new(50.0, 0.0, 50.0))
        .with_box(Vec3::new(-50.0, -11.0, -50.0), Vec3::new(50.0, -10.0, -1.0));
    let (fall, _) = blink_outcome(&cliff, Vec3::NEG_Z);
    assert_eq!(fall, BlinkOutcome::Fall);
}

/// Вис: вперёд — подъём на уступ, присед — отпустить. В висе устранение нельзя, телепорт можно.
#[test]
fn hang_climbs_forward_and_lets_go_on_crouch() {
    let wall = ground().with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0));
    let (_, mut w) = blink_outcome(&wall, aim_at(Vec3::new(0.0, 3.6, -11.0)));
    assert_eq!(
        w.player()
            .can_use(AbilityId::Takedown, &w.tuning().abilities),
        Err(Refusal::Busy)
    );
    assert_eq!(
        w.player().can_use(AbilityId::Blink, &w.tuning().abilities),
        Err(Refusal::Cooldown)
    );
    let mut body = Body::at(Vec3::new(0.0, 2.0, -10.5));
    let forward = PlayerIntent {
        forward_pressed: true,
        ..idle()
    };
    frame(&mut w, &wall, &mut body, forward, Vec3::NEG_Z);
    assert!(matches!(
        w.player().mode(),
        PlayerMode::Traverse {
            path: TraversePath::Mantle { .. },
            ..
        }
    ));

    let (_, mut w) = blink_outcome(&wall, aim_at(Vec3::new(0.0, 3.6, -11.0)));
    let crouch = PlayerIntent {
        locomotion: LocomotionInput {
            crouch: true,
            ..idle().locomotion
        },
        ..idle()
    };
    frame(&mut w, &wall, &mut body, crouch, Vec3::NEG_Z);
    assert_eq!(w.player().mode(), &PlayerMode::Ground);
}

/// Стена 4 м с балкой над кромкой снаружи (в 0,3–0,5 м от стены, на 0,4 м выше кромки): подъём
/// через неё закрыт, висящее тело она не задевает.
fn wall_under_beam() -> BoxWorld {
    ground()
        .with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0))
        .with_box(Vec3::new(-5.0, 4.4, -10.7), Vec3::new(5.0, 4.6, -10.5))
}

/// Рывок под закрытую кромку: мир в висе и тело в точке виса из плана рывка.
fn hang_under_beam() -> (World, Body) {
    let wall = wall_under_beam();
    let aim = aim_at(Vec3::new(0.0, 3.6, -11.0));
    let t = tuning();
    let rules = crate::traversal::player_rules(&t, false);
    let plan = crate::traversal::plan_blink(&wall, &rules, Vec3::ZERO, EYE, aim).expect("рывок");
    let (outcome, w) = blink_outcome(&wall, aim);
    assert_eq!(outcome, BlinkOutcome::Hang);
    assert_eq!(plan.outcome, BlinkOutcome::Hang, "{plan:?}");
    assert!(
        matches!(w.player().mode(), PlayerMode::Hang { .. }),
        "вис: {:?}",
        w.player().mode()
    );
    (w, Body::at(plan.feet))
}

fn crouch_intent() -> PlayerIntent {
    PlayerIntent {
        locomotion: LocomotionInput {
            crouch: true,
            ..idle().locomotion
        },
        ..idle()
    }
}

/// Вис под закрытой кромкой: рывок под кромку даёт вис; вперёд и прыжок не поднимают — герой
/// висит; присед — отпустить.
#[test]
fn hang_allowed_when_rise_blocked() {
    let wall = wall_under_beam();
    let (mut w, mut body) = hang_under_beam();
    let jump = PlayerIntent {
        locomotion: LocomotionInput {
            jump: true,
            ..idle().locomotion
        },
        ..idle()
    };
    let forward = PlayerIntent {
        forward_pressed: true,
        ..idle()
    };
    for intent in [forward, jump, forward] {
        frame(&mut w, &wall, &mut body, intent, Vec3::NEG_Z);
        assert!(
            matches!(w.player().mode(), PlayerMode::Hang { .. }),
            "подъёма нет: {:?}",
            w.player().mode()
        );
    }
    frame(&mut w, &wall, &mut body, crouch_intent(), Vec3::NEG_Z);
    assert_eq!(w.player().mode(), &PlayerMode::Ground, "спрыгнуть можно");
}

/// Присед вместе с «вперёд» под закрытой кромкой — спрыгнуть: подъёма нет, отпускание остаётся.
#[test]
fn crouch_with_forward_under_blocked_edge_lets_go() {
    let wall = wall_under_beam();
    let (mut w, mut body) = hang_under_beam();
    let both = PlayerIntent {
        forward_pressed: true,
        ..crouch_intent()
    };
    frame(&mut w, &wall, &mut body, both, Vec3::NEG_Z);
    assert_eq!(w.player().mode(), &PlayerMode::Ground, "спрыгнуть");
}

/// Заметность — по занятию: на ходу — модель передвижения, в пути и без управления — свои числа.
#[test]
fn exposure_follows_activity() {
    let t = tuning();
    let mut w = world();
    let mut body = Body::at(Vec3::ZERO);
    let f = frame(&mut w, &ground(), &mut body, idle(), Vec3::NEG_Z);
    assert_eq!(
        f.report.exposure,
        activity_exposure(&t.player, w.player().activity())
    );
    w.lock_player();
    let f = frame(&mut w, &ground(), &mut body, idle(), Vec3::NEG_Z);
    assert_eq!(f.report.exposure, t.player.exposure.locked);
    assert!(f.step.cues.reset_lean, "блокировка выпрямляет камеру");
    assert!(matches!(f.step.motion, PlayerMotion::Drift { .. }));
}

/// Неверное тело — явный отказ, а не шаг.
#[test]
fn non_finite_body_is_refused() {
    let mut w = world();
    let body = PlayerBody {
        feet: Vec3::NAN,
        velocity: Vec3::ZERO,
        on_floor: true,
        floor_normal: Vec3::Y,
    };
    assert!(w.player_step(idle(), body, DT, &ground()).is_err());
    let pose = PlayerPose {
        feet: Vec3::ZERO,
        eye: Vec3::INFINITY,
        aim: Vec3::NEG_Z,
    };
    assert!(w.report_player_pose(pose, DT, &ground()).is_err());
}

/// Отвергнутый шаг не оставляет отчёту прошлый кадр: нажатие не повторяется, шумы шага не звучат
/// второй раз, а отчёт без шага этого кадра — явная ошибка.
#[test]
fn report_without_its_step_is_refused_and_repeats_nothing() {
    let mut w = world();
    let victim = guard(&mut w, "victim", Vec3::new(0.0, 0.0, -2.0), Vec3::Z);
    let mut body = Body::at(Vec3::ZERO);
    frame(&mut w, &ground(), &mut body, press(), Vec3::NEG_Z);
    let bad = PlayerBody {
        feet: Vec3::NAN,
        velocity: Vec3::ZERO,
        on_floor: true,
        floor_normal: Vec3::Y,
    };
    assert!(w.player_step(press(), bad, DT, &ground()).is_err());
    let pose = PlayerPose {
        feet: Vec3::ZERO,
        eye: EYE,
        aim: Vec3::NEG_Z,
    };
    assert_eq!(
        w.report_player_pose(pose, DT, &ground()),
        Err(WorldError::PlayerNotStepped)
    );
    let tick = w.tick(TickDelta::unscaled(DT).expect("шаг"), &ground());
    assert!(tick.problems.is_empty());
    assert!(
        w.drain_events().is_empty(),
        "ни шума, ни отказа от прошлого кадра"
    );
    assert!(w.agents().get(victim).expect("агент").is_active());
}

/// насквозь через мир: намеченная жертва рядом на другой высоте — подсказка
/// `Blocked { HeightGap, below }` (ниже героя — удар сверху) и по истечении буфера событие
/// `TakedownRefused { HeightGap }`.
#[test]
fn height_gap_flows_from_hint_to_refusal_event() {
    let t = tuning().abilities.takedown;
    let near = t.engage_distance * 0.6;
    let gap = (t.max_height_delta + t.attempt_height_delta) * 0.5;
    for (rise, below) in [(gap, false), (-gap, true)] {
        let mut w = world();
        let victim = guard(&mut w, "victim", Vec3::new(0.0, rise, -near), Vec3::NEG_Z);
        let mut body = Body::at(Vec3::ZERO);
        let mut refusals = Vec::new();
        for k in 0..60 {
            let intent = if k == 0 { press() } else { idle() };
            let f = frame(&mut w, &ground(), &mut body, intent, Vec3::NEG_Z);
            assert_eq!(
                f.report.takedown,
                TakedownView::Blocked {
                    victim,
                    reason: TakedownBlock::HeightGap,
                    below,
                },
                "подсказка, перепад {rise}"
            );
            refusals.extend(f.events.into_iter().filter_map(|r| match r.event {
                WorldEvent::TakedownRefused { victim, reason } => Some((victim, reason)),
                _ => None,
            }));
        }
        assert_eq!(
            refusals,
            [(victim, TakedownBlock::HeightGap)],
            "перепад {rise}"
        );
    }
}

/// одно нажатие без устранения — ровно один отказ при любом шаге физики.
#[test]
fn one_press_is_one_refusal_at_any_step() {
    for dt in [1.0_f64 / 30.0, 1.0 / 60.0, 1.0 / 120.0] {
        let mut w = world();
        guard(&mut w, "victim", Vec3::new(0.0, 0.0, -2.0), Vec3::Z);
        let mut body = Body::at(Vec3::ZERO);
        let frames = (1.0 / dt).round() as usize;
        let refusals: usize = (0..frames)
            .map(|k| {
                let intent = if k == 0 { press() } else { idle() };
                let f = frame_at(&mut w, &ground(), &mut body, intent, Vec3::NEG_Z, dt);
                refusals(&f.events)
            })
            .sum();
        assert_eq!(refusals, 1, "шаг {dt}");
    }
}

/// Отрицательный шаг кадра — явная ошибка: он растил бы буфер нажатия и таймер блокировки.
#[test]
fn negative_step_is_refused() {
    let mut w = world();
    let body = PlayerBody {
        feet: Vec3::ZERO,
        velocity: Vec3::ZERO,
        on_floor: true,
        floor_normal: Vec3::Y,
    };
    assert!(matches!(
        w.player_step(idle(), body, -DT, &ground()),
        Err(WorldError::NegativeDelta { .. })
    ));
    w.player_step(idle(), body, DT, &ground()).expect("шаг");
    let pose = PlayerPose {
        feet: Vec3::ZERO,
        eye: EYE,
        aim: Vec3::NEG_Z,
    };
    assert!(matches!(
        w.report_player_pose(pose, -DT, &ground()),
        Err(WorldError::NegativeDelta { .. })
    ));
}

/// Действия кадра, которые не съел такт (мир не тактовал), устарели: следующий шаг их сбрасывает,
/// и шаг прошлой позы не звучит позже разом с новыми.
#[test]
fn actions_without_their_tick_are_dropped_by_next_step() {
    let mut w = world();
    let mut body = Body::at(Vec3::ZERO);
    // Разгон: дальше шаги идут через равные промежутки.
    for _ in 0..30 {
        frame(&mut w, &ground(), &mut body, walk_forward(), Vec3::NEG_Z);
    }
    // Полукадры без такта, пока не случится шаг с шумом.
    let mut stale = false;
    for _ in 0..120 {
        let (step, _) = player_half(
            &mut w,
            &ground(),
            &mut body,
            walk_forward(),
            Vec3::NEG_Z,
            DT,
        );
        if step.locomotion.and_then(|s| s.footstep_radius).is_some() {
            stale = true;
            break;
        }
    }
    assert!(stale, "шаг с шумом без такта");
    let f = frame(&mut w, &ground(), &mut body, walk_forward(), Vec3::NEG_Z);
    let fresh = usize::from(f.step.locomotion.and_then(|s| s.footstep_radius).is_some());
    let heard = f
        .events
        .iter()
        .filter(|r| {
            matches!(
                r.event,
                WorldEvent::Noise {
                    event: NoiseEvent::Footstep,
                    ..
                }
            )
        })
        .count();
    assert_eq!(heard, fresh, "звучат только шаги кадра этого такта");
}

/// Снимок HUD: перезарядка телепорта — та же доля, что в отчёте кадра; после рывка — с 1.
#[test]
fn hud_snapshot_follows_blink_cooldown() {
    let space = ground();
    let mut w = world();
    let mut body = Body::at(Vec3::ZERO);
    let aim = aim_at(Vec3::new(0.0, 0.0, -6.0));
    assert_eq!(w.hud_snapshot().blink_cooldown, 0.0, "до рывка готов");
    let held = PlayerIntent {
        blink_held: true,
        ..idle()
    };
    frame(&mut w, &space, &mut body, held, aim);
    frame(&mut w, &space, &mut body, idle(), aim);
    assert_eq!(
        w.hud_snapshot().blink_cooldown,
        1.0,
        "рывок — перезарядка с начала"
    );
    // Пока перезарядка идёт, отчёт кадра шлёт её долю; в кадр готовности — 0, дальше молчит.
    let mut frames = 0;
    while let Some(reported) = frame(&mut w, &space, &mut body, idle(), aim)
        .report
        .blink_cooldown
    {
        assert_eq!(w.hud_snapshot().blink_cooldown, reported);
        frames += 1;
        assert!(frames < 600, "перезарядка не кончилась");
    }
    assert!(frames > 1, "перезарядка шла несколько кадров");
    assert_eq!(w.hud_snapshot().blink_cooldown, 0.0, "телепорт готов");
}

/// Перезарядка в снимке — в [0, 1] и после горячей перезагрузки настроек (F6): остаток прежней
/// перезарядки больше новой полной не даёт долю больше 1.
#[test]
fn hud_cooldown_stays_within_unit_range_after_retune() {
    let space = ground();
    let mut w = world();
    let mut body = Body::at(Vec3::ZERO);
    let aim = aim_at(Vec3::new(0.0, 0.0, -6.0));
    let held = PlayerIntent {
        blink_held: true,
        ..idle()
    };
    frame(&mut w, &space, &mut body, held, aim);
    frame(&mut w, &space, &mut body, idle(), aim);
    let mut shorter = tuning();
    shorter.abilities.blink.cooldown /= 4.0;
    w.retune(Arc::new(shorter));
    assert_eq!(w.hud_snapshot().blink_cooldown, 1.0, "доля не больше 1");
    assert_eq!(
        w.player().cooldown_ratio(AbilityId::Takedown, 1.0),
        0.0,
        "у устранения перезарядки нет"
    );
}

/// Испытание «дойти до полосы» с условиями провала `fail`: полоса z −7…−1 лежит на пути рывка
/// вперёд из начала координат, прибытие — дальше неё.
fn strip_challenge(w: &World, fail: Vec<crate::level::FailWhen>) -> crate::challenge::Challenge {
    use crate::challenge::{Challenge, ChallengeRules};
    use crate::level::{Limits, ScoreFile};
    use crate::mission::{Area, Goal, Mission, ObjectiveDef};

    let area = Area {
        id: ContentId::new("strip"),
        min: Vec3::new(-1.0, -1.0, -7.0),
        max: Vec3::new(1.0, 3.0, -1.0),
    };
    Challenge {
        id: ContentId::new("dash"),
        mission: Mission {
            id: ContentId::new("dash"),
            objectives: vec![ObjectiveDef {
                id: ContentId::new("cross"),
                required: true,
                requires: Vec::new(),
                goal: Goal::Reach { area },
            }],
            triggers: Vec::new(),
        },
        seed: w.seed(),
        rules: ChallengeRules {
            limits: Limits {
                time_s: 60.0,
                blinks: None,
                wasted_presses: None,
                takedowns: None,
            },
            fail,
            score: ScoreFile {
                base: 0.0,
                terms: Vec::new(),
            },
        },
    }
}

/// Рывок сквозь полосу: итог испытания и где оказались ступни.
fn blink_through_strip(
    space: &BoxWorld,
    aim: Vec3,
    fail: Vec<crate::level::FailWhen>,
) -> (WorldEvent, Body) {
    let mut w = world();
    let challenge = strip_challenge(&w, fail);
    w.start_challenge(challenge).expect("старт");
    let mut body = Body::at(Vec3::ZERO);
    let held = PlayerIntent {
        blink_held: true,
        ..idle()
    };
    frame(&mut w, space, &mut body, held, aim);
    for _ in 0..60 {
        let f = frame(&mut w, space, &mut body, idle(), aim);
        let finished = f
            .events
            .into_iter()
            .find(|r| matches!(r.event, WorldEvent::ChallengeFinished { .. }));
        if let Some(r) = finished {
            return (r.event, body);
        }
    }
    panic!("итога нет");
}

/// Испытание (И3): тело пролетает область цели по пути рывка — успех ждёт прибытия, и рывок
/// успевает попасть в счётчики (`blinks`, исходы) раньше итога.
#[test]
fn challenge_success_waits_for_blink_arrival_and_counts_it() {
    let (event, body) =
        blink_through_strip(&ground(), aim_at(Vec3::new(0.0, 0.0, -8.0)), Vec::new());
    let WorldEvent::ChallengeFinished {
        success, metrics, ..
    } = event
    else {
        unreachable!()
    };
    assert!(success);
    assert_eq!(metrics.blinks, 1, "рывок через область посчитан");
    assert_eq!(metrics.blink_outcomes.stand, 1);
    assert!(body.feet.z < -6.0, "итог — по прибытии: {:?}", body.feet);
}

/// Рывок пролетает область цели и кончается падением: пока рывок шёл, успеха не было, а в такте
/// прибытия провал «исход fall» сильнее выполненной миссии.
#[test]
fn blink_through_goal_that_ends_in_fall_fails() {
    let cliff = BoxWorld::default()
        .with_box(Vec3::new(-50.0, -1.0, -1.0), Vec3::new(50.0, 0.0, 50.0))
        .with_box(Vec3::new(-50.0, -11.0, -50.0), Vec3::new(50.0, -10.0, -1.0));
    let fall = crate::level::FailWhen::BlinkOutcome {
        outcome: BlinkOutcome::Fall,
    };
    let (event, _) = blink_through_strip(&cliff, Vec3::NEG_Z, vec![fall]);
    let WorldEvent::ChallengeFinished {
        success,
        end,
        metrics,
        ..
    } = event
    else {
        unreachable!()
    };
    assert!(!success);
    assert_eq!(end.key(), "blink_fall");
    assert_eq!(metrics.blink_outcomes.fall, 1);
}

/// И3: после первого рывка игрок отпускает вис и встаёт на землю старта — провал
/// `landed_low` (не только исход рывка `fall`).
#[test]
fn letting_go_of_hang_onto_start_ground_fails_landed_low() {
    let wall = ground().with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, 4.0, -11.0));
    let mut w = world();
    let low = crate::level::FailWhen::LandedLow { above_start: 0.5 };
    let mut challenge = strip_challenge(&w, vec![low]);
    if let crate::mission::Goal::Reach { area } = &mut challenge.mission.objectives[0].goal {
        area.min = Vec3::new(40.0, 0.0, 40.0);
        area.max = Vec3::new(41.0, 3.0, 41.0);
    }
    w.start_challenge(challenge).expect("старт");
    let mut body = Body::at(Vec3::ZERO);
    let aim = aim_at(Vec3::new(0.0, 3.6, -11.0));
    frame(&mut w, &wall, &mut body, idle(), aim);
    let held = PlayerIntent {
        blink_held: true,
        ..idle()
    };
    frame(&mut w, &wall, &mut body, held, aim);
    for _ in 0..60 {
        frame(&mut w, &wall, &mut body, idle(), aim);
        if matches!(w.player().mode(), PlayerMode::Hang { .. }) {
            break;
        }
    }
    assert!(matches!(w.player().mode(), PlayerMode::Hang { .. }), "вис");
    assert!(
        w.challenge().is_some_and(|c| !c.is_finished()),
        "вис — не провал"
    );
    let mut crouch = idle();
    crouch.locomotion.crouch = true;
    let mut end = None;
    for _ in 0..120 {
        let f = frame(&mut w, &wall, &mut body, crouch, aim);
        end = f.events.into_iter().find_map(|r| match r.event {
            WorldEvent::ChallengeFinished { end, .. } => Some(end),
            _ => None,
        });
        if end.is_some() {
            break;
        }
    }
    assert_eq!(end.map(|e| e.key()).as_deref(), Some("landed_low"));
}

/// Кадр в «движке» с полом `floor`: опора — высота пола под ступнями, тело на неё ложится. Нужен,
/// чтобы после подъёма на уступ тело стояло на его верху, а не проваливалось к y = 0.
fn frame_on(
    w: &mut World,
    space: &BoxWorld,
    body: &mut Body,
    intent: PlayerIntent,
    aim: Vec3,
    floor: impl Fn(Vec3) -> f32,
) -> Vec<EventRecord> {
    let under = floor(body.feet);
    let state = PlayerBody {
        feet: body.feet,
        velocity: body.velocity,
        on_floor: body.feet.y <= under + 1e-3,
        floor_normal: Vec3::Y,
    };
    let step = w.player_step(intent, state, DT, space).expect("шаг игрока");
    match step.motion {
        PlayerMotion::Walk { velocity, .. } | PlayerMotion::Drift { velocity } => {
            body.velocity = velocity;
            body.feet += velocity * DT as f32;
            let under = floor(body.feet);
            if body.feet.y < under {
                body.feet.y = under;
                body.velocity.y = 0.0;
            }
        }
        PlayerMotion::Place { feet } => body.feet = feet,
        PlayerMotion::Still => {}
    }
    if let Some(velocity) = step.cues.velocity {
        body.velocity = velocity;
    }
    let pose = PlayerPose {
        feet: body.feet,
        eye: body.feet + EYE,
        aim,
    };
    let report = w.report_player_pose(pose, DT, space).expect("отчёт тела");
    if let Some(velocity) = report.cues.velocity {
        body.velocity = velocity;
    }
    let tick = w.tick(TickDelta::unscaled(DT).expect("шаг"), space);
    assert!(tick.problems.is_empty(), "проблемы такта: {tick:?}");
    w.drain_events()
}

/// насквозь через мир: рывок в вис на стене 4 м и подъём из этого виса — это «рывок», а не
/// подъём пешком: `mantles` и `climb_height_m` остаются 0, хотя тело стоит на 4 м выше старта.
#[test]
fn blink_to_hang_then_mantle_is_not_climb_without_blink() {
    const TOP: f32 = 4.0;
    let wall = ground().with_box(Vec3::new(-5.0, 0.0, -16.0), Vec3::new(5.0, TOP, -11.0));
    let floor = |p: Vec3| {
        let on_wall = (-5.0..=5.0).contains(&p.x) && (-16.0..=-11.0).contains(&p.z);
        if on_wall && p.y >= TOP - 0.5 {
            TOP
        } else {
            0.0
        }
    };
    let mut w = world();
    let mut challenge = strip_challenge(&w, Vec::new());
    if let crate::mission::Goal::Reach { area } = &mut challenge.mission.objectives[0].goal {
        area.min = Vec3::new(40.0, 0.0, 40.0);
        area.max = Vec3::new(41.0, 3.0, 41.0);
    }
    w.start_challenge(challenge).expect("старт");
    let mut body = Body::at(Vec3::ZERO);
    let aim = aim_at(Vec3::new(0.0, 3.6, -11.0));
    frame_on(&mut w, &wall, &mut body, idle(), aim, floor);
    let held = PlayerIntent {
        blink_held: true,
        ..idle()
    };
    frame_on(&mut w, &wall, &mut body, held, aim, floor);
    for _ in 0..60 {
        frame_on(&mut w, &wall, &mut body, idle(), aim, floor);
        if matches!(w.player().mode(), PlayerMode::Hang { .. }) {
            break;
        }
    }
    assert!(
        matches!(w.player().mode(), PlayerMode::Hang { .. }),
        "вис после рывка"
    );
    let forward = PlayerIntent {
        forward_pressed: true,
        ..idle()
    };
    frame_on(&mut w, &wall, &mut body, forward, Vec3::NEG_Z, floor);
    for _ in 0..120 {
        frame_on(&mut w, &wall, &mut body, idle(), Vec3::NEG_Z, floor);
    }
    assert_eq!(w.player().mode(), &PlayerMode::Ground, "подъём кончился");
    assert!(
        (body.feet.y - TOP).abs() < 0.05,
        "стоит на верху стены: {:?}",
        body.feet
    );
    let state = w.challenge().expect("испытание идёт");
    assert!(!state.is_finished(), "итога нет");
    let m = state.metrics();
    assert_eq!(m.blinks, 1);
    assert_eq!(m.mantles, 0, "подъём из виса после рывка — не пешком");
    assert_eq!(m.climb_height_m, 0.0, "высота рывка и подъёма из его виса");
}
