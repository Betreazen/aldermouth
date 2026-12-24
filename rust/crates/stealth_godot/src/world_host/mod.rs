//! `WorldHost` — узел, который держит мир ядра ([`World`]) и тактует его в каждом физическом
//! кадре. Охрана — агенты мира: восприятие и мозг считает ядро, `Guard` в
//! Godot исполняет команду агента (`agent_command`). Игрок — тоже часть мира: `player_step` и
//! `report_player_pose` до такта, `Player` исполняет итог.
//!
//! Каналы:
//! - пакет поз — `report_agent_pose`, `report_target` в начале кадра (`WorldPoses`, −4);
//! - кадр игрока — `player_step`, `report_player_pose` (`Player`, −3), его действия — в такте кадра;
//! - команды — `push(Dictionary)`, ядро применяет их в начале следующего такта;
//! - события — `drain_events() -> Array[Dictionary]` после такта, их забирает `EventRouter`;
//! - команда агенту на кадр — `agent_command(agent)`, отладочный снимок — `agent_snapshot(agent)`;
//! - двери уровня и ключи охраны — `add_door`, `give_key`, `door_status` (`doors.rs`);
//! - миссия уровня — `start_mission(LevelData)`, события целей и итога (`mission.rs`, М17);
//! - снимок HUD — `hud_snapshot()` раз в кадр (`hud.rs`).
//!
//! Поле `kind` словаря — константа класса (`CMD_*`, `EV_*`), вид шума — `NOISE_*`, класс —
//! `THREAT_*`, осведомлённость — `AWARENESS_*`, причина отказа устранения — `TakedownSolver.BLOCK_*`.
//!
//! Порядок в кадре задаёт `process_physics_priority`: `WorldPoses` (−4) → `Player` (−3) →
//! `WorldHost` (−2) → `EventRouter` (−1) → охрана и остальные узлы.
//!
//! Повторный вход: такт мира не вызывает GDScript, а методы узла только читают или кладут данные,
//! поэтому обработчики событий роутера могут звать `WorldHost` свободно.

mod dict;
mod doors;
mod hud;
mod interact;
mod mission;

use std::collections::BTreeSet;
use std::sync::Arc;

use godot::classes::{INode, Node, Node3D};
use godot::prelude::*;
use stealth_core::abilities::AbilityId;
use stealth_core::activity::PlayerActivity;
use stealth_core::ai::brain::PatrolPoint;
use stealth_core::awareness::AwarenessState;
use stealth_core::glam::Vec2;
use stealth_core::locomotion::{FallDamage, Gait};
use stealth_core::noise::{NoiseEvent, NoiseThreat};
use stealth_core::perception::system::PerceptionProblem;
use stealth_core::vision::Eye;
use stealth_core::world::{
    AgentCommand, AgentPose, ArchetypeId, ContentId, DownKind, EventRecord, PlayerMode, PlayerPose,
    Pose, RunSeed, TargetKey, TickDelta, TickProblem, World, WorldError,
};

use self::dict::{
    Refusal, agent_index, codes, command_to_dictionary, parse_command, record_to_dictionary,
    snapshot_to_dictionary,
};
use crate::config::GameConfig;
use crate::convert::to_vec3;
use crate::player_frame::{PlayerReportView, PlayerStepInput, PlayerStepView, motion};
use crate::traversal::GodotSpace;

/// Зерно забега. Правила охраны берут случайность из потоков агентов (`ContentId`); зерно из
/// сохранения и трека придёт с ними.
const RUN_SEED: RunSeed = RunSeed(0);

/// Потолок очереди событий, которые ждут `drain_events`. В игре `EventRouter` забирает очередь
/// каждый кадр и она не копится; потолок — предохранитель на случай, когда забирать некому (стенд
/// без роутера): при десятках событий в секунду это больше минуты игры. Сверх потолка старые
/// события отбрасываются, ошибка пишется один раз.
const PENDING_EVENTS_CAP: usize = 4096;

/// Ключ цели игрока в `report_target`; неотрицательный ключ — тело агента с этим индексом.
const PLAYER_TARGET_KEY: i64 = -1;

/// Заметность игрока до первого отчёта тела — та, с которой начинает его цель восприятия
/// (`Player.INITIAL_EXPOSURE`).
const INITIAL_EXPOSURE: f32 = 1.0;

