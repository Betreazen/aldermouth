class_name SceneFlow
extends Node
## Поток сцен: главное меню → загрузка в фоне → миссия → итог; пауза поверх миссии;
## отказ загрузки с причиной. На каждую миссию создаёт `MissionSession` в `WorldSlot`, HUD в
## `UiRoot` (там же в отладочной сборке — выбор вариантов оформления, `ArtVariantPicker`, и режим
## проверки `--focus`, `FocusOverlay`), раздаёт им сервисы `App`, а при перезапуске и выходе в
## меню разбирает их целиком — без `reload_current_scene()`.
##
## Точка расширения сохранений: загрузка сохранения станет ещё одним входом в
## `_begin` — та же разборка миссии и та же фоновая загрузка уровня.

signal state_changed(state: State)

enum State { IDLE, MENU, LOADING, MISSION, PAUSED, SUMMARY, LOAD_FAILED }

## Аргументы запуска после `--`: `--level=<id>` и испытание уровня `--challenge=<id>`.
const LEVEL_ARG := "--level="
const CHALLENGE_ARG := "--challenge="
## Режим проверки (только отладочная сборка): подсветка набора из `data/debug/focus.toml` и старт
## героя у объекта по id.
const FOCUS_ARG := "--focus="
const SPAWN_ARG := "--spawn="
## `--spawn` ставит героя через столько физических кадров: сигнал кадра идёт до шага физики, и
## только после первого шага коллизия уровня видна запросам `body_fits`.
const SPAWN_WAIT_FRAMES := 2
const FAIL_UNKNOWN_LEVEL := &"FLOW_FAIL_UNKNOWN_LEVEL"
const FAIL_UNKNOWN_CHALLENGE := &"FLOW_FAIL_UNKNOWN_CHALLENGE"
const SESSION_SCENE := preload("res://app/mission_session.tscn")
const HUD_SCENE := preload("res://ui/hud/hud.tscn")

@export var services: GameServices
@export var ui_root: CanvasLayer
@export var world_slot: Node
@export var main_menu: MainMenu
@export var loading_screen: LoadingScreen
@export var pause_menu: PauseMenu
@export var summary: MissionSummary
@export var load_failed: LoadFailedScreen

var state: State = State.IDLE
## Сборка идущей миссии; `null` — миссии нет.
var session: MissionSession
## Причина последнего отказа загрузки (ключ `strings.csv`).
var failure_key: StringName = &""
## Что грузится или идёт: id уровня (пусто — сцена стенда) и путь сцены. Перезапуск берёт их же.
var _level_id: String = ""
var _scene_path: String = ""
## Идущее испытание уровня; пусто — обычная миссия. Перезапуск берёт его же.
var _challenge_id: String = ""
var _hud: Hud
## Отладочный выбор варианта оформления (только отладочная сборка и уровень с вариантами).
var _art_picker: ArtVariantPicker
## Режим проверки из ключей запуска: набор подсветки и id объекта старта; пусто — выключено.
## Держатся до выхода из игры: перезапуск и другой уровень из меню — с той же подсветкой.
var _focus_set: String = ""
var _spawn_id: String = ""
var _focus: FocusOverlay


func _ready() -> void:
	set_process(false)
	main_menu.level_chosen.connect(start_level)
	main_menu.challenge_chosen.connect(start_challenge)
	main_menu.legacy_chosen.connect(_open_legacy)
	main_menu.quit_chosen.connect(get_tree().quit)
	pause_menu.resume_chosen.connect(resume)
	pause_menu.restart_chosen.connect(restart)
	pause_menu.menu_chosen.connect(show_menu)
	summary.restart_chosen.connect(restart)
	summary.menu_chosen.connect(show_menu)
	load_failed.menu_chosen.connect(show_menu)
	_show_only(null)


## Запуск игры: `--level=<id>` — сразу этот уровень, с `--challenge=<id>` — его испытание; без
## уровня — главное меню. `--focus=<набор>` и `--spawn=<id>` — режим проверки (`FocusOverlay`,
## только отладочная сборка).
func launch(args: PackedStringArray) -> void:
	var level := ""
	var challenge := ""
	for arg in args:
		if arg.begins_with(LEVEL_ARG):
			level = arg.trim_prefix(LEVEL_ARG)
		elif arg.begins_with(CHALLENGE_ARG):
			challenge = arg.trim_prefix(CHALLENGE_ARG)
		elif arg.begins_with(FOCUS_ARG):
			_focus_set = arg.trim_prefix(FOCUS_ARG)
		elif arg.begins_with(SPAWN_ARG):
			_spawn_id = arg.trim_prefix(SPAWN_ARG)
	if level.is_empty():
		show_menu()
	elif challenge.is_empty():
		start_level(level)
	else:
		start_challenge(level, challenge)


