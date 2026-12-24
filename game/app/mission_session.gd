class_name MissionSession
extends Node
## Одна миссия на одном уровне: мир ядра, роутер событий, уровень, игрок, двери, охрана,
## позы, HUD, отладка и директор миссии. Собирает их при входе в дерево и раздаёт контекст.
## Глобальных синглтонов (автозагрузок) в проекте нет: всё, что нужно персонажам, приходит сверху
## через `GameContext`.
##
## Это единственная сборка уровня: её создаёт `SceneFlow` на каждую миссию и разбирает целиком, а
## `Main` старой гавани (до Б11) — её наследник. Отказ сборки — `failure_key` (ключ `strings.csv`)
## и баннер HUD; уровень тогда не играет.

const FAIL_CONFIG := &"HUD_FATAL_CONFIG"
const FAIL_SCENE := &"FLOW_FAIL_SCENE"
const FAIL_LEVEL_DATA := &"FLOW_FAIL_LEVEL_DATA"
const FAIL_WORLD := &"FLOW_FAIL_WORLD"
const FAIL_UNKNOWN_CHALLENGE := &"FLOW_FAIL_UNKNOWN_CHALLENGE"

@export var level_scene: PackedScene
@export var player_scene: PackedScene
## Что считается геометрией для лучей телепорта и поиска уступов.
@export_flags_3d_physics var traversal_geometry_mask: int = 0
## Что мешает телу встать в точке прибытия (геометрия и персонажи).
@export_flags_3d_physics var traversal_body_mask: int = 0

@onready var _world_host: WorldHost = %WorldHost
@onready var _events: EventRouter = %EventRouter
@onready var _poses: WorldPoses = %WorldPoses
@onready var _mission: MissionDirector = %Mission
@onready var _world: Node3D = %World
@onready var _debug_view: StealthDebugView = %DebugView

## HUD миссии: задаётся до входа в дерево. У `SceneFlow` он в `UiRoot`, у `Main` — дочерний узел.
var hud: Hud
## Настройки игры и графики. Не заданы до входа в дерево — загружаются из проекта.
var config: GameConfig
var graphics: GraphicsSettings
var context: GameContext
var level: Level
## Почему миссия не собралась (ключ `strings.csv`); пусто — собрана и начата.
var failure_key: StringName = &""
## Испытание уровня (`challenges/<id>.toml`): задаётся до входа в дерево; пусто — миссия уровня.
var challenge_id: String = ""
## Каталог записей трека для `TrackRecorder` этой миссии.
var track_directory: String = TrackRecorder.DEFAULT_DIRECTORY
## Данные испытания из `LevelData` (зерно, старт, цели); пусто — не испытание.
var _challenge: Dictionary = {}
## Охранники, ждущие своего агента (`AgentSpawned`), по id в мире.
var _placed_guards: Dictionary = {}


func _ready() -> void:
	failure_key = _assemble()
	if not failure_key.is_empty() and hud != null:
		hud.show_fatal(failure_key)


## Директор миссии этой сессии.
func mission() -> MissionDirector:
	return _mission


## Мир ядра этой сессии.
func world_host() -> WorldHost:
	return _world_host


## Прогон уходит (F9, меню, конец теста — сессия покидает дерево; закрытие окна): испытание без
## итога пишет `summary` с `aborted`. Итог уже был — ничего. Запись — одна короткая строка,
## выходу она не мешает. Итог, который ядро решило, но роутер ещё не раздал (уход в тот же кадр),
## не пишется ни так, ни так: строка `run` без `summary` — тоже прерванный прогон. Раздавать
## события при выходе нельзя — их слушатели (директор, поток сцен) уже разбирают миссию.
func _exit_tree() -> void:
	_abort_track()


func _notification(what: int) -> void:
	if what == NOTIFICATION_WM_CLOSE_REQUEST:
		_abort_track()


func _abort_track() -> void:
	if _challenge.is_empty() or context == null or context.track == null:
		return
	context.track.write_aborted(_world_host.challenge_progress())


## Данные испытания (зерно, старт, ограничения, счёт); пусто — не испытание.
func challenge_data() -> Dictionary:
	return _challenge


## Применяет значения пресета графики (`GraphicsSettings.effective()`) к вьюпорту и уровню.
func apply_graphics(values: Dictionary) -> void:
	LevelGraphics.apply_viewport(get_viewport(), values)
	level.apply_graphics(LevelGraphics.new(context.config, values))


## Вся сборка по порядку; возвращает ключ отказа или пусто.
func _assemble() -> StringName:
	# Только для `Main` старой гавани (у неё нет `App` и `GameServices`): удалить при Б11, тогда
	# настройки всегда приходят от `SceneFlow`.
	if config == null:
		config = GameServices.load_config()
	if config != null and graphics == null:
		graphics = GameServices.load_graphics(config)
	if config == null or graphics == null:
		return FAIL_CONFIG

	_events.bind(_world_host)
	var traversal := TraversalSolver.create(config, traversal_geometry_mask, traversal_body_mask)
	context = GameContext.new(config, _world_host, _events, traversal)
	context.track = TrackRecorder.new(track_directory)

	# Мир миссии создаётся до уровня, как прежде; мир испытания — после: его зерно в данных уровня.
	if challenge_id.is_empty():
		_world_host.setup(config)
	var failure := _add_level()
	if failure.is_empty() and not challenge_id.is_empty():
		failure = _setup_challenge_world()
	if not failure.is_empty():
		return failure
	apply_graphics(graphics.effective())
	_add_player()
	if not _bind_doors() or not _spawn_guards():
		# Охранник без агента не исполним, а цель миссии без него засчиталась бы сама; дверь вне мира
		# никто не откроет. Уровень не запускается (громко, как при битых настройках), а не играет с
		# дырой в охране или в дверях.
		return FAIL_WORLD
	_poses.bind(context)

	hud.bind(context, _mission)
	_debug_view.bind(context)
	if not _mission.start(context, level, _challenge):
		# Мир отказал миссии (цели нет среди агентов): ошибка уже в журнале.
		return FAIL_WORLD
	_begin_track()
	return &""