#[derive(GodotClass)]
#[class(init, base = Node)]
pub struct WorldHost {
    base: Base<Node>,
    config: Option<Gd<GameConfig>>,
    /// Слои физики, которые перекрывают обзор охраны.
    #[export(flags_3d_physics)]
    vision_mask: u32,
    /// Слои физики, которые глушат звук по пути к уху.
    #[export(flags_3d_physics)]
    hearing_mask: u32,
    /// Лучи восприятия: строятся заново, только когда сменились пространство физики или маски.
    lines: Option<LineSpace>,
    world: Option<World>,
    /// События после такта; их забирает `drain_events` (`EventRouter` — каждый кадр).
    outbox: Vec<EventRecord>,
    /// Ошибки, уже выведенные в лог: в горячем цикле каждая пишется один раз.
    reported: BTreeSet<String>,
    /// Тело игрока для запросов шага (уступы, телепорт, выбор жертвы): узел, маски, исключения.
    player: Option<PlayerSpace>,
    /// Заметность из последнего удачного отчёта тела: её же получает отчёт с ошибкой входа.
    #[init(val = INITIAL_EXPOSURE)]
    last_exposure: f32,
}

#[godot_api]
impl INode for WorldHost {
    fn physics_process(&mut self, delta: f64) {
        if self.world.is_none() {
            return;
        }
        self.refresh_tuning();
        let dt = match TickDelta::unscaled(delta) {
            Ok(dt) => dt,
            Err(e) => {
                self.report_once(format!("WorldHost: {e}"));
                return;
            }
        };
        let Some(lines) = self.line_space() else {
            self.report_once("WorldHost: нет пространства физики (узел вне дерева 3D)".to_owned());
            return;
        };
        let Some(world) = self.world.as_mut() else {
            return;
        };
        let report = world.tick(dt, &lines.space);
        let records = world.drain_events();
        self.lines = Some(lines);
        for problem in report.problems {
            self.report_once_as(problem_key(&problem), format!("WorldHost: {problem}"));
        }
        self.outbox.extend(records);
        if drop_oldest(&mut self.outbox, PENDING_EVENTS_CAP) > 0 {
            self.report_once(format!(
                "WorldHost: события никто не забирает (drain_events) — старые отброшены, \
                 в очереди не больше {PENDING_EVENTS_CAP}"
            ));
        }
    }
}

