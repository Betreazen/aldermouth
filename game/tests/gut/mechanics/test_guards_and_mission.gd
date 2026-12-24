extends GutTest
## Охрана, тихое убийство и полная миссия на тестовом полигоне (перенос `run_tests.gd`).
## Пост во дворе `yard_post` смотрит на север, за стеной обзора `sight_wall`; цель — `overseer` на
## террасе; эвакуация — из `level.toml`.

const TUNING_DIR := "res://data/tuning"
const LEVEL_DIR := "res://data/levels/test_polygon"
const FOV_PATH := "player.camera.fov_deg"
const BODY_RADIUS_PATH := "player.body.radius"
const TAKEDOWN_ENGAGE_DISTANCE_PATH := "abilities.takedown.engage_distance"
const TAKEDOWN_POSE_DISTANCE_PATH := "abilities.takedown.pose_distance"
const TAKEDOWN_SNAP_TIME_PATH := "abilities.takedown.snap_time"
const TAKEDOWN_DURATION_PATH := "abilities.takedown.duration"
const POST := "yard_post"
const PATROL := "street_patrol"
const TARGET := "overseer"
## Точка за стеной обзора на линии взгляда поста.
const BEHIND_WALL := Vector3(-20.0, 0.0, -28.0)
## Стенд с дублем id охраны — временный файл: `SceneFlow` грузит уровень по пути.
var _duplicate_stand := TestDirs.path("duplicate_guard_stand.tscn")
## Стенд эталонов: два охранника, расставленных в сцене (Watcher, Buddy).
const STAND_LEVEL := "res://tests/support/stealth_stand.tscn"

var session: MissionSession


func after_each() -> void:
	session = null
	await SceneHelpers.teardown(get_tree())


func test_config_loads() -> void:
	var config := GameConfig.load_from(TUNING_DIR)
	assert_not_null(config, "настройки загружаются")
	if config != null:
		assert_gt(float(config.value(FOV_PATH)), 0.0, "камера получила поле зрения из настроек")
		assert_true(config.has_archetype(&"guard"), "есть архетип guard")


func test_level_boots_with_guards_on_patrol() -> void:
	session = await MechanicsRig.boot(get_tree())
	var expected := ((_data()["placement"] as Dictionary)["guards"] as Array).size()
	assert_gt(expected, 0, "в placement.toml есть охрана")
	assert_eq(session.context.guards.size(), expected, "на уровне все охранники из placement.toml")
	assert_eq(session.context.world.sensor_count(), expected, "все охранники — живые агенты мира")
	var patrol := MechanicsRig.guard(session, PATROL)
	var start := patrol.global_position
	await SceneHelpers.frames(get_tree(), 60 * 5)
	assert_gt(patrol.global_position.distance_to(start), 1.0, "патруль площади пошёл по маршруту (навигация работает)")


func test_guard_spots_player_in_the_open() -> void:
	session = await MechanicsRig.boot(get_tree())
	var guard := MechanicsRig.guard(session, POST)
	SceneHelpers.place_player(session, guard.global_position - guard.global_basis.z * 2.5)
	var reached_alert := await SceneHelpers.wait_for(get_tree(),
		func() -> bool: return guard.awareness_code() == WorldHost.AWARENESS_ALERTED, 60 * 3)
	assert_true(reached_alert, "игрок прямо перед охранником вызывает тревогу")
	var mission: MissionDirector = session.mission()
	assert_true(await SceneHelpers.wait_for(get_tree(), mission.is_finished, 60 * 3), "поднявший тревогу охранник хватает игрока")


func test_wall_blocks_sight() -> void:
	session = await MechanicsRig.boot(get_tree())
	var guard := MechanicsRig.guard(session, POST)
	SceneHelpers.place_player(session, BEHIND_WALL)
	await SceneHelpers.frames(get_tree(), 60 * 2)
	assert_eq(guard.awareness_code(), WorldHost.AWARENESS_UNAWARE, "стена закрывает обзор")