## Главное меню: идущая миссия разбирается.
func show_menu() -> void:
	_end_mission()
	var config := services.config if services.reload() else null
	var entries: Array[Dictionary] = []
	for id in LevelCatalog.launchable():
		entries.append(LevelCatalog.entry(id, config))
	main_menu.show_levels(entries)
	_enter(State.MENU, main_menu)


## Уровень из данных по id; неизвестный id — отказ загрузки.
func start_level(id: String) -> void:
	var path := LevelCatalog.resolve(id)
	if path.is_empty():
		_end_mission()
		_fail(FAIL_UNKNOWN_LEVEL, id)
		return
	_begin(id, path)


## Испытание `challenge` уровня `id`; неизвестный уровень или испытание — отказ
## загрузки с причиной.
func start_challenge(id: String, challenge: String) -> void:
	var path := LevelCatalog.resolve(id)
	var reason := &""
	if path.is_empty():
		reason = FAIL_UNKNOWN_LEVEL
	elif not LevelCatalog.challenges(id).has(challenge):
		reason = FAIL_UNKNOWN_CHALLENGE
	if not reason.is_empty():
		_end_mission()
		_fail(reason, "%s/%s" % [id, challenge])
		return
	_begin(id, path, challenge)


## Сцена уровня по пути — стенды тестов, у которых нет папки данных.
func start_scene(path: String) -> void:
	_begin("", path)


## Та же миссия (или испытание — с тем же зерном из данных) заново: прежняя разбирается целиком.
func restart() -> void:
	if not _scene_path.is_empty():
		_begin(_level_id, _scene_path, _challenge_id)


## Пауза поверх миссии: такт мира и физика стоят (`SceneTree.paused`), `WorldSlot` пауза
## останавливает, `SceneFlow` и `UiRoot` — нет.
func pause() -> void:
	if state != State.MISSION:
		return
	get_tree().paused = true
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
	_enter(State.PAUSED, pause_menu)


func resume() -> void:
	if state != State.PAUSED:
		return
	get_tree().paused = false
	Input.mouse_mode = Input.MOUSE_MODE_CAPTURED
	_enter(State.MISSION, null)


func _unhandled_input(event: InputEvent) -> void:
	if event.is_action_pressed(InputActions.PAUSE) and state in [State.MISSION, State.PAUSED]:
		if state == State.MISSION:
			pause()
		else:
			resume()
		get_viewport().set_input_as_handled()
	elif event.is_action_pressed(InputActions.RESTART_MISSION) and state in [State.MISSION, State.PAUSED, State.SUMMARY]:
		restart()
		get_viewport().set_input_as_handled()


func _process(_delta: float) -> void:
	var progress: Array = []
	var status := ResourceLoader.load_threaded_get_status(_scene_path, progress)
	if status == ResourceLoader.THREAD_LOAD_IN_PROGRESS:
		loading_screen.set_progress(float(progress[0]) if not progress.is_empty() else 0.0)
		return
	set_process(false)
	if status == ResourceLoader.THREAD_LOAD_LOADED:
		_start_mission(ResourceLoader.load_threaded_get(_scene_path) as PackedScene)
	else:
		_fail(MissionSession.FAIL_SCENE, _subject())


## Разбирает прежнюю миссию и начинает фоновую загрузку сцены уровня; `challenge` — испытание уровня
## (пусто — обычная миссия).
func _begin(id: String, path: String, challenge: String = "") -> void:
	_end_mission()
	failure_key = &""
	_level_id = id
	_scene_path = path
	_challenge_id = challenge
	# Каждая новая миссия — со свежими настройками с диска (подменённые тестом остаются).
	if not services.reload():
		_fail(MissionSession.FAIL_CONFIG, _subject())
		return
	if not ResourceLoader.exists(path, "PackedScene") \
			or ResourceLoader.load_threaded_request(path, "PackedScene") != OK:
		_fail(MissionSession.FAIL_SCENE, _subject())
		return
	loading_screen.set_progress(0.0)
	_enter(State.LOADING, loading_screen)
	set_process(true)