#[godot_api]
impl WorldHost {
    #[constant]
    const CMD_EMIT_NOISE: i64 = codes::CMD_EMIT_NOISE;
    /// Сценарное устранение жертвы `victim` видом `down_kind` (тесты, отладка): без проверки правила.
    #[constant]
    const CMD_TAKEDOWN: i64 = codes::CMD_TAKEDOWN;
    /// Агент `agent` выведен из строя без правила устранения: сценарий стенда, отладка.
    #[constant]
    const CMD_INCAPACITATE: i64 = codes::CMD_INCAPACITATE;
    /// Агент `agent` кричит тревогу на `intruder_at`: сценарий стенда, отладка.
    #[constant]
    const CMD_RAISE_ALARM: i64 = codes::CMD_RAISE_ALARM;
    #[constant]
    const EV_AGENT_SPAWNED: i64 = codes::EV_AGENT_SPAWNED;
    #[constant]
    const EV_NOISE: i64 = codes::EV_NOISE;
    #[constant]
    const EV_AGENT_DOWN: i64 = codes::EV_AGENT_DOWN;
    #[constant]
    const EV_TAKEDOWN_REFUSED: i64 = codes::EV_TAKEDOWN_REFUSED;
    /// Охранник нашёл тело: `agent`, `body` (индекс агента-тела), `down_kind` (`DOWN_*`).
    #[constant]
    const EV_BODY_FOUND: i64 = codes::EV_BODY_FOUND;
    /// Рывок телепорта кончился: `outcome` — `TraversalSolver.OUTCOME_*`, `feet` — ступни.
    #[constant]
    const EV_BLINK_FINISHED: i64 = codes::EV_BLINK_FINISHED;
    /// Вид в `AgentDown` и команде устранения (`down_kind`): убит.
    #[constant]
    const DOWN_KILL: i64 = DownKind::Kill.code();
    /// Вид в `AgentDown` и команде устранения (`down_kind`): оглушён.
    #[constant]
    const DOWN_KNOCK_OUT: i64 = DownKind::KnockOut.code();
    /// «Кто» в `AgentDown` (`by`): игрок.
    #[constant]
    const BY_PLAYER: i64 = codes::BY_PLAYER;
    /// «Кто» в `AgentDown` (`by`): никто — сценарий стенда, отладка.
    #[constant]
    const BY_NONE: i64 = codes::BY_NONE;
    #[constant]
    const NOISE_TAKEDOWN: i64 = NoiseEvent::Takedown.code();
    #[constant]
    const NOISE_BLINK_ARRIVAL: i64 = NoiseEvent::BlinkArrival.code();
    #[constant]
    const NOISE_BODY_FALL: i64 = NoiseEvent::BodyFall.code();
    #[constant]
    const NOISE_SHOUT: i64 = NoiseEvent::Shout.code();
    #[constant]
    const NOISE_FOOTSTEP: i64 = NoiseEvent::Footstep.code();
    #[constant]
    const NOISE_LANDING: i64 = NoiseEvent::Landing.code();
    #[constant]
    const NOISE_SLIDE: i64 = NoiseEvent::Slide.code();
    /// Шумы тел: положить тихо, бросить, опустить в воду, упало с высоты.
    #[constant]
    const NOISE_BODY_DROP_SOFT: i64 = NoiseEvent::BodyDropSoft.code();
    #[constant]
    const NOISE_BODY_THROW: i64 = NoiseEvent::BodyThrow.code();
    #[constant]
    const NOISE_BODY_WATER_SOFT: i64 = NoiseEvent::BodyWaterSoft.code();
    #[constant]
    const NOISE_BODY_FALL_HIGH: i64 = NoiseEvent::BodyFallHigh.code();
    #[constant]
    const THREAT_MINOR: i64 = NoiseThreat::Minor.code();
    #[constant]
    const THREAT_MAJOR: i64 = NoiseThreat::Major.code();
    #[constant]
    const AWARENESS_UNAWARE: i64 = AwarenessState::Unaware.code();
    #[constant]
    const AWARENESS_SUSPICIOUS: i64 = AwarenessState::Suspicious.code();
    #[constant]
    const AWARENESS_ALERTED: i64 = AwarenessState::Alerted.code();
    #[constant]
    const AWARENESS_SEARCHING: i64 = AwarenessState::Searching.code();
    /// Режим игрока (`player_mode`, `mode` в итогах шага): на земле.
    #[constant]
    const PLAYER_GROUND: i64 = PlayerMode::GROUND_CODE;
    /// Вис на краю уступа.
    #[constant]
    const PLAYER_HANG: i64 = PlayerMode::HANG_CODE;
    /// Перемещение по пути: рывок, подъём, подход к жертве.
    #[constant]
    const PLAYER_TRAVERSE: i64 = PlayerMode::TRAVERSE_CODE;
    /// Без управления.
    #[constant]
    const PLAYER_LOCKED: i64 = PlayerMode::LOCKED_CODE;
    /// `PlayerStepView.motion`: скорость в тело, ступени и `move_and_slide`.
    #[constant]
    const MOTION_WALK: i64 = motion::WALK;
    /// Перенести ступни в `feet`.
    #[constant]
    const MOTION_PLACE: i64 = motion::PLACE;
    /// Скорость в тело и `move_and_slide` без ступеней.
    #[constant]
    const MOTION_DRIFT: i64 = motion::DRIFT;
    /// Тело не двигается.
    #[constant]
    const MOTION_STILL: i64 = motion::STILL;
    /// `ability_id` узла телепорта.
    #[constant]
    const ABILITY_BLINK: i64 = AbilityId::Blink.code();
    /// `ability_id` узла тихого убийства.
    #[constant]
    const ABILITY_TAKEDOWN: i64 = AbilityId::Takedown.code();
    /// Занятие игрока (`player_activity`): на ходу, вис, путь, без управления.
    #[constant]
    const ACTIVITY_GROUND: i64 = PlayerActivity::GROUND_CODE;
    #[constant]
    const ACTIVITY_HANGING: i64 = PlayerActivity::HANGING_CODE;
    #[constant]
    const ACTIVITY_TRAVERSING: i64 = PlayerActivity::TRAVERSING_CODE;
    #[constant]
    const ACTIVITY_LOCKED: i64 = PlayerActivity::LOCKED_CODE;
    /// Последствия приземления (`PlayerStepView.fall_damage`).
    #[constant]
    const FALL_NONE: i64 = FallDamage::NONE_CODE;
    #[constant]
    const FALL_HURT: i64 = FallDamage::HURT_CODE;
    #[constant]
    const FALL_LETHAL: i64 = FallDamage::LETHAL_CODE;
    /// Походка шага модели (`PlayerStepView.gait`).
    #[constant]
    const GAIT_IDLE: i64 = Gait::Idle.code();
    #[constant]
    const GAIT_WALK: i64 = Gait::Walk.code();
    #[constant]
    const GAIT_RUN: i64 = Gait::Run.code();
    #[constant]
    const GAIT_SNEAK: i64 = Gait::Sneak.code();
    #[constant]
    const GAIT_SLIDE: i64 = Gait::Slide.code();
    #[constant]
    const GAIT_SLOW_WALK: i64 = Gait::SlowWalk.code();
    /// Ключ цели игрока в `report_target`.
    #[constant]
    const PLAYER_TARGET: i64 = PLAYER_TARGET_KEY;
    /// Потолок очереди событий, ждущих `drain_events`.
    #[constant]
    const MAX_PENDING_EVENTS: i64 = PENDING_EVENTS_CAP as i64;