func test_noise_makes_guard_suspicious() -> void:
	session = await MechanicsRig.boot(get_tree())
	var guard := MechanicsRig.guard(session, POST)
	# Громкий звук вплотную за спиной; игрок далеко, на старте.
	var behind := guard.global_position + guard.global_basis.z * 1.5 + Vector3.UP
	session.context.world.push(WorldCommands.sized_noise(WorldHost.NOISE_LANDING, behind, 20.0))
	var reacted := await SceneHelpers.wait_for(get_tree(),
		func() -> bool: return guard.awareness_code() != WorldHost.AWARENESS_UNAWARE, 30)
	assert_true(reacted, "шум за спиной настораживает охранника")
	var focus: Variant = session.context.world.agent_snapshot(guard.agent_index()).get("focus")
	assert_true(focus != null and (focus as Vector3).distance_to(behind) < 0.01, "внимание на источнике шума")


func test_takedown_is_forgiving_with_buffered_press() -> void:
	session = await MechanicsRig.boot(get_tree())
	var player := session.context.player
	var guard := MechanicsRig.guard(session, POST)
	var pose_distance := MechanicsRig.tuning(session, TAKEDOWN_POSE_DISTANCE_PATH)
	var guard_radius := ((guard.get_node("%Collision") as CollisionShape3D).shape as CapsuleShape3D).radius
	assert_true(guard_radius + MechanicsRig.tuning(session, BODY_RADIUS_PATH) <= pose_distance, "в позе убийства капсулы не пересекаются")
	# Нажатие за 0,1 с до входа в зону: игрок ещё дальше engage_distance.
	var frame: Array[int] = [0]
	var calls: Array[int] = [0]
	var entry_frame := 7
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.attack_pressed = calls[0] == 0
		calls[0] += 1
	)
	# Ждём падения: шаг игрока идёт перед тактом мира, и охранник падает по `AgentDown` в том
	# же кадре, в котором игрок вошёл в зону (проверка — в начале следующего). Падение раньше
	# `entry_frame + 1` значит, что устранение началось до входа в зону.
	while frame[0] <= entry_frame + 1 and not guard.is_incapacitated():
		var distance := MechanicsRig.tuning(session, TAKEDOWN_ENGAGE_DISTANCE_PATH) + 0.2 if frame[0] < entry_frame else 2.2
		MechanicsRig.stand_behind(session, guard, distance)
		await get_tree().physics_frame
		frame[0] += 1
	assert_true(guard.is_incapacitated(), "буферизованное нажатие срабатывает при входе в зону")
	assert_eq(frame[0], entry_frame + 1, "не раньше входа в зону и в том же кадре, что вход")
	MechanicsRig.drive(session, Callable())
	await SceneHelpers.frames(get_tree(), ceili(MechanicsRig.tuning(session, TAKEDOWN_SNAP_TIME_PATH) * 60.0) + 2)
	var flat := guard.global_position - player.global_position
	flat.y = 0.0
	assert_almost_eq(flat.length(), pose_distance, 0.1, "игрок подтянут в позу")


func test_takedown_blocked_through_fence() -> void:
	session = await MechanicsRig.boot(get_tree())
	var guard := MechanicsRig.guard(session, POST)
	MechanicsRig.stand_behind(session, guard, 2.0)
	await SceneHelpers.frames(get_tree(), 2)
	var takedown := session.context.player.ability(WorldHost.ABILITY_TAKEDOWN) as TakedownAbility
	assert_eq(takedown.candidate, guard, "без забора охранник — кандидат (контроль)")
	var back := guard.global_basis.z
	back.y = 0.0
	back = back.normalized().rotated(Vector3.UP, deg_to_rad(MechanicsRig.BEHIND_SIDE_DEG))
	var fence := Block.new()
	fence.size = Vector3(3.0, 2.5, 0.1)
	session.level.add_child(fence)
	fence.global_position = guard.global_position + back * 1.4
	fence.global_rotation.y = atan2(back.x, back.z)
	await SceneHelpers.frames(get_tree(), 2)
	MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.attack_pressed = true)
	for i in 30:
		MechanicsRig.stand_behind(session, guard, 2.0)
		await get_tree().physics_frame
	MechanicsRig.drive(session, Callable())
	assert_false(guard.is_incapacitated(), "через забор тихое убийство невозможно")


