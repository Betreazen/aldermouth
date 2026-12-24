//! `facing` точки маршрута: на подходе — лицом по ходу, после остановки — поворот к `facing`
//! с обычной скоростью поворота; поворот входит в стоянку, расписание не меняется.
//!
//! Движок здесь — простая модель исполнителя Godot (`guard.gd`): идёт по прямой к `move_target` и
//! поворачивается к `look_at` (или по ходу) не быстрее `turn_speed` намерения.

use glam::{Vec2, Vec3};

use super::*;
use crate::awareness::{AwarenessModel, AwarenessSnapshot, AwarenessState};
use crate::test_support::tuning;

/// Шаг кадра Godot.
const DT: f32 = 1.0 / 60.0;

fn behaviour(archetype: &str) -> BehaviourProfile {
    tuning().guards.behaviours[archetype].clone()
}

fn point(position: Vec3, wait: f32, facing: Option<Vec2>) -> PatrolPoint {
    PatrolPoint {
        position,
        wait,
        facing,
    }
}

/// Направление взгляда на плане `[x, z]` по углу рыскания Godot (`atan2(-x, -z)`).
fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

fn angle_deg(a: Vec2, b: Vec2) -> f32 {
    a.angle_to(b).abs().to_degrees()
}

/// Один кадр модели движка: где стоит, куда смотрит.
struct Body {
    position: Vec3,
    heading: Vec2,
}

impl Body {
    fn apply(&mut self, intent: &GuardIntent) {
        let mut moved = Vec2::ZERO;
        if let Some(target) = intent.move_target {
            let to = flat(target - self.position);
            let step = (intent.speed * DT).min(to.length());
            moved = to.normalize_or_zero() * step;
            self.position += Vec3::new(moved.x, 0.0, moved.y);
        }
        let want = intent
            .look_at
            .map_or(moved, |p| flat(p - self.position))
            .normalize_or_zero();
        if want == Vec2::ZERO {
            return;
        }
        let max = intent.turn_speed.to_radians() * DT;
        let turn = self.heading.angle_to(want).clamp(-max, max);
        self.heading = Vec2::from_angle(turn).rotate(self.heading);
    }
}

/// Кадр прогона: намерение и тело после его исполнения.
struct Frame {
    intent: GuardIntent,
    position: Vec3,
    heading: Vec2,
}

/// Прогон спокойного охранника `frames` кадров.
fn run(b: &BehaviourProfile, route: Vec<PatrolPoint>, mut body: Body, frames: usize) -> Vec<Frame> {
    let mut brain = GuardBrain::new(route, body.position, 7);
    let calm = AwarenessModel::new().snapshot();
    drive(b, &mut brain, &mut body, calm, frames)
}

/// `frames` кадров мозга с осведомлённостью `awareness`; тело исполняет намерения.
fn drive(
    b: &BehaviourProfile,
    brain: &mut GuardBrain,
    body: &mut Body,
    awareness: AwarenessSnapshot,
    frames: usize,
) -> Vec<Frame> {
    (0..frames)
        .map(|_| {
            let input = BrainInput {
                awareness,
                position: body.position,
                reached_target: false,
                dt: DT,
            };
            let intent = brain.think(b, &input);
            body.apply(&intent);
            Frame {
                intent,
                position: body.position,
                heading: body.heading,
            }
        })
        .collect()
}

/// Допуск взгляда тела после схождения поворота, °.
const SETTLED_DEG: f32 = 1.0;

/// Направление взгляда мозга на плане от положения тела; `None` — взгляда нет.
fn look_dir(f: &Frame) -> Option<Vec2> {
    f.intent.look_at.map(|p| flat(p - f.position).normalize())
}

/// Осведомлённость в состоянии `state` с фокусом `focus` (новый фокус и новая тревога).
fn aware(state: AwarenessState, focus: Vec3) -> AwarenessSnapshot {
    let mut s = AwarenessModel::new().snapshot();
    s.state = state;
    s.focus = Some(focus);
    s.focus_revision = 1;
    s.alarm_revision = 1;
    s
}