    /// Создаёт мир по настройкам с зерном миссии (`RUN_SEED`); испытание — `setup_seeded`.
    #[func]
    fn setup(&mut self, config: Gd<GameConfig>) {
        self.setup_with(config, RUN_SEED);
    }

    fn setup_with(&mut self, config: Gd<GameConfig>, seed: RunSeed) {
        let tuning = config.bind().tuning();
        self.world = Some(World::new(tuning, seed));
        self.config = Some(config);
        self.lines = None;
        self.outbox.clear();
    }

    /// Создаёт агента-охранника и пишет событие `AgentSpawned`; по нему Godot связывает узел с
    /// агентом. Маршрут — точки, паузы и направления взгляда на стоянке (массивы одной длины;
    /// направление `[x, z]`, `Vector2.ZERO` — без `facing`); пустой — стоит в точке появления.
    /// Возвращает индекс агента или −1 и ошибку в лог.
    #[func]
    #[allow(clippy::too_many_arguments)] // Сигнатура для GDScript: параллельные массивы Godot.
    fn spawn_agent(
        &mut self,
        content: GString,
        archetype: StringName,
        position: Vector3,
        forward: Vector3,
        route_points: PackedVector3Array,
        route_waits: PackedFloat32Array,
        route_facings: PackedVector2Array,
    ) -> i64 {
        let Some(world) = self.world.as_mut() else {
            godot_error!("WorldHost: spawn_agent до setup");
            return -1;
        };
        let route = match route_of(&route_points, &route_waits, &route_facings) {
            Ok(route) => route,
            Err(message) => {
                godot_error!("WorldHost: агент «{content}»: {message}");
                return -1;
            }
        };
        let pose = Pose {
            position: to_vec3(position),
            forward: to_vec3(forward),
        };
        match world.spawn_agent(
            ContentId::new(content.to_string()),
            ArchetypeId::new(archetype.to_string()),
            pose,
            route,
        ) {
            Ok(agent) => i64::from(agent.get()),
            Err(e) => {
                godot_error!("WorldHost: {e}");
                -1
            }
        }
    }