## Собирает миссию из загруженной сцены: HUD — в `UiRoot`, сессия — в `WorldSlot`.
func _start_mission(scene: PackedScene) -> void:
	_hud = HUD_SCENE.instantiate() as Hud
	ui_root.add_child(_hud)
	ui_root.move_child(_hud, 0)
	session = SESSION_SCENE.instantiate() as MissionSession
	session.level_scene = scene
	session.config = services.config
	session.graphics = services.graphics
	session.hud = _hud
	session.challenge_id = _challenge_id
	session.track_directory = services.track_directory
	world_slot.add_child(session)
	if not session.failure_key.is_empty():
		var reason := session.failure_key
		_end_mission()
		_fail(reason, _subject())
		return
	session.mission().completed.connect(_on_mission_over)
	session.mission().failed.connect(_on_mission_over)
	_art_picker = ArtVariantPicker.attach(ui_root, session.level, OS.is_debug_build())
	_focus = FocusOverlay.attach(ui_root, session.level, _focus_set, OS.is_debug_build())
	if _focus != null:
		# Стрелка подсветки — выше справки HUD; подсветка о HUD не знает, связывает поток сцен.
		_focus.bottom_reserve = _hud.help_reserve
	if not _spawn_id.is_empty():
		_place_at_spawn_id(session)
	_enter(State.MISSION, null)


## `--spawn`: герой встаёт у объекта через `SPAWN_WAIT_FRAMES` физических кадров миссии — тогда
## коллизия уровня уже в пространстве физики и проверка места (`body_fits`) видит стены. Миссия за
## это время могла смениться — тогда ничего.
func _place_at_spawn_id(placed: MissionSession) -> void:
	for i: int in SPAWN_WAIT_FRAMES:
		await get_tree().physics_frame
	if not is_instance_valid(placed) or placed != session:
		return
	FocusOverlay.place_player(placed.context.player, placed.level, _spawn_id, OS.is_debug_build())


## Миссия кончилась: экран итога поверх мира, выбор — перезапуск или меню. Мир идёт дальше, как и
## прежде (управление игрока директор уже выключил): тесты механик проверяют его и после итога.
## Клики по экрану итога забирает его затемнение, к игроку они не доходят.
func _on_mission_over(message_key: StringName) -> void:
	if state != State.MISSION:
		return
	summary.show_result(message_key, session.mission().challenge_result(), session.challenge_data())
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
	_enter(State.SUMMARY, summary)


## Разбирает миссию целиком: сессия и HUD уходят из дерева сразу (такт и физика прежнего мира
## больше не идут) и освобождаются в конце кадра. Недогруженная сцена дожидается и отпускается.
func _end_mission() -> void:
	_drop_pending_load()
	get_tree().paused = false
	if session != null:
		world_slot.remove_child(session)
		session.queue_free()
		session = null
	if _hud != null:
		ui_root.remove_child(_hud)
		_hud.queue_free()
		_hud = null
	if _art_picker != null:
		ui_root.remove_child(_art_picker)
		_art_picker.queue_free()
		_art_picker = null
	if _focus != null:
		ui_root.remove_child(_focus)
		_focus.queue_free()
		_focus = null


func _fail(reason: StringName, subject: String) -> void:
	failure_key = reason
	push_warning("Уровень «%s» не загрузился: %s" % [subject, reason])
	load_failed.show_reason(reason, subject)
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
	_enter(State.LOAD_FAILED, load_failed)


## Переход к старой гавани (до Б11): её сцена — сама себе корень, `App` уходит.
func _open_legacy(path: String) -> void:
	_end_mission()
	# Esc в гавани вернёт в эту же сцену `App` (до Б11, своей паузы у гавани нет).
	Main.return_scene = get_tree().current_scene.scene_file_path
	get_tree().change_scene_to_file(path)


func _subject() -> String:
	return _level_id if not _level_id.is_empty() else _scene_path


func _enter(new_state: State, screen: Control) -> void:
	state = new_state
	_show_only(screen)
	if new_state == State.MENU:
		Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
	state_changed.emit(new_state)


func _show_only(screen: Control) -> void:
	for each: Control in [main_menu, loading_screen, pause_menu, summary, load_failed]:
		each.visible = each == screen


## `App` уходит (выход, конец теста): недогруженная сцена дочитывается, мышь отпускается.
func _exit_tree() -> void:
	_drop_pending_load()
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE


## Недогруженная сцена (идёт опрос загрузки) дожидается и отпускается: запрос не висит в загрузчике.
func _drop_pending_load() -> void:
	if is_processing():
		set_process(false)
		ResourceLoader.load_threaded_get(_scene_path)