## Данные испытания `id` из словаря данных уровня (`challenges`); пусто — нет данных или испытания.
static func find_challenge(data: LevelData, id: String) -> Dictionary:
	if data == null:
		return {}
	for each: Dictionary in data.to_dictionary().get("challenges", []):
		if each["id"] == id:
			return each
	return {}


## Мир испытания с зерном из его данных. Испытания нет в данных уровня — отказ.
func _setup_challenge_world() -> StringName:
	_challenge = find_challenge(level.data(), challenge_id)
	if _challenge.is_empty():
		push_error("Испытания «%s» нет в данных уровня «%s»" % [challenge_id, level.level_id])
		return FAIL_UNKNOWN_CHALLENGE
	if not _world_host.setup_seeded(config, int(_challenge["seed"])):
		return FAIL_WORLD
	return &""


## Строка `run` трека и подписка на итог. Пока пишут только испытания (переходное).
func _begin_track() -> void:
	if _challenge.is_empty():
		return
	var fields := TrackRecorder.run_fields(level.level_id, _world_host.seed(), challenge_id, graphics.preset_id)
	if context.track.begin_run(fields):
		context.track.listen(_events)


func _add_level() -> StringName:
	if level_scene == null:
		return FAIL_SCENE
	var root := level_scene.instantiate()
	if not root is Level:
		push_error("Сцена %s — не уровень (корень не Level)" % level_scene.resource_path)
		if root != null:
			root.free()
		return FAIL_SCENE
	level = root as Level
	_world.add_child(level)
	if not level.prepare(config):
		# Битые данные уровня (в том числе `mission.toml`) — как битые настройки: уровень не запускается.
		return FAIL_LEVEL_DATA
	return &""


func _add_player() -> void:
	var player := player_scene.instantiate() as Player
	_world.add_child(player)
	player.global_transform = level.player_spawn.global_transform
	if _challenge.get("start") is Dictionary:
		# Старт испытания: ступни и взгляд из его данных.
		var start: Dictionary = _challenge["start"]
		var facing: Array = start["facing"]
		player.global_position = LevelDataMath.point(start["position"])
		player.rotation = Vector3(0.0, atan2(-float(facing[0]), -float(facing[1])), 0.0)
	# Интерполяция физики не должна «вести» игрока из начала координат в точку появления.
	player.reset_physics_interpolation()
	context.player = player
	context.guards = _challenge_guards(level.guards())
	player.bind_context(context)


## Охрана испытания (`challenges/<id>.toml guards`): охранники не из списка уходят из уровня
## вместе с маршрутом и в мир не попадают. Поля нет (или не испытание) — вся охрана уровня.
func _challenge_guards(all: Array[Guard]) -> Array[Guard]:
	var listed: Variant = _challenge.get("guards")
	if not listed is Array:
		return all
	var active: Array[Guard] = []
	for guard in all:
		if (listed as Array).has(guard.content_key()):
			active.append(guard)
			continue
		if guard.patrol_route != null:
			guard.patrol_route.free()
		guard.free()
	return active


## Двери уровня — в мире ядра: состояние ведёт ядро, дверь исполняет его события; их зоны
## взаимодействия — в выборе объекта героя (`InteractionService`). `false` — мир кому-то отказал
## (пустой или повторный id): ошибка уже в журнале.
func _bind_doors() -> bool:
	context.interaction = InteractionService.new(_world_host, config)
	var all_bound := true
	for door in level.doors():
		all_bound = door.bind_context(context) and all_bound
	return all_bound


## Охрана уровня — агенты мира ядра: каждый охранник просит мир создать агента, а
## связывает узел с агентом событие `AgentSpawned`. События раздаются сразу, до первого кадра.
## `false` — мир кому-то отказал (дубль id, неизвестный архетип): ошибка уже в журнале.
func _spawn_guards() -> bool:
	_events.agent_spawned.connect(_on_agent_spawned)
	var all_spawned := true
	for guard in context.guards:
		guard.bind_context(context)
		if guard.request_spawn(_world_host):
			_placed_guards[guard.content_key()] = guard
		else:
			all_spawned = false
	_events.dispatch_pending()
	return all_spawned


## Агент появился в мире: узел охранника с тем же id связывается с ним. Узла под агента нет — так
## будет у подкреплений и загрузки, пока их узлы не создаёт `PopulationSpawner`.
func _on_agent_spawned(agent: int, content: String, _archetype: String, _position: Vector3, _forward: Vector3) -> void:
	var guard: Guard = _placed_guards.get(content)
	if guard == null:
		push_error("Агент %d «%s»: узла охранника нет" % [agent, content])
		return
	_placed_guards.erase(content)
	guard.bind_agent(agent)


## Отладочные клавиши миссии. Перезапуск и пауза — не здесь: их ведёт `SceneFlow` (у `Main` старой
## гавани — свой перезапуск).
func _unhandled_input(event: InputEvent) -> void:
	if event.is_action_pressed(InputActions.TOGGLE_DEBUG):
		_debug_view.toggle()
		if hud != null:
			hud.set_debug_visible(_debug_view.visible)
	elif event.is_action_pressed(InputActions.DEBUG_RELOAD_TUNING) and OS.is_debug_build() and context != null:
		# Перечитать TOML на лету: подбирать числа, не перезапуская игру.
		if context.config.reload():
			print("Настройки перечитаны")
