extends GutTest
## WorldHost и EventRouter: команда → такт мира → событие → сигнал роутера;
## охрана — агенты мира: появление, команда агенту, устранение, отказ игрока, крик из ядра; миссия
## из данных уровня (М17).

const TUNING_DIRECTORY := "res://data/tuning"
const TAKEDOWN_RADIUS_PATH := "noise.events.takedown"
const BODY_FALL_RADIUS_PATH := "noise.events.body_fall"
const SHOUT_RADIUS_PATH := "noise.events.shout"
const PATROL_SPEED_PATH := "guards.behaviours.guard.patrol_speed"
const MODEL_RADIUS := 3.5
const EYE := Vector3(0.0, 1.62, 0.0)
const DT := 1.0 / 60.0
## Кадров на одно нажатие: дольше буфера нажатия (0,2 с).
const REFUSAL_FRAMES := 30
## Данные полигона и его цель (`mission.toml`).
const POLYGON_LEVEL := "res://data/levels/test_polygon"
const POLYGON_TARGET := "overseer"
## Испытание полигона И1 и его цель (`challenges/i1_patrol_back.toml`).
const POLYGON_CHALLENGE := "i1_patrol_back"
const CHALLENGE_TARGET := "street_patrol"
## Потолок ожидания событий миссии, кадров: команда идёт в такт следующего кадра.
const MISSION_WAIT_FRAMES := 30
## Состав `WorldHost.hud_snapshot()`.
const HUD_KEYS := ["alert", "alert_agent", "suspect_agent", "suspect_distance", "blink_cooldown"]
## Потолок ожидания: крик звучит в такте после команды, союзник слышит его в следующем.
const ALARM_WAIT_FRAMES := 30
## Подозревающий вдали: на таком расстоянии охранник подозревает, но не поднимает тревогу, м.
const SUSPECT_DISTANCE := 14.0
## Потолок ожидания подозрения, кадров.
const SUSPECT_WAIT_FRAMES := 240
## Потолок ожидания находки тела, кадров: восприятие обновляется 12 раз в секунду.
const BODY_FOUND_WAIT_FRAMES := 60

var _config: GameConfig
var _host: WorldHost
var _heard: Array[Dictionary] = []
var _downs: Array[Array] = []
var _refusals: Array[Vector2i] = []


func before_each() -> void:
	_config = GameConfig.load_from(TUNING_DIRECTORY)
	_host = WorldHost.new()
	_host.vision_mask = PhysicsLayers.VISION
	_host.hearing_mask = PhysicsLayers.HEARING
	_host.setup(_config)
	add_child_autofree(_host)
	_heard.clear()
	_downs.clear()
	_refusals.clear()


## Роутер на том же такте: шум события приходит сигналом `noise` с радиусом из настроек.
func test_event_noise_reaches_router_with_tuned_radius() -> void:
	_add_router()
	var at := Vector3(1.0, 2.0, 3.0)
	assert_true(_host.push(WorldCommands.noise(WorldHost.NOISE_TAKEDOWN, at)), "устранение принято")
	await wait_physics_frames(2)
	assert_eq(_heard.size(), 1, "один шум")
	if _heard.is_empty():
		return
	assert_eq(_heard[0]["event"], WorldHost.NOISE_TAKEDOWN)
	assert_eq(_heard[0]["position"], at)
	assert_almost_eq(float(_heard[0]["radius"]), float(_config.value(TAKEDOWN_RADIUS_PATH)), 0.0001)


func test_body_noise_keeps_model_radius() -> void:
	_add_router()
	var command := WorldCommands.sized_noise(WorldHost.NOISE_FOOTSTEP, Vector3.ZERO, MODEL_RADIUS)
	assert_true(_host.push(command), "шаг с радиусом модели принят")
	await wait_physics_frames(2)
	assert_eq(_heard.size(), 1, "один шаг")
	if not _heard.is_empty():
		assert_almost_eq(float(_heard[0]["radius"]), MODEL_RADIUS, 0.0001)