func test_full_mission_by_takedown_and_extraction() -> void:
	session = await MechanicsRig.boot(get_tree())
	var mission: MissionDirector = session.mission()
	var target := MechanicsRig.guard(session, TARGET)
	assert_true(target.is_mission_target, "цель из mission.toml помечена")
	assert_eq(mission.current_objective_id(), "eliminate_overseer", "первая задача — устранить цель")
	assert_eq(mission.current_objective_title(), &"HUD_OBJECTIVE_ELIMINATE", "текст задачи — из mission.toml")
	var beacon := session.level.extraction_zone.beacon
	assert_false(beacon.visible, "пока цель жива, маяк эвакуации не горит")
	watch_signals(mission)
	MechanicsRig.stand_behind(session, target, 1.2)
	await SceneHelpers.frames(get_tree(), 2)
	assert_true(target.can_be_taken_down_from(session.context.player.global_position), "цель можно устранить со спины")
	var presses: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.attack_pressed = presses[0] == 0
		presses[0] += 1
	)
	await SceneHelpers.frames(get_tree(), MechanicsRig.SETTLE_FRAMES)
	assert_true(target.is_incapacitated(), "цель устранена по нажатию")
	MechanicsRig.drive(session, Callable())
	var lock := MechanicsRig.tuning(session, TAKEDOWN_SNAP_TIME_PATH) + MechanicsRig.tuning(session, TAKEDOWN_DURATION_PATH)
	await SceneHelpers.frames(get_tree(), ceili(lock * 60.0) + 2)
	assert_eq(mission.current_objective_id(), "extract", "следующая задача — эвакуация")
	assert_eq(mission.current_objective_title(), &"HUD_OBJECTIVE_EXTRACT", "текст эвакуации — из mission.toml")
	assert_true(beacon.visible, "маяк эвакуации горит")
	await SceneHelpers.frames(get_tree(), 60 * 2)
	var area: Dictionary = (_data()["level"] as Dictionary)["extraction"]
	var center := (LevelDataMath.point(area["min"]) + LevelDataMath.point(area["max"])) * 0.5
	SceneHelpers.place_player(session, Vector3(center.x, LevelDataMath.point(area["min"]).y, center.z))
	assert_true(await SceneHelpers.wait_for(get_tree(), mission.is_finished, 60), "в зоне эвакуации миссия завершается")
	await SceneHelpers.frames(get_tree(), 10)
	assert_signal_emit_count(mission, "objective_changed", 1, "после старта — одна новая задача, эвакуация")
	assert_signal_emit_count(mission, "completed", 1, "итог — один раз")
	assert_signal_emit_count(mission, "failed", 0, "без провала")
	assert_eq(mission.current_objective_id(), "", "после итога задачи нет")
	assert_false(beacon.visible, "после итога маяк погас")


func _data() -> Dictionary:
	return LevelData.load(LEVEL_DIR, GameConfig.load_from(TUNING_DIR)).to_dictionary()


## Мир отказал охраннику в появлении (здесь — дубль id): охранник без агента не исполним, а цель
## миссии без него засчиталась бы сама. Уровень не запускается: ошибка в журнале и на экране.
func test_guard_refused_by_world_stops_the_level() -> void:
	var level := (load(STAND_LEVEL) as PackedScene).instantiate()
	(level.get_node("Actors/Buddy") as Guard).content_id = "Watcher"
	var packed := PackedScene.new()
	assert_eq(packed.pack(level), OK, "уровень с дублем собран")
	level.free()
	assert_eq(ResourceSaver.save(packed, _duplicate_stand), OK, "уровень с дублем записан")
	var app := SceneHelpers.add_app(get_tree())
	app.flow.start_scene(_duplicate_stand)
	await SceneHelpers.wait_loaded(app)
	DirAccess.remove_absolute(_duplicate_stand)
	assert_engine_error("уже есть в мире")
	assert_push_error("мир не создал агента")
	assert_eq(app.flow.state, SceneFlow.State.LOAD_FAILED, "миссия не началась")
	assert_eq(app.flow.failure_key, MissionSession.FAIL_WORLD, "причина — мир не принял уровень")
	assert_eq(app.flow.load_failed.reason_key(), MissionSession.FAIL_WORLD, "причина на экране")
	assert_null(app.flow.session, "собранное наполовину разобрано")
