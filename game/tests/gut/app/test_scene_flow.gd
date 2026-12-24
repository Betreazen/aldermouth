extends GutTest
## Поток сцен: запуск `--level=<id>`, отказ загрузки с причиной, перезапуск и
## выход в меню полностью разбирают миссию, пауза останавливает такт мира, конец миссии — экран
## итога.

const APP_SCENE := "res://app/app.tscn"
const POLYGON := "test_polygon"
## Физических кадров игры до замеров: мир успевает сделать несколько тактов.
const PLAY_FRAMES := 5
## Кадров на освобождение узлов после `queue_free`.
const FREE_FRAMES := 3
## Перезапусков подряд в проверке утечек.
const RESTARTS := 3
## Физических кадров ходьбы до паузы, на паузе и после неё.
const WALK_FRAMES := 30
## Сколько игрок проходит за `WALK_FRAMES` после паузы хотя бы, м.
const MIN_WALKED := 0.5
## Патруль площади полигона (`placement.toml`): тело под паузой не двигается.
const PATROL := "street_patrol"

var _app: App


func before_each() -> void:
	_app = (load(APP_SCENE) as PackedScene).instantiate() as App
	_app.autostart = false
	get_tree().root.add_child(_app)


func after_each() -> void:
	get_tree().paused = false
	_app.queue_free()
	await _process_frames(FREE_FRAMES)


func test_level_argument_starts_mission() -> void:
	_app.flow.launch(PackedStringArray(["--level=" + POLYGON]))
	assert_eq(_app.flow.state, SceneFlow.State.LOADING, "уровень грузится в фоне")
	assert_true(_app.flow.loading_screen.visible, "экран загрузки виден")
	assert_true(await _wait_loaded(), "загрузка закончилась")
	assert_eq(_app.flow.state, SceneFlow.State.MISSION)
	var session := _app.flow.session
	assert_not_null(session, "сессия миссии создана")
	if session == null:
		return
	assert_eq(session.failure_key, &"", "сборка без отказа")
	assert_eq(session.level.level_id, POLYGON)
	assert_true(session.get_parent() == _app.world_slot, "миссия — в WorldSlot")
	assert_false(session.mission().current_objective_id().is_empty(), "миссия начата: задача видна")
	assert_false(_app.flow.loading_screen.visible, "экран загрузки скрыт")


func test_no_argument_shows_menu_with_levels_from_data() -> void:
	_app.flow.launch(PackedStringArray())
	assert_eq(_app.flow.state, SceneFlow.State.MENU)
	assert_true(_app.flow.main_menu.visible, "главное меню видно")
	assert_true(_app.flow.main_menu.level_ids().has(POLYGON), "полигон в списке уровней")
	assert_false(_app.flow.main_menu.level_ids().has("harbor"), "уровня без сцены в списке нет")
	assert_true(ResourceLoader.exists(_app.flow.main_menu.legacy_scene), "пункт старой гавани ведёт на её сцену")


func test_unknown_level_fails_with_reason() -> void:
	_app.flow.launch(PackedStringArray(["--level=no_such_level"]))
	assert_eq(_app.flow.state, SceneFlow.State.LOAD_FAILED)
	assert_eq(_app.flow.failure_key, SceneFlow.FAIL_UNKNOWN_LEVEL)
	assert_true(_app.flow.load_failed.visible, "экран отказа виден")
	assert_eq(_app.flow.load_failed.reason_key(), SceneFlow.FAIL_UNKNOWN_LEVEL, "причина на экране")
	assert_null(_app.flow.session, "миссии нет")


func test_scene_that_is_not_a_level_fails_with_reason() -> void:
	_app.flow.start_scene("res://ui/hud/hud.tscn")
	assert_true(await _wait_loaded(), "загрузка закончилась")
	assert_eq(_app.flow.state, SceneFlow.State.LOAD_FAILED)
	assert_push_error("не уровень")
	assert_eq(_app.flow.failure_key, MissionSession.FAIL_SCENE)
	assert_null(_app.flow.session, "битая миссия разобрана")
	await _process_frames(FREE_FRAMES)
	assert_eq(_app.world_slot.get_child_count(), 0, "в WorldSlot ничего не осталось")