/// Кадры, в которых охранник стоит (нет цели движения).
fn standing(frames: &[Frame]) -> Vec<usize> {
    (0..frames.len())
        .filter(|&i| frames[i].intent.move_target.is_none())
        .collect()
}

/// Маршрут: старт в (0, 0, 0), стоянка 0,5 с; точка с `facing` в 10 м на −Z, стоянка `wait`.
fn two_points(wait: f32, facing: Option<Vec2>) -> Vec<PatrolPoint> {
    vec![
        point(Vec3::ZERO, 0.5, None),
        point(Vec3::new(0.0, 0.0, -10.0), wait, facing),
    ]
}

fn start() -> Body {
    Body {
        position: Vec3::ZERO,
        heading: Vec2::NEG_Y,
    }
}

/// Кадры второй стоянки (после подхода к точке в 10 м).
fn second_stop(frames: &[Frame]) -> Vec<usize> {
    standing(frames)
        .into_iter()
        .filter(|&i| frames[i].position.z < -5.0)
        .collect()
}

#[test]
fn guard_turns_to_facing_after_stop_and_holds_it() {
    let b = behaviour("guard");
    let east = Vec2::X;
    let frames = run(&b, two_points(3.0, Some(east)), start(), 60 * 12);
    let stop = second_stop(&frames);
    assert!(!stop.is_empty(), "охранник дошёл до точки и встал");
    let arrival = stop[0];

    for f in frames[..arrival]
        .iter()
        .filter(|f| f.intent.move_target.is_some())
    {
        assert_eq!(f.intent.look_at, None, "на подходе — лицом по ходу");
    }
    // Поворот на 90° при 300°/с — 0,3 с; дальше охранник стоит лицом на `facing`.
    let turn_frames = (90.0 / b.turn_speed_deg / DT).ceil() as usize;
    for &i in &stop {
        let look = frames[i]
            .intent
            .look_at
            .expect("на стоянке с facing мозг даёт взгляд");
        let dir = flat(look - frames[i].position).normalize();
        assert!(
            angle_deg(dir, east) < 1e-3,
            "кадр {i}: взгляд мозга — на facing"
        );
        assert_eq!(
            frames[i].intent.turn_speed, b.turn_speed_deg,
            "скорость поворота патруля"
        );
        if i > arrival + turn_frames {
            let off = angle_deg(frames[i].heading, east);
            assert!(off < SETTLED_DEG, "кадр {i}: отклонение {off}° от facing");
        }
    }
}

#[test]
fn guard_without_facing_waits_as_before() {
    let b = behaviour("guard");
    let frames = run(&b, two_points(3.0, None), start(), 60 * 12);
    let stop = second_stop(&frames);
    assert!(!stop.is_empty(), "охранник дошёл до точки и встал");
    let arrived_heading = frames[stop[0]].heading;
    for &i in &stop {
        assert_eq!(
            frames[i].intent.look_at, None,
            "без facing мозг взгляда не задаёт"
        );
        assert_eq!(
            frames[i].heading, arrived_heading,
            "стоит лицом туда, куда пришёл"
        );
    }
}

#[test]
fn facing_does_not_change_schedule() {
    let b = behaviour("guard");
    let targets = |frames: &[Frame]| -> Vec<Option<Vec3>> {
        frames.iter().map(|f| f.intent.move_target).collect()
    };
    // Длинная стоянка и короче разворота (0,3 с при 0,6 с на 180°).
    for (wait, facing) in [(3.0, Vec2::X), (0.3, Vec2::Y)] {
        let with = run(&b, two_points(wait, Some(facing)), start(), 60 * 20);
        let without = run(&b, two_points(wait, None), start(), 60 * 20);
        assert_eq!(
            targets(&with),
            targets(&without),
            "стоянка {wait} с: поворот входит в стоянку"
        );
    }
}