    /// Пакет поз: поза агента на начало кадра — ступни, взгляд тела, грудь (тихое убийство), глаза,
    /// «навигация дошла до цели прошлой команды».
    #[func]
    // Граница gdext: позиционные аргументы из GDScript типизированы и дешевле словаря на каждого
    // охранника в каждом кадре; структура-аргумент потребовала бы класса Godot на позу.
    #[allow(clippy::too_many_arguments)]
    fn report_agent_pose(
        &mut self,
        agent: i64,
        position: Vector3,
        forward: Vector3,
        chest: Vector3,
        eye_position: Vector3,
        eye_forward: Vector3,
        reached: bool,
    ) {
        let pose = AgentPose {
            pose: Pose {
                position: to_vec3(position),
                forward: to_vec3(forward),
            },
            eye: Eye {
                position: to_vec3(eye_position),
                forward: to_vec3(eye_forward),
            },
            chest: to_vec3(chest),
            reached,
        };
        let result = agent_index(agent).and_then(|agent| {
            let world = self.world.as_mut().ok_or_else(Refusal::before_setup)?;
            world.report_agent_pose(agent, pose).map_err(Refusal::from)
        });
        self.report_refusal("report_agent_pose", result);
    }

    /// Пакет поз: точки цели восприятия — имя точки-метки и мировая позиция. `key` —
    /// `PLAYER_TARGET` или индекс агента (его тело; целью тело становится после `AgentDown`).
    /// `profile` — профиль `perception.toml [targets.*]`, `exposure` — заметность.
    #[func]
    fn report_target(
        &mut self,
        key: i64,
        profile: StringName,
        origin: Vector3,
        exposure: f32,
        names: PackedStringArray,
        points: PackedVector3Array,
    ) {
        let result = target_key(key).and_then(|key| {
            if names.len() != points.len() {
                return Err(Refusal::mismatch("имена и позиции точек"));
            }
            let world = self.world.as_mut().ok_or_else(Refusal::before_setup)?;
            let points = names
                .as_slice()
                .iter()
                .zip(points.as_slice())
                .map(|(name, point)| (name.to_string(), to_vec3(*point)));
            world
                .report_target(key, &profile.to_string(), to_vec3(origin), exposure, points)
                .map_err(Refusal::from)
        });
        self.report_refusal("report_target", result);
    }

    /// Команда агенту на этот кадр: `move_to` (`Vector3` или `null`), `speed`, `look_at`
    /// (`Vector3` или `null`), `turn_speed` (°/с), `catch` (схватил нарушителя), `awareness`
    /// (`AWARENESS_*`), `suspicion`. Неизвестный агент — «стоять» и ошибка в лог.
    #[func]
    fn agent_command(&mut self, agent: i64) -> VarDictionary {
        let command = agent_index(agent).and_then(|index| {
            let world = self.world.as_ref().ok_or_else(Refusal::before_setup)?;
            world
                .agents()
                .get(index)
                .map(|a| *a.command())
                .ok_or_else(|| Refusal::from(WorldError::UnknownAgent(index)))
        });
        match command {
            Ok(command) => command_to_dictionary(&command),
            Err(refusal) => {
                self.report_refusal("agent_command", Err(refusal));
                command_to_dictionary(&AgentCommand::default())
            }
        }
    }

    /// Осведомлённость живого агента для отладки и тестов: `awareness`, `suspicion`, `focus`
    /// (`Vector3` или `null`), `sees_intruder`. Выведенный из строя и неизвестный — пустой словарь.
    #[func]
    fn agent_snapshot(&self, agent: i64) -> VarDictionary {
        let snapshot = u32::try_from(agent).ok().and_then(|i| {
            self.world
                .as_ref()?
                .agent_awareness(stealth_core::world::AgentIndex::new(i))
        });
        snapshot.map_or_else(VarDictionary::new, |s| snapshot_to_dictionary(&s))
    }

    /// Живых агентов с восприятием (прежде — зарегистрированных датчиков).
    #[func]
    fn sensor_count(&self) -> i64 {
        self.world
            .as_ref()
            .map_or(0, |w| i64::try_from(w.observer_count()).unwrap_or(i64::MAX))
    }

    /// Кладёт команду в очередь следующего такта. Неверная команда — `false` и ошибка в лог, о
    /// каждом виде ошибки один раз: неверный радиус шагов не засыпает лог каждый кадр.
    /// Числа с дробью (`radius`) — `float`: целое GDScript не подходит.
    #[func]
    fn push(&mut self, command: VarDictionary) -> bool {
        let Some(world) = self.world.as_mut() else {
            godot_error!("WorldHost: команда до setup");
            return false;
        };
        let result = parse_command(&command).and_then(|c| world.push(c).map_err(Refusal::from));
        match result {
            Ok(()) => true,
            Err(refusal) => {
                self.report_once_as(
                    format!("push: {}", refusal.kind),
                    format!(
                        "WorldHost: команда отвергнута: {} (такие ошибки дальше не повторяются)",
                        refusal.message
                    ),
                );
                false
            }
        }
    }