## Три перезапуска подряд: каждый раз новый мир, узлов в WorldSlot и UiRoot столько же, сирот не
## прибавляется — двойные подписки и недоразобранные узлы были бы видны.
func test_restarts_in_a_row_tear_down_previous_mission() -> void:
	assert_true(await _start_polygon(), "миссия началась")
	await _physics_frames(PLAY_FRAMES)
	var nodes := _mission_node_count()
	var orphans := _orphan_count()
	var worlds: Array[WorldHost] = [_app.flow.session.world_host()]
	assert_gt(worlds[0].world_time(), 0.0, "мир первой миссии шёл")
	for i in RESTARTS:
		var old_session := _app.flow.session
		_app.flow.restart()
		assert_true(await _wait_loaded(), "перезапуск %d загрузился" % (i + 1))
		assert_eq(_app.flow.state, SceneFlow.State.MISSION)
		var world := _app.flow.session.world_host()
		assert_eq(world.world_time(), 0.0, "перезапуск %d: миссия с начала" % (i + 1))
		assert_false(worlds.has(world), "перезапуск %d: новый WorldHost" % (i + 1))
		worlds.append(world)
		await _physics_frames(PLAY_FRAMES)
		assert_false(is_instance_valid(old_session), "перезапуск %d: прежняя сессия освобождена" % (i + 1))
		assert_eq(_app.world_slot.get_child_count(), 1, "перезапуск %d: в WorldSlot одна миссия" % (i + 1))
		assert_eq(_mission_node_count(), nodes, "перезапуск %d: узлов столько же на том же кадре" % (i + 1))
		assert_eq(_orphan_count(), orphans, "перезапуск %d: сирот не прибавилось" % (i + 1))
	for i in worlds.size() - 1:
		assert_false(is_instance_valid(worlds[i]), "WorldHost %d освобождён" % i)


func test_exit_to_menu_tears_down_mission() -> void:
	_app.flow.show_menu()
	await _process_frames(FREE_FRAMES)
	var nodes_in_menu := _mission_node_count()
	assert_true(await _start_polygon(), "миссия началась")
	await _physics_frames(PLAY_FRAMES)
	var old_session := _app.flow.session
	var hud_count := _app.ui_root.get_child_count()

	_app.flow.show_menu()
	assert_eq(_app.flow.state, SceneFlow.State.MENU)
	assert_null(_app.flow.session, "миссии нет")
	await _process_frames(FREE_FRAMES)
	assert_false(is_instance_valid(old_session), "сессия освобождена")
	assert_eq(_app.world_slot.get_child_count(), 0, "WorldSlot пуст")
	assert_eq(_app.ui_root.get_child_count(), hud_count - 1, "HUD миссии убран из UiRoot")
	assert_eq(_mission_node_count(), nodes_in_menu, "узлов столько же, сколько в меню до миссии")


## Выход в меню во время загрузки: запрос дочитан и не висит, повторный выбор уровня стартует.
func test_menu_during_loading_then_level_starts() -> void:
	_app.flow.start_level(POLYGON)
	assert_eq(_app.flow.state, SceneFlow.State.LOADING)
	var path := LevelCatalog.resolve(POLYGON)
	_app.flow.show_menu()
	assert_eq(_app.flow.state, SceneFlow.State.MENU)
	assert_eq(ResourceLoader.load_threaded_get_status(path), ResourceLoader.THREAD_LOAD_INVALID_RESOURCE,
		"запроса загрузки больше нет")
	await _process_frames(FREE_FRAMES)
	assert_eq(_app.world_slot.get_child_count(), 0, "миссия не собралась")
	assert_true(await _start_polygon(), "повторный выбор уровня стартует миссию")


func test_restart_from_pause_unpauses_world() -> void:
	assert_true(await _start_polygon(), "миссия началась")
	_app.flow.pause()
	_app.flow.restart()
	assert_true(await _wait_loaded(), "перезапуск загрузился")
	assert_eq(_app.flow.state, SceneFlow.State.MISSION)
	assert_false(get_tree().paused, "пауза снята")
	assert_false(_app.flow.pause_menu.visible, "меню паузы скрыто")
	var world := _app.flow.session.world_host()
	await _physics_frames(PLAY_FRAMES)
	assert_gt(world.world_time(), 0.0, "мир новой миссии идёт")


func test_restart_from_summary() -> void:
	assert_true(await _start_polygon(), "миссия началась")
	_app.flow.session.mission().failed.emit(MissionDirector.CAUGHT_KEY)
	assert_eq(_app.flow.state, SceneFlow.State.SUMMARY)
	_app.flow.restart()
	assert_true(await _wait_loaded(), "перезапуск загрузился")
	assert_eq(_app.flow.state, SceneFlow.State.MISSION)
	assert_false(_app.flow.summary.visible, "экран итога скрыт")
	assert_false(_app.flow.session.mission().is_finished(), "миссия идёт заново")


## Esc через ввод вьюпорта: пауза ставится и снимается ровно один раз на нажатие.
func test_escape_key_pauses_and_resumes_once() -> void:
	assert_true(await _start_polygon(), "миссия началась")
	var states: Array[SceneFlow.State] = []
	_app.flow.state_changed.connect(func(state: SceneFlow.State) -> void: states.append(state))
	_tap(KEY_ESCAPE)
	assert_eq(states, [SceneFlow.State.PAUSED] as Array[SceneFlow.State], "одно нажатие — одна пауза")
	assert_true(get_tree().paused, "дерево на паузе")
	_tap(KEY_ESCAPE)
	assert_eq(states, [SceneFlow.State.PAUSED, SceneFlow.State.MISSION] as Array[SceneFlow.State],
		"второе нажатие — одно продолжение")
	assert_false(get_tree().paused, "пауза снята")