func test_bad_commands_are_refused() -> void:
	_add_router()
	assert_false(_host.push(WorldCommands.noise(WorldHost.NOISE_FOOTSTEP, Vector3.ZERO)), "шаг без радиуса")
	assert_engine_error("нет радиуса")
	assert_false(_host.push(WorldCommands.noise(WorldHost.NOISE_SHOUT, Vector3.ZERO)), "крик — только ядро")
	assert_engine_error("только ядро")
	assert_false(_host.push({"kind": -1}), "неизвестный вид команды")
	assert_engine_error("неизвестный вид команды")
	assert_false(_host.push(WorldCommands.noise(99, Vector3.ZERO)), "неизвестный вид шума")
	assert_engine_error("неизвестный вид шума")
	assert_false(_host.push({"kind": WorldHost.CMD_EMIT_NOISE, "event": WorldHost.NOISE_TAKEDOWN}),
		"нет позиции")
	assert_engine_error("нет поля")
	var negative := WorldCommands.sized_noise(WorldHost.NOISE_LANDING, Vector3.ZERO, -1.0)
	assert_false(_host.push(negative), "отрицательный радиус")
	assert_engine_error("не конечное неотрицательное")
	assert_false(_host.push(WorldCommands.takedown(7)), "устранение неизвестного агента")
	assert_engine_error("нет в мире")
	await wait_physics_frames(2)
	assert_eq(_heard.size(), 0, "отвергнутые команды не шумят")


## Повтор того же вида ошибки (неверный радиус шагов каждый кадр) не засыпает лог.
func test_same_refusal_is_reported_once() -> void:
	for radius: float in [-1.0, -2.0, -3.0]:
		var command := WorldCommands.sized_noise(WorldHost.NOISE_FOOTSTEP, Vector3.ZERO, radius)
		assert_false(_host.push(command), "радиус %.1f отвергнут" % radius)
	assert_engine_error_count(1, "о неверном радиусе — одна ошибка")


## Если события никто не забирает, очередь не растёт выше потолка: старые отбрасываются.
func test_pending_events_are_capped() -> void:
	var extra := 5
	for i: int in WorldHost.MAX_PENDING_EVENTS + extra:
		_host.push(WorldCommands.noise(WorldHost.NOISE_TAKEDOWN, Vector3(i, 0.0, 0.0)))
	await wait_physics_frames(2)
	assert_engine_error("никто не забирает")
	var records := _host.drain_events()
	assert_eq(records.size(), WorldHost.MAX_PENDING_EVENTS, "очередь на потолке")
	if records.is_empty():
		return
	assert_eq(records[0]["seq"], extra, "отброшены самые старые")
	assert_eq(records[-1]["position"], Vector3(WorldHost.MAX_PENDING_EVENTS + extra - 1, 0.0, 0.0))


## Без роутера события ждут `drain_events` и несут все поля.
func test_drain_gives_full_record_once() -> void:
	_host.push(WorldCommands.noise(WorldHost.NOISE_BODY_FALL, Vector3.ONE))
	await wait_physics_frames(2)
	var records := _host.drain_events()
	assert_eq(records.size(), 1, "одно событие")
	if records.is_empty():
		return
	var record: Dictionary = records[0]
	assert_eq(record["kind"], WorldHost.EV_NOISE)
	assert_eq(record["event"], WorldHost.NOISE_BODY_FALL)
	assert_eq(record["position"], Vector3.ONE)
	assert_almost_eq(float(record["radius"]), float(_config.value(BODY_FALL_RADIUS_PATH)), 0.0001)
	assert_eq(record["threat"], WorldHost.THREAT_MAJOR)
	assert_null(record["source"], "источник не агент")
	assert_eq(record["seq"], 0)
	assert_eq(_host.drain_events().size(), 0, "очередь отдана")