    /// Тело игрока для запросов его шага: узел (мир физики), слои геометрии и тел, исключения
    /// (само тело). Без этого `player_step` не знает пространства.
    #[func]
    fn bind_player(
        &mut self,
        player: Gd<Node3D>,
        geometry_mask: u32,
        body_mask: u32,
        exclude: Array<Rid>,
    ) {
        self.player = Some(PlayerSpace {
            node: player,
            geometry_mask,
            body_mask,
            exclude,
        });
    }

    /// Первая половина кадра игрока, до движения тела («Такт»): режим, шаг модели,
    /// прибытие рывка. Возвращает, как двигать тело и что показать. Ошибка входа — тело стоит,
    /// ошибка в лог один раз.
    #[func]
    fn player_step(&mut self, input: Gd<PlayerStepInput>, delta: f64) -> Gd<PlayerStepView> {
        let (intent, body) = input.bind().to_core();
        let result = self.with_player_space(|world, space| {
            world
                .player_step(intent, body, delta, space)
                .map_err(Refusal::from)
        });
        let mode = self.player_mode();
        match result {
            Ok(step) => PlayerStepView::from_core(&step, mode),
            Err(refusal) => {
                self.report_refusal("player_step", Err(refusal));
                PlayerStepView::still(mode, self.player_crouching())
            }
        }
    }

    /// Вторая половина кадра игрока, после движения: ступни, глаза камеры без покачивания и прицел.
    /// Шумы тела, телепорт, тихое убийство и заметность; устранение и отказ — в такте этого кадра.
    #[func]
    fn report_player_pose(
        &mut self,
        feet: Vector3,
        eye: Vector3,
        aim: Vector3,
        delta: f64,
    ) -> Gd<PlayerReportView> {
        let pose = PlayerPose {
            feet: to_vec3(feet),
            eye: to_vec3(eye),
            aim: to_vec3(aim),
        };
        let result = self.with_player_space(|world, space| {
            world
                .report_player_pose(pose, delta, space)
                .map_err(Refusal::from)
        });
        let mode = self.player_mode();
        match result {
            Ok(report) => {
                self.last_exposure = report.exposure;
                PlayerReportView::from_core(&report, mode)
            }
            Err(refusal) => {
                self.report_refusal("report_player_pose", Err(refusal));
                PlayerReportView::unchanged(self.last_exposure, mode)
            }
        }
    }

    /// Сценарное устранение агента `agent` (тесты, отладка): игрок из `from` подтягивается в позу
    /// `pose` лицом к `face`, жертва падает в ближайшем такте. Поворот и выпрямление камеры
    /// приходят с ближайшим шагом. `false` — мир отказал (ошибка в логе).
    #[func]
    fn player_start_takedown(
        &mut self,
        agent: i64,
        from: Vector3,
        pose: Vector3,
        face: Vector3,
    ) -> bool {
        let result = agent_index(agent).and_then(|agent| {
            let world = self.world.as_mut().ok_or_else(Refusal::before_setup)?;
            world
                .start_player_takedown(agent, to_vec3(from), to_vec3(pose), to_vec3(face))
                .map_err(Refusal::from)
        });
        let accepted = result.is_ok();
        self.report_refusal("player_start_takedown", result);
        accepted
    }

    /// Управление игроком отключено насовсем (миссия окончена). `false` — мира нет (ошибка в логе).
    #[func]
    fn lock_player(&mut self) -> bool {
        let result = self
            .world
            .as_mut()
            .map(World::lock_player)
            .ok_or_else(Refusal::before_setup);
        let done = result.is_ok();
        self.report_refusal("lock_player", result);
        done
    }