## F9 через ввод вьюпорта: один перезапуск на нажатие.
func test_restart_key_restarts_once() -> void:
	assert_true(await _start_polygon(), "миссия началась")
	var old_session := _app.flow.session
	var states: Array[SceneFlow.State] = []
	_app.flow.state_changed.connect(func(state: SceneFlow.State) -> void: states.append(state))
	_tap(KEY_F9)
	assert_eq(states, [SceneFlow.State.LOADING] as Array[SceneFlow.State], "одно нажатие — одна загрузка")
	assert_true(await _wait_loaded(), "перезапуск загрузился")
	assert_eq(_app.flow.state, SceneFlow.State.MISSION)
	assert_false(_app.flow.session == old_session, "новая сессия")


## Пауза останавливает и такт мира, и тела: идущий игрок и охранник на маршруте стоят.
func test_pause_stops_world_tick_and_bodies() -> void:
	assert_true(await _start_polygon(), "миссия началась")
	var session := _app.flow.session
	MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.move = Vector2(0.0, -1.0))
	await _physics_frames(WALK_FRAMES)
	var world := session.world_host()
	var patrol := SceneHelpers.guard(session, PATROL)
	var player := session.context.player
	_app.flow.pause()
	assert_eq(_app.flow.state, SceneFlow.State.PAUSED)
	assert_true(_app.flow.pause_menu.visible, "меню паузы видно")
	var paused_at := world.world_time()
	var patrol_at := patrol.global_position
	var player_at := player.global_position
	await _physics_frames(WALK_FRAMES)
	assert_eq(world.world_time(), paused_at, "на паузе время мира стоит")
	assert_eq(patrol.global_position, patrol_at, "на паузе охранник стоит")
	assert_eq(player.global_position, player_at, "на паузе игрок стоит, хотя ввод «вперёд» держится")

	_app.flow.resume()
	assert_eq(_app.flow.state, SceneFlow.State.MISSION)
	assert_false(_app.flow.pause_menu.visible, "меню паузы скрыто")
	await _physics_frames(WALK_FRAMES)
	assert_gt(world.world_time(), paused_at, "после паузы время мира идёт")
	assert_gt(player.global_position.distance_to(player_at), MIN_WALKED, "после паузы игрок снова идёт")


func test_mission_end_shows_summary() -> void:
	assert_true(await _start_polygon(), "миссия началась")
	_app.flow.session.mission().completed.emit(MissionDirector.COMPLETED_KEY)
	assert_eq(_app.flow.state, SceneFlow.State.SUMMARY)
	assert_true(_app.flow.summary.visible, "экран итога виден")
	assert_eq(_app.flow.summary.result_key(), MissionDirector.COMPLETED_KEY, "итог на экране")
	# Клик по экрану итога не должен дойти до игрока (`Player._unhandled_input` захватил бы мышь).
	assert_eq(_app.flow.summary.mouse_filter, Control.MOUSE_FILTER_STOP, "экран итога забирает клики")
	assert_eq(_app.flow.summary.get_rect().size, _app.flow.summary.get_viewport_rect().size,
		"экран итога — на весь экран")


func test_mission_failure_shows_summary() -> void:
	assert_true(await _start_polygon(), "миссия началась")
	_app.flow.session.mission().failed.emit(MissionDirector.CAUGHT_KEY)
	assert_eq(_app.flow.state, SceneFlow.State.SUMMARY)
	assert_eq(_app.flow.summary.result_key(), MissionDirector.CAUGHT_KEY, "итог на экране")


# --- Помощники -----------------------------------------------------------------------------------

func _start_polygon() -> bool:
	_app.flow.start_level(POLYGON)
	return await _wait_loaded() and _app.flow.state == SceneFlow.State.MISSION


## Ждёт конца фоновой загрузки (поток ушёл из LOADING). Возвращается из сигнала потока, в том же
## кадре, где собрана миссия: такт мира ещё не шёл.
func _wait_loaded() -> bool:
	await SceneHelpers.wait_loaded(_app)
	return _app.flow.state != SceneFlow.State.LOADING


## Нажатие и отпускание клавиши через ввод вьюпорта — тем же путём, что от клавиатуры.
func _tap(key: Key) -> void:
	for pressed: bool in [true, false]:
		var event := InputEventKey.new()
		event.physical_keycode = key
		event.pressed = pressed
		get_tree().root.push_input(event)


func _process_frames(count: int) -> void:
	for i in count:
		await get_tree().process_frame


func _physics_frames(count: int) -> void:
	for i in count:
		await get_tree().physics_frame


## Узлы потока: поддеревья WorldSlot и UiRoot (без узлов GUT и остального дерева).
func _mission_node_count() -> int:
	return _subtree_size(_app.world_slot) + _subtree_size(_app.ui_root)


func _subtree_size(node: Node) -> int:
	var count := 1
	for child in node.get_children():
		count += _subtree_size(child)
	return count


func _orphan_count() -> int:
	return int(Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT))