#[test]
fn short_wait_leaves_before_turn_completes() {
    let b = behaviour("guard");
    // Разворот на 180° — 0,6 с, стоянка 0,3 с: уходит по расписанию, не довернув.
    let back = Vec2::Y;
    let wait = 0.3;
    let frames = run(&b, two_points(wait, Some(back)), start(), 60 * 8);
    let stop = second_stop(&frames);
    assert!(!stop.is_empty(), "охранник дошёл до точки и встал");
    let last = *stop.last().unwrap_or(&0);
    let expected = (wait / DT).ceil() as usize;
    assert!(
        stop.len().abs_diff(expected) <= 1,
        "стоянка {} кадров, по расписанию ≈ {expected}",
        stop.len()
    );
    let leaving = &frames[last + 1];
    assert_eq!(
        leaving.intent.move_target,
        Some(Vec3::ZERO),
        "ушёл к следующей точке"
    );
    assert_eq!(leaving.intent.look_at, None, "уходя — лицом по ходу");
    let off = angle_deg(frames[last].heading, back);
    assert!(off > b.turn_speed_deg * DT, "не довернул: осталось {off}°");
}

#[test]
fn first_point_facing_applies_on_its_wait() {
    let b = behaviour("guard");
    let west = Vec2::NEG_X;
    let route = vec![
        point(Vec3::ZERO, 2.0, Some(west)),
        point(Vec3::new(0.0, 0.0, -10.0), 0.5, None),
    ];
    let frames = run(&b, route, start(), 60);
    assert!(
        frames[0].intent.move_target.is_none(),
        "стоит в первой точке"
    );
    assert!(
        frames[0].intent.look_at.is_some(),
        "с первого кадра смотрит на facing"
    );
    let off = angle_deg(frames[59].heading, west);
    assert!(off < SETTLED_DEG, "через 1 с повернулся на facing: {off}°");
}

#[test]
fn post_keeps_facing_between_zero_waits() {
    let b = behaviour("guard");
    let north = Vec2::NEG_Y;
    let route = vec![point(Vec3::ZERO, 0.0, Some(north))];
    let body = Body {
        position: Vec3::ZERO,
        heading: Vec2::X,
    };
    let frames = run(&b, route, body, 120);
    for (i, f) in frames.iter().enumerate() {
        assert_eq!(look_dir(f), Some(north), "кадр {i}: пост смотрит на facing");
    }
    // Кадр ухода от поста: стоянка 0 с кончилась, цель — своя же точка; стоянки уже нет, и
    // взгляд держит дистанция до точки.
    let leaving: Vec<&Frame> = frames
        .iter()
        .filter(|f| f.intent.move_target == Some(Vec3::ZERO))
        .collect();
    assert!(
        !leaving.is_empty(),
        "между стоянками пост «уходит» к своей точке"
    );
    for f in leaving {
        assert_eq!(
            look_dir(f),
            Some(north),
            "и на кадре ухода смотрит на facing"
        );
    }
    let off = angle_deg(frames[119].heading, north);
    assert!(off < SETTLED_DEG, "пост повернулся на facing: {off}°");
}

#[test]
fn target_turns_at_its_own_speed() {
    let b = behaviour("noble");
    assert!(
        b.turn_speed_deg < behaviour("guard").turn_speed_deg,
        "цель поворачивает медленнее"
    );
    let frames = run(&b, two_points(3.0, Some(Vec2::X)), start(), 60 * 16);
    let stop = second_stop(&frames);
    assert!(!stop.is_empty(), "цель дошла до точки и встала");
    assert_eq!(frames[stop[0]].intent.turn_speed, b.turn_speed_deg);
}

fn calm(position: Vec3, reached_target: bool) -> BrainInput {
    BrainInput {
        awareness: AwarenessModel::new().snapshot(),
        position,
        reached_target,
        dt: DT,
    }
}

#[test]
fn stale_reached_flag_does_not_face_next_point() {
    // Движок ещё держит «дошёл» от прошлой цели, а стоянка в A кончилась: следующая точка B
    // далеко, и её facing не должен дёрнуть охранника на выходе из A.
    let b = behaviour("guard");
    let a = Vec3::ZERO;
    let route = vec![
        point(a, 0.1, None),
        point(Vec3::new(0.0, 0.0, -10.0), 1.0, Some(Vec2::X)),
    ];
    let mut brain = GuardBrain::new(route, a, 7);
    let mut leaving = None;
    for _ in 0..30 {
        let intent = brain.think(&b, &calm(a, true));
        if intent.move_target.is_some() {
            leaving = Some(intent);
            break;
        }
    }
    let leaving = leaving.expect("стоянка в A кончилась");
    assert_eq!(leaving.look_at, None, "уходя к B — лицом по ходу");
}