## Отладочное перечитывание настроек доходит до мира в следующем такте.
func test_reload_keeps_world_working() -> void:
	_add_router()
	assert_true(_config.reload(), "настройки перечитаны")
	await wait_physics_frames(2)
	_host.push(WorldCommands.noise(WorldHost.NOISE_TAKEDOWN, Vector3.ZERO))
	await wait_physics_frames(2)
	assert_eq(_heard.size(), 1, "шум после перечитывания")


## Охранник появляется в мире событием `AgentSpawned` и получает команду: идти по маршруту.
func test_spawned_agent_gets_patrol_command() -> void:
	var router := _add_router()
	var spawned: Array[int] = []
	router.agent_spawned.connect(func(agent: int, content: String, _a: String, _p: Vector3, _f: Vector3) -> void:
		if content == "post":
			spawned.append(agent))
	var first := Vector3(4.0, 0.0, 0.0)
	var agent := _host.spawn_agent("post", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array([first, Vector3(4.0, 0.0, 4.0)]), PackedFloat32Array([1.0, 1.0]),
		PackedVector2Array([Vector2.ZERO, Vector2.ZERO]))
	assert_eq(agent, 0, "первый агент")
	router.dispatch_pending()
	assert_eq(spawned, [agent], "появление — событием AgentSpawned")
	assert_eq(_host.sensor_count(), 1, "живой агент наблюдает")
	_report(agent, Vector3.ZERO)
	await wait_physics_frames(2)
	var command := _host.agent_command(agent)
	assert_eq(command["move_to"], first, "идёт к первой точке")
	assert_almost_eq(float(command["speed"]), float(_config.value(PATROL_SPEED_PATH)), 0.0001)
	assert_eq(command["awareness"], WorldHost.AWARENESS_UNAWARE)
	assert_false(command["catch"])
	assert_eq(_host.spawn_agent("post", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array()), -1, "второй «post» не создаётся")
	assert_engine_error("уже есть в мире")


## `facing` точки доходит до мозга: стоя в точке, охранник получает взгляд на `facing`.
func test_route_facing_reaches_agent_command() -> void:
	var agent := _host.spawn_agent("post", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array([Vector3.ZERO, Vector3(4.0, 0.0, 0.0)]), PackedFloat32Array([2.0, 2.0]),
		PackedVector2Array([Vector2(-2.0, 0.0), Vector2.ZERO]))
	_report(agent, Vector3.ZERO)
	await wait_physics_frames(2)
	var command := _host.agent_command(agent)
	assert_eq(command["move_to"], null, "стоит в первой точке")
	var look: Variant = command["look_at"]
	assert_not_null(look, "взгляд на facing")
	if look != null:
		var dir := (look as Vector3) * Vector3(1.0, 0.0, 1.0)
		assert_almost_eq(dir.normalized().dot(Vector3.LEFT), 1.0, 0.0001, "смотрит на −X")


## Точка без `facing` (нулевое направление) — взгляда нет, как прежде.
func test_route_without_facing_keeps_look_free() -> void:
	var agent := _host.spawn_agent("post", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array([Vector3.ZERO, Vector3(4.0, 0.0, 0.0)]), PackedFloat32Array([2.0, 2.0]),
		PackedVector2Array([Vector2.ZERO, Vector2.ZERO]))
	_report(agent, Vector3.ZERO)
	await wait_physics_frames(2)
	assert_eq(_host.agent_command(agent)["look_at"], null, "без facing мозг взгляда не задаёт")


## Направления маршрута — по одному на точку, конечные; иначе агент не создаётся.
func test_route_facing_must_match_points() -> void:
	assert_eq(_host.spawn_agent("short", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array([Vector3.ZERO]), PackedFloat32Array([1.0]), PackedVector2Array()), -1,
		"направлений меньше, чем точек")
	assert_engine_error("направлений")
	assert_eq(_host.spawn_agent("nan", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array([Vector3.ZERO]), PackedFloat32Array([1.0]),
		PackedVector2Array([Vector2(NAN, 0.0)])), -1, "направление не число")
	assert_engine_error("недопустимое направление")