    /// Тело игрока перенесено извне (появление, тесты): шаги и приземление считаются заново.
    /// `false` — мира нет (ошибка в логе).
    #[func]
    fn reset_player_motion(&mut self, on_floor: bool) -> bool {
        let result = self
            .world
            .as_mut()
            .map(|w| w.reset_player_motion(on_floor))
            .ok_or_else(Refusal::before_setup);
        let done = result.is_ok();
        self.report_refusal("reset_player_motion", result);
        done
    }

    /// Режим игрока (`PLAYER_*`). Чтения состояния игрока до `setup` дают начальные значения:
    /// игрок на земле, стоит.
    #[func]
    fn player_mode(&self) -> i64 {
        self.world
            .as_ref()
            .map_or(PlayerMode::GROUND_CODE, |w| w.player().mode().code())
    }

    /// Занятие игрока (`ACTIVITY_*`): по нему ядро считает заметность.
    #[func]
    fn player_activity(&self) -> i64 {
        self.world
            .as_ref()
            .map_or(PlayerActivity::GROUND_CODE, |w| {
                w.player().activity().code()
            })
    }

    #[func]
    fn player_crouching(&self) -> bool {
        self.world.as_ref().is_some_and(|w| w.player().crouching())
    }

    /// Идёт подкат (тело в приседе, скорость гаснет).
    #[func]
    fn player_sliding(&self) -> bool {
        self.world.as_ref().is_some_and(|w| w.player().sliding())
    }

    /// События с прошлой выдачи, по порядку `seq`: и такта, и записанные вне такта (появление
    /// агентов при старте миссии).
    #[func]
    fn drain_events(&mut self) -> Array<VarDictionary> {
        if let Some(world) = self.world.as_mut() {
            self.outbox.extend(world.drain_events());
        }
        std::mem::take(&mut self.outbox)
            .iter()
            .map(record_to_dictionary)
            .collect()
    }
}

impl WorldHost {
    /// Мир и пространство тела игрока для шага или отчёта тела.
    fn with_player_space<T>(
        &mut self,
        f: impl FnOnce(&mut World, &GodotSpace) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let binding = self.player.as_ref().ok_or_else(Refusal::player_unbound)?;
        // Узел игрока мог быть освобождён при живом мире (смена сцены): без проверки физика
        // спросила бы пространство у мёртвого объекта.
        if !binding.node.is_instance_valid() {
            return Err(Refusal::player_freed());
        }
        let space = GodotSpace::new(
            &binding.node,
            binding.geometry_mask,
            binding.body_mask,
            binding.exclude.clone(),
        )
        .ok_or_else(Refusal::no_space)?;
        let world = self.world.as_mut().ok_or_else(Refusal::before_setup)?;
        f(world, &space)
    }

    /// Лучи восприятия по маскам узла (охрана без масок — ошибка в журнал). Пространство — у мира
    /// 3D окна; прежнее переиспользуется, пока не сменились пространство или маски.
    fn line_space(&mut self) -> Option<LineSpace> {
        let has_observers = self.world.as_ref().is_some_and(|w| w.observer_count() > 0);
        if has_observers && (self.vision_mask == 0 || self.hearing_mask == 0) {
            self.report_once(
                "WorldHost: vision_mask или hearing_mask не заданы — стены не будут закрывать \
                 обзор и глушить звук"
                    .to_owned(),
            );
        }
        let space = self
            .base()
            .get_viewport()?
            .find_world_3d()?
            .get_direct_space_state()?;
        let key = (space.instance_id(), self.vision_mask, self.hearing_mask);
        match self.lines.take() {
            Some(lines) if lines.key == key => Some(lines),
            _ => Some(LineSpace {
                key,
                space: GodotSpace::for_lines(space, self.vision_mask, self.hearing_mask),
            }),
        }
    }

    /// Отладочное перечитывание настроек (`GameConfig.reload`) доходит до мира.
    fn refresh_tuning(&mut self) {
        let (Some(config), Some(world)) = (self.config.as_ref(), self.world.as_mut()) else {
            return;
        };
        let tuning = config.bind().tuning();
        if !Arc::ptr_eq(&tuning, world.tuning()) {
            world.retune(tuning);
        }
    }

    /// Ошибка пакета поз или запроса — в лог, о каждом виде один раз: пакет идёт каждый кадр.
    fn report_refusal(&mut self, what: &str, result: Result<(), Refusal>) {
        if let Err(refusal) = result {
            self.report_once_as(
                format!("{what}: {}", refusal.kind),
                format!(
                    "WorldHost.{what}: {} (такие ошибки дальше не повторяются)",
                    refusal.message
                ),
            );
        }
    }