/// Возврат на маршрут издалека после цели `state`: на подходе к ближайшей точке взгляда нет,
/// у точки — `facing`, и тело сходится к нему.
fn returns_and_faces(state: AwarenessState, expected: GuardMode) {
    let b = behaviour("guard");
    let at = Vec3::new(0.0, 0.0, -10.0);
    let east = Vec2::X;
    let route = vec![point(Vec3::ZERO, 1.0, None), point(at, 3.0, Some(east))];
    let mut brain = GuardBrain::new(route, Vec3::ZERO, 7);
    // Чужая цель застала охранника в 6 м от точки с facing (ближайшей).
    let mut body = Body {
        position: Vec3::new(6.0, 0.0, -10.0),
        heading: Vec2::Y,
    };
    let away = BrainInput {
        awareness: aware(state, Vec3::new(8.0, 0.0, -10.0)),
        ..calm(body.position, false)
    };
    assert_eq!(brain.think(&b, &away).mode, expected, "сначала чужая цель");
    let calm_now = AwarenessModel::new().snapshot();
    let frames = drive(&b, &mut brain, &mut body, calm_now, 60 * 8);
    let arrival = frames
        .iter()
        .position(|f| f.intent.move_target.is_none())
        .expect("вернулся и встал в точке");
    assert!(arrival > 0, "шёл к точке издалека");
    for f in &frames[..arrival] {
        assert_eq!(f.intent.mode, GuardMode::Return, "идёт обратно на маршрут");
        assert_eq!(f.intent.look_at, None, "на подходе — лицом по ходу");
    }
    assert_eq!(
        look_dir(&frames[arrival]),
        Some(east),
        "у точки — взгляд на facing"
    );
    let settled = angle_deg(frames[arrival + 60].heading, east);
    assert!(settled < SETTLED_DEG, "повернулся на facing: {settled}°");
}

#[test]
fn return_after_chase_faces_point_on_arrival() {
    returns_and_faces(AwarenessState::Alerted, GuardMode::Chase);
}

#[test]
fn return_after_search_faces_point_on_arrival() {
    returns_and_faces(AwarenessState::Searching, GuardMode::Search);
}

#[test]
fn other_goals_override_facing() {
    // Охранник стоит у точки с facing; любая цель, кроме распорядка, смотрит по-своему: намерение
    // то же, что у охранника без facing.
    let b = behaviour("guard");
    let at = Vec3::ZERO;
    let route = |facing| {
        vec![
            point(at, 30.0, facing),
            point(Vec3::new(0.0, 0.0, -10.0), 1.0, None),
        ]
    };
    for state in [
        AwarenessState::Suspicious,
        AwarenessState::Alerted,
        AwarenessState::Searching,
    ] {
        let mut with = GuardBrain::new(route(Some(Vec2::X)), at, 7);
        let mut without = GuardBrain::new(route(None), at, 7);
        for _ in 0..10 {
            with.think(&b, &calm(at, false));
            without.think(&b, &calm(at, false));
        }
        let facing_look = with.think(&b, &calm(at, false)).look_at;
        without.think(&b, &calm(at, false));
        assert!(
            facing_look.is_some(),
            "{state:?}: до тревоги смотрит на facing"
        );
        let input = BrainInput {
            awareness: aware(state, Vec3::new(3.0, 0.0, 4.0)),
            ..calm(at, false)
        };
        for k in 0..60 {
            let got = with.think(&b, &input);
            assert_eq!(got, without.think(&b, &input), "{state:?}, кадр {k}");
            assert_ne!(got.mode, GuardMode::Patrol, "{state:?}: цель не распорядок");
            assert_ne!(got.look_at, facing_look, "{state:?}, кадр {k}: не facing");
        }
    }
}