## Устранение — команда: ядро выводит жертву из строя и само шумит падением и устранением.
func test_takedown_command_downs_agent_and_router_reports_it() -> void:
	_add_router()
	var agent := _host.spawn_agent("victim", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	_report(agent, Vector3.ZERO)
	assert_true(_host.push(WorldCommands.takedown(agent)), "устранение принято")
	await wait_physics_frames(2)
	assert_eq(_downs, [[agent, WorldHost.DOWN_KILL, 0, WorldHost.BY_PLAYER]],
		"AgentDown: убит, причина — устранение, кто — игрок")
	var kinds := _heard.map(func(n: Dictionary) -> int: return int(n["event"]))
	assert_eq(kinds, [WorldHost.NOISE_BODY_FALL, WorldHost.NOISE_TAKEDOWN], "падение тела, затем устранение")
	assert_eq(_host.sensor_count(), 0, "устранённый не наблюдает")
	assert_eq(_host.agent_snapshot(agent), {}, "у выведенного из строя снимка нет")


## Находка тела: охранник видит оглушённого перед собой — роутер сообщает, кто нашёл, чьё тело
## и вид тела. Тело — три точки.
func test_body_found_reaches_router_with_kind() -> void:
	var router := _add_router()
	var found: Array[Array] = []
	router.body_found.connect(func(agent: int, body: int, kind: int) -> void: found.append([agent, body, kind]))
	var at := Vector3(0.0, 0.0, -4.0)
	var victim := _host.spawn_agent("victim", &"guard", at, Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	var watcher := _host.spawn_agent("watcher", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	_host.report_target(victim, &"body", at, 1.0, PackedStringArray(["Head", "Torso", "Legs"]),
		PackedVector3Array([at + Vector3(0.8, 0.2, 0.0), at + Vector3.UP * 0.2, at + Vector3(-0.8, 0.2, 0.0)]))
	assert_true(_host.push(WorldCommands.takedown(victim, WorldHost.DOWN_KNOCK_OUT)), "оглушение принято")
	for _frame in BODY_FOUND_WAIT_FRAMES:
		_report(watcher, Vector3.ZERO)
		await wait_physics_frames(1)
		if not found.is_empty():
			break
	# Ещё несколько обновлений восприятия: второй находки того же тела нет.
	for _frame in BODY_FOUND_WAIT_FRAMES:
		_report(watcher, Vector3.ZERO)
		await wait_physics_frames(1)
	assert_eq(found, [[watcher, victim, WorldHost.DOWN_KNOCK_OUT]], "BodyFound один раз: кто, чьё тело, оглушён")


## Отказ устранения решает ядро в кадре игрока: нажатие с намеченной, но неготовой жертвой
## (лицом к игроку) — ровно одно событие `TakedownRefused` у роутера, когда буфер нажатия истёк.
func test_player_takedown_refusal_reaches_router() -> void:
	_add_router()
	var body := Node3D.new()
	add_child_autofree(body)
	_host.bind_player(body, PhysicsLayers.TRAVERSAL_GEOMETRY, PhysicsLayers.TRAVERSAL_BODY, [])
	var at := Vector3(0.0, 0.0, -2.0)
	var agent := _host.spawn_agent("victim", &"guard", at, Vector3.BACK,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	_host.report_agent_pose(agent, at, Vector3.BACK, at + Vector3.UP, at + EYE, Vector3.BACK, false)
	for frame in REFUSAL_FRAMES:
		var input := PlayerStepInput.new()
		input.facing = Vector3.FORWARD
		input.on_floor = true
		input.attack_pressed = frame == 0
		_host.player_step(input, DT)
		_host.report_player_pose(Vector3.ZERO, EYE, Vector3.FORWARD, DT)
		await wait_physics_frames(1)
	assert_eq(_refusals, [Vector2i(agent, TakedownSolver.BLOCK_NOT_BEHIND)], "один отказ с жертвой")
	assert_eq(_downs, [], "устранения нет")


## Крик тревоги порождает ядро: из глаз кричавшего, радиус из настроек, тот же сигнал `noise`.
func test_shout_comes_from_core() -> void:
	_add_router()
	var agent := _host.spawn_agent("watcher", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	_report(agent, Vector3.ZERO)
	_host.push(WorldCommands.raise_alarm(agent, Vector3(0.0, 0.0, -5.0)))
	await wait_physics_frames(2)
	assert_eq(_heard.size(), 1, "один крик")
	if _heard.is_empty():
		return
	assert_eq(_heard[0]["event"], WorldHost.NOISE_SHOUT)
	assert_eq(_heard[0]["position"], EYE, "из глаз")
	assert_almost_eq(float(_heard[0]["radius"]), float(_config.value(SHOUT_RADIUS_PATH)), 0.0001)


## Миссия из данных уровня (М17): старт открывает первую цель, убийство цели закрывает её и
## открывает следующую — сигналами роутера. Повторный старт и цель без агента — отказ.
func test_mission_from_level_data_reports_objectives() -> void:
	var router := _add_router()
	var changes: Array[Array] = []
	router.objective_changed.connect(func(objective: String, status: int) -> void:
		changes.append([objective, status]))
	var level := LevelData.load(POLYGON_LEVEL, _config)
	assert_true(level.ok(), "данные полигона загружены: %s" % [level.errors()])
	assert_false(_host.start_mission(level), "без агента-цели миссия не начинается")
	assert_engine_error("нет в мире")
	var target := _host.spawn_agent(POLYGON_TARGET, &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	_report(target, Vector3.ZERO)
	assert_true(_host.start_mission(level), "миссия начата")
	router.dispatch_pending()
	assert_eq(changes, [["eliminate_overseer", WorldHost.OBJECTIVE_ACTIVE]], "открыта первая цель")
	assert_false(_host.start_mission(level), "второй старт — отказ")
	assert_engine_error("уже начата")
	changes.clear()
	assert_true(_host.push(WorldCommands.takedown(target)), "устранение принято")
	var both := func() -> bool: return changes.size() >= 2
	assert_true(await SceneHelpers.wait_for(get_tree(), both, MISSION_WAIT_FRAMES), "смена целей пришла")
	assert_eq(changes, [["eliminate_overseer", WorldHost.OBJECTIVE_DONE], ["extract", WorldHost.OBJECTIVE_ACTIVE]],
		"цель выполнена, открыта эвакуация")


## Испытание: мир с зерном испытания; чужое зерно и неизвестное испытание — отказ; итог —
## одно событие `challenge_finished` со всем составом.
func test_challenge_needs_its_seed_and_reports_result_once() -> void:
	var router := _add_router()
	var results: Array[Dictionary] = []
	router.challenge_finished.connect(func(result: Dictionary) -> void: results.append(result))
	var level := LevelData.load(POLYGON_LEVEL, _config)
	var challenge: Dictionary = _challenge(level, POLYGON_CHALLENGE)
	assert_eq(_host.seed(), 0, "миссия — прежнее зерно 0")
	assert_false(_host.start_challenge(level, POLYGON_CHALLENGE), "мир с чужим зерном — отказ")
	assert_engine_error("зерно мира")
	assert_true(_host.setup_seeded(_config, int(challenge["seed"])), "мир с зерном испытания")
	assert_eq(_host.seed(), int(challenge["seed"]))
	assert_false(_host.setup_seeded(_config, -1), "отрицательное зерно — отказ")
	assert_engine_error("отрицательное")
	var target := _host.spawn_agent(CHALLENGE_TARGET, &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	_report(target, Vector3.ZERO)
	assert_false(_host.start_challenge(level, "no_such_challenge"), "неизвестное испытание — отказ")
	assert_engine_error("no_such_challenge")
	assert_true(_host.challenge_progress().is_empty(), "до старта испытания хода нет")
	assert_true(_host.start_challenge(level, POLYGON_CHALLENGE), "испытание начато")
	_assert_progress(_host.challenge_progress())
	assert_true(_host.push(WorldCommands.takedown(target)), "устранение принято")
	var done := func() -> bool: return not results.is_empty()
	assert_true(await SceneHelpers.wait_for(get_tree(), done, MISSION_WAIT_FRAMES), "итог пришёл")
	await wait_physics_frames(5)
	assert_eq(results.size(), 1, "итог — один")
	assert_true(_host.challenge_progress().is_empty(), "после итога хода нет")
	if results.is_empty():
		return
	var result := results[0]
	assert_eq(result["challenge"], POLYGON_CHALLENGE)
	assert_true(result["success"], "цель устранена — успех")
	assert_eq(result["reason"], "completed")
	assert_eq(result["reason_agent"], "")
	assert_gt(float(result["time_s"]), 0.0)
	assert_lt(float(result["score"]), 1000.0, "время вычтено")
	var metrics: Dictionary = result["metrics"]
	assert_eq(int(metrics["takedowns"]), 1, "устранение посчитано")
	assert_eq(int(metrics["wasted_presses"]), 0)
	assert_eq(typeof(metrics.get("climb_height_m")), TYPE_FLOAT, "набор высоты без рывка — число, м")
	var counters := metrics.duplicate()
	counters.erase("climb_height_m")
	_assert_counts(counters, ["blinks", "wasted_presses", "takedowns", "mantles", "blink_outcomes", "wasted_by_reason"])
	_assert_counts(metrics["blink_outcomes"], ["stand", "hang", "fall"])
	_assert_counts(metrics["wasted_by_reason"],
		["too_far", "height_gap", "not_behind", "victim_alerted", "obstructed", "no_room"])


## Снимок HUD (п. 3): весь состав есть и до `setup`, и в спокойном мире; союзник,
## услышавший крик, — источник наивысшей тревоги (поиск).
func test_hud_snapshot_has_full_composition() -> void:
	var idle := WorldHost.new()
	var before_setup := idle.hud_snapshot()
	idle.free()
	for snapshot: Dictionary in [before_setup, _host.hud_snapshot()]:
		assert_eq(snapshot.keys(), HUD_KEYS, "состав снимка")
		_assert_types(snapshot, [TYPE_INT, TYPE_NIL, TYPE_NIL, TYPE_NIL, TYPE_FLOAT])
		assert_eq(snapshot.get("alert"), WorldHost.AWARENESS_UNAWARE, "тревоги нет")
		assert_eq(snapshot.get("blink_cooldown"), 0.0, "телепорт готов")


## Подозревающий вдали от игрока: источник тревоги и подозревающий — числа, расстояние — от цели
## игрока до его ступней.
func test_hud_snapshot_types_with_suspect() -> void:
	var far := _host.spawn_agent("far", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	_report(far, Vector3.ZERO)
	var feet := Vector3(0.0, 0.0, -SUSPECT_DISTANCE)
	_host.report_target(WorldHost.PLAYER_TARGET, &"player", feet, 1.0,
		PackedStringArray(["Head", "Chest", "Feet"]),
		PackedVector3Array([feet + Vector3.UP * 1.62, feet + Vector3.UP * 0.9, feet + Vector3.UP * 0.35]))
	var suspected := func() -> bool: return _host.hud_snapshot().get("suspect_agent") != null
	assert_true(await SceneHelpers.wait_for(get_tree(), suspected, SUSPECT_WAIT_FRAMES), "охранник заподозрил")
	var snapshot := _host.hud_snapshot()
	assert_eq(snapshot.keys(), HUD_KEYS, "состав снимка")
	_assert_types(snapshot, [TYPE_INT, TYPE_INT, TYPE_INT, TYPE_FLOAT, TYPE_FLOAT])
	assert_eq(snapshot.get("alert"), WorldHost.AWARENESS_SUSPICIOUS)
	assert_eq(snapshot.get("alert_agent"), far)
	assert_eq(snapshot.get("suspect_agent"), far)
	assert_almost_eq(float(snapshot.get("suspect_distance")), SUSPECT_DISTANCE, 0.001)


func test_hud_snapshot_names_guard_who_heard_alarm() -> void:
	var watcher := _host.spawn_agent("watcher", &"guard", Vector3.ZERO, Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	var buddy := _host.spawn_agent("buddy", &"guard", Vector3(3.0, 0.0, 0.0), Vector3.FORWARD,
		PackedVector3Array(), PackedFloat32Array(), PackedVector2Array())
	_report(watcher, Vector3.ZERO)
	_report(buddy, Vector3(3.0, 0.0, 0.0))
	_host.push(WorldCommands.raise_alarm(watcher, Vector3(0.0, 0.0, -5.0)))
	var searching := func() -> bool: return _host.hud_snapshot().get("alert") == WorldHost.AWARENESS_SEARCHING
	assert_true(await SceneHelpers.wait_for(get_tree(), searching, ALARM_WAIT_FRAMES), "союзник услышал крик")
	var snapshot := _host.hud_snapshot()
	assert_eq(snapshot.get("alert"), WorldHost.AWARENESS_SEARCHING, "союзник ищет")
	assert_eq(snapshot.get("alert_agent"), buddy, "источник — союзник")


func _assert_types(snapshot: Dictionary, types: Array) -> void:
	for i in HUD_KEYS.size():
		assert_eq(typeof(snapshot.get(HUD_KEYS[i])), types[i], "тип поля %s" % HUD_KEYS[i])


func _report(agent: int, feet: Vector3) -> void:
	_host.report_agent_pose(agent, feet, Vector3.FORWARD, feet + Vector3.UP, feet + EYE, Vector3.FORWARD, false)


func _add_router() -> EventRouter:
	var router := EventRouter.new()
	add_child_autofree(router)
	router.bind(_host)
	router.noise.connect(_on_noise)
	router.agent_down.connect(func(agent: int, kind: int, cause: int, by: int) -> void:
		_downs.append([agent, kind, cause, by]))
	router.takedown_refused.connect(func(victim: int, reason: int) -> void: _refusals.append(Vector2i(victim, reason)))
	return router


func _on_noise(event: int, position: Vector3, radius: float) -> void:
	_heard.append({"event": event, "position": position, "radius": radius})


## Данные испытания `id` из словаря уровня.
func _challenge(level: LevelData, id: String) -> Dictionary:
	for each: Dictionary in level.to_dictionary().get("challenges", []):
		if each["id"] == id:
			return each
	return {}


## Контракт метрик итога испытания (`dict.rs`, строка `summary`): ровно эти ключи, счётчики — целые,
## вложенные разделы — словари.
func _assert_counts(dict: Dictionary, keys: Array) -> void:
	var actual := dict.keys()
	actual.sort()
	var expected := keys.duplicate()
	expected.sort()
	assert_eq(actual, expected, "ключи метрик")
	for key: String in keys:
		var value: Variant = dict.get(key)
		var ok := typeof(value) == TYPE_INT or typeof(value) == TYPE_DICTIONARY
		assert_true(ok, "%s — целое или словарь, а не %s" % [key, type_string(typeof(value))])


## Ход идущего испытания (строка «aborted»): `challenge`, `time_s` (число) и `metrics` — те же
## ключи и типы, что в итоге.
func _assert_progress(progress: Dictionary) -> void:
	var keys := progress.keys()
	keys.sort()
	assert_eq(keys, ["challenge", "metrics", "time_s"], "ключи хода испытания")
	assert_eq(progress.get("challenge"), POLYGON_CHALLENGE)
	assert_eq(typeof(progress.get("time_s")), TYPE_FLOAT, "время — число")
	assert_gte(float(progress.get("time_s", -1.0)), 0.0)
	var metrics: Dictionary = progress.get("metrics", {})
	assert_eq(typeof(metrics.get("climb_height_m")), TYPE_FLOAT, "набор высоты — число")
	var counters := metrics.duplicate()
	counters.erase("climb_height_m")
	_assert_counts(counters, ["blinks", "wasted_presses", "takedowns", "mantles", "blink_outcomes", "wasted_by_reason"])