    fn report_once(&mut self, problem: String) {
        self.report_once_as(problem.clone(), problem);
    }

    /// Пишет `message`, если о `key` ещё не сообщали.
    fn report_once_as(&mut self, key: String, message: String) {
        if self.reported.insert(key) {
            godot_error!("{message}");
        }
    }
}

/// Тело игрока для запросов его шага: узел в мире физики, слои и исключения.
struct PlayerSpace {
    node: Gd<Node3D>,
    geometry_mask: u32,
    body_mask: u32,
    exclude: Array<Rid>,
}

/// Пространство лучей восприятия и ключ, по которому оно строится.
struct LineSpace {
    key: (InstanceId, u32, u32),
    space: GodotSpace,
}

fn target_key(key: i64) -> Result<TargetKey, Refusal> {
    if key == PLAYER_TARGET_KEY {
        Ok(TargetKey::Player)
    } else {
        agent_index(key).map(TargetKey::Body)
    }
}

/// Маршрут патруля из параллельных массивов Godot. Направление `Vector2.ZERO` — точка без
/// `facing` (нулевое направление данные уровня не пропускают).
fn route_of(
    points: &PackedVector3Array,
    waits: &PackedFloat32Array,
    facings: &PackedVector2Array,
) -> Result<Vec<PatrolPoint>, String> {
    if points.len() != waits.len() || points.len() != facings.len() {
        return Err(format!(
            "маршрут: {} точек, но {} пауз и {} направлений",
            points.len(),
            waits.len(),
            facings.len()
        ));
    }
    if let Some(bad) = waits
        .as_slice()
        .iter()
        .find(|w| !(w.is_finite() && **w >= 0.0))
    {
        return Err(format!("маршрут: недопустимая пауза {bad}"));
    }
    if let Some(bad) = facings.as_slice().iter().find(|f| !f.is_finite()) {
        return Err(format!("маршрут: недопустимое направление {bad}"));
    }
    Ok(points
        .as_slice()
        .iter()
        .zip(waits.as_slice())
        .zip(facings.as_slice())
        .map(|((p, w), f)| PatrolPoint {
            position: to_vec3(*p),
            wait: *w,
            facing: (*f != Vector2::ZERO).then(|| Vec2::new(f.x, f.y)),
        })
        .collect())
}

/// Ключ журнала — вид проблемы (и агент), без чисел: о срабатывании пишется один раз.
fn problem_key(problem: &TickProblem) -> String {
    match problem {
        TickProblem::Perception(PerceptionProblem::Profile { observer, .. }) => {
            format!("perception:profile:{}", observer.0)
        }
        TickProblem::Perception(PerceptionProblem::SensorFuse { .. }) => {
            "perception:sensor_fuse".to_owned()
        }
        TickProblem::Perception(PerceptionProblem::RayFuse { channel, .. }) => {
            format!("perception:ray_fuse:{channel:?}")
        }
        TickProblem::Behaviour { agent, .. } => format!("behaviour:{agent}"),
        TickProblem::NoiseWithoutTuning(event) => format!("noise:{}", event.key()),
        TickProblem::DoorLocked { agent, door } => format!("door_locked:{agent}:{door}"),
    }
}

/// Отбрасывает самые старые записи сверх `max`; возвращает, сколько отброшено.
fn drop_oldest<T>(queue: &mut Vec<T>, max: usize) -> usize {
    let excess = queue.len().saturating_sub(max);
    queue.drain(..excess);
    excess
}

#[cfg(test)]
mod tests {
    use super::drop_oldest;

    #[test]
    fn drop_oldest_keeps_newest_within_cap() {
        let mut queue: Vec<u32> = (0..10).collect();
        assert_eq!(drop_oldest(&mut queue, 4), 6);
        assert_eq!(queue, [6, 7, 8, 9]);
        assert_eq!(
            drop_oldest(&mut queue, 4),
            0,
            "в пределах потолка ничего не трогает"
        );
        assert_eq!(queue.len(), 4);
    }
}