#[test]
fn last_to_first_point_keeps_each_facing() {
    // Круг A → B → A: у обеих точек facing; уходя из B к первой точке — по ходу.
    let b = behaviour("guard");
    let (west, east) = (Vec2::NEG_X, Vec2::X);
    let b_at = Vec3::new(0.0, 0.0, -10.0);
    let route = vec![
        point(Vec3::ZERO, 1.0, Some(west)),
        point(b_at, 1.0, Some(east)),
    ];
    let frames = run(&b, route, start(), 60 * 20);
    let at_a = |f: &Frame| f.position.z > -5.0;
    let b_stop_start = standing(&frames)
        .into_iter()
        .find(|&i| !at_a(&frames[i]))
        .expect("стоял в B");
    let b_stop_end = (b_stop_start..frames.len())
        .take_while(|&i| frames[i].intent.move_target.is_none())
        .last()
        .unwrap_or(b_stop_start);
    assert_eq!(look_dir(&frames[b_stop_end]), Some(east), "в B — facing B");
    let back_at_a = (b_stop_end + 1..frames.len())
        .find(|&i| frames[i].intent.move_target.is_none())
        .expect("вернулся в A");
    for f in &frames[b_stop_end + 1..back_at_a] {
        assert_eq!(f.intent.look_at, None, "из B в A — лицом по ходу");
    }
    let second = (back_at_a..frames.len())
        .take_while(|&i| frames[i].intent.move_target.is_none())
        .collect::<Vec<_>>();
    for &i in &second {
        assert_eq!(
            look_dir(&frames[i]),
            Some(west),
            "кадр {i}: в A снова facing A"
        );
    }
    let last = *second.last().unwrap_or(&back_at_a);
    let settled = angle_deg(frames[last].heading, west);
    assert!(settled < SETTLED_DEG, "в A повернулся на запад: {settled}°");
}

#[test]
fn coincident_points_switch_facing_on_leaving_frame() {
    // Две точки в одном месте: на кадре ухода из первой цель — вторая (та же точка), взгляд уже на
    // её facing; со следующего кадра идёт её стоянка.
    let b = behaviour("guard");
    let route = vec![
        point(Vec3::ZERO, 0.5, Some(Vec2::X)),
        point(Vec3::ZERO, 0.5, Some(Vec2::NEG_X)),
        point(Vec3::new(0.0, 0.0, -10.0), 0.5, None),
    ];
    let frames = run(&b, route, start(), 60 * 2);
    assert_eq!(look_dir(&frames[0]), Some(Vec2::X), "стоянка первой точки");
    let leave = frames
        .iter()
        .position(|f| f.intent.move_target.is_some())
        .expect("стоянка первой точки кончилась");
    assert_eq!(
        frames[leave].intent.move_target,
        Some(Vec3::ZERO),
        "цель — вторая точка"
    );
    assert_eq!(
        look_dir(&frames[leave]),
        Some(Vec2::NEG_X),
        "взгляд — facing второй"
    );
    assert_eq!(frames[leave + 1].intent.move_target, None, "стоянка второй");
    assert_eq!(look_dir(&frames[leave + 1]), Some(Vec2::NEG_X));
}

#[test]
fn zero_wait_on_route_gives_one_facing_frame() {
    // Проходная точка с facing и стоянкой 0 с: один кадр взгляда, потом уход по ходу.
    let b = behaviour("guard");
    let c_at = Vec3::new(10.0, 0.0, -10.0);
    let route = vec![
        point(Vec3::ZERO, 0.5, None),
        point(Vec3::new(0.0, 0.0, -10.0), 0.0, Some(Vec2::X)),
        point(c_at, 0.5, None),
    ];
    let frames = run(&b, route, start(), 60 * 12);
    let looks: Vec<usize> = (0..frames.len())
        .filter(|&i| frames[i].intent.look_at.is_some())
        .collect();
    assert_eq!(looks.len(), 1, "один кадр взгляда: {looks:?}");
    let i = looks[0];
    assert_eq!(frames[i].intent.move_target, None, "кадр прибытия");
    assert_eq!(
        frames[i + 1].intent.move_target,
        Some(c_at),
        "сразу уходит к следующей"
    );
    assert_eq!(frames[i + 1].intent.look_at, None, "уходя — лицом по ходу");
}
