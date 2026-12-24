class_name InteractionService
extends RefCounted
## Выбор объекта взаимодействия в фокусе героя и нажатие F. Живёт в `GameContext`.
##
## Раз в кадр игрока (`update`) выбирает объект: сначала луч взгляда по зонам `Interactable` (слой
## `triggers`), иначе ближайший в конусе вокруг взгляда. Дальность и угол — `interaction.toml
## [focus]`. Объект за стеной не выбирается: луч от глаз до его середины не должен упираться в
## геометрию, кроме тела самого объекта (створки). Для выбранного сервис спрашивает ядро
## (`WorldHost.query_interact`): что сделает F и почему нельзя. F (`interact`) кладёт команду
## `Interact` даже при отказе: ядро ответит событием отказа, по нему дверь гремит ручкой.
##
## Подсказка — ключ `strings.csv` (`prompt_key`), до `PromptService` (М19) её показывает `Player`
## через `GameContext.show_prompt`. Устранения здесь нет: оно на ЛКМ и V.

const MAX_DISTANCE_PATH := "interaction.focus.max_distance"
const CONE_PATH := "interaction.focus.cone_deg"
## Сколько чужих зон слоя `triggers` луч взгляда пропускает подряд, прежде чем сдаться.
const MAX_RAY_SKIPS := 4

## Объект в фокусе или null.
var focused: Interactable = null
## Ответ ядра о `focused` (`{allowed, verb, refusal}`); пустой — объекта нет.
var answer: Dictionary = {}

var _world: WorldHost
var _items: Array[Interactable] = []
var _max_distance: float
var _cos_cone: float
var _ray := PhysicsRayQueryParameters3D.new()
## Исключения лучей: один массив на сервис, без новых в каждом кадре.
var _skip: Array[RID] = []


func _init(world: WorldHost, config: GameConfig) -> void:
	_world = world
	_max_distance = float(config.value(MAX_DISTANCE_PATH))
	_cos_cone = cos(deg_to_rad(float(config.value(CONE_PATH))))


## Объект уровня, который можно выбрать (ставит владелец, например `Door.bind_context`).
func add(item: Interactable) -> void:
	if not _items.has(item):
		_items.append(item)


## Выбор объекта в фокусе: глаза `eye`, взгляд `aim` (единичный), `exclude` — тело героя.
func update(space: PhysicsDirectSpaceState3D, eye: Vector3, aim: Vector3, exclude: Array[RID]) -> void:
	focused = _on_ray(space, eye, aim, exclude)
	if focused == null:
		focused = _in_cone(space, eye, aim, exclude)
	answer = {} if focused == null else _world.query_interact(focused.kind, focused.content_id)


## F: команда `Interact` для объекта в фокусе. `false` — объекта нет или мир не принял команду.
func interact() -> bool:
	if focused == null:
		return false
	return _world.push(WorldCommands.interact(focused.kind, focused.content_id))


## Подсказка для объекта в фокусе (ключ `strings.csv`); пусто — подсказки нет.
func prompt_key() -> StringName:
	if answer.is_empty():
		return &""
	match int(answer["refusal"]):
		WorldHost.REFUSAL_NONE:
			return &"HUD_PROMPT_DOOR_CLOSE" if int(answer["verb"]) == WorldHost.VERB_CLOSE else &"HUD_PROMPT_DOOR_OPEN"
		WorldHost.REFUSAL_LOCKED:
			return &"HUD_PROMPT_DOOR_LOCKED"
		WorldHost.REFUSAL_BLOCKED:
			return &"HUD_PROMPT_DOOR_BLOCKED"
		_:
			return &""


## Подсказка — пояснение отказа, а не действие.
func prompt_dimmed() -> bool:
	return not answer.is_empty() and not bool(answer["allowed"])


## Первый объект на луче взгляда. Другие зоны слоя `triggers` (вода, эвакуация) луч пропускает:
## их не больше `MAX_RAY_SKIPS` подряд.
func _on_ray(space: PhysicsDirectSpaceState3D, eye: Vector3, aim: Vector3, exclude: Array[RID]) -> Interactable:
	_skip.assign(exclude)
	for i in MAX_RAY_SKIPS:
		_ray.from = eye
		_ray.to = eye + aim * _max_distance
		_ray.collision_mask = PhysicsLayers.TRIGGERS
		_ray.collide_with_areas = true
		_ray.collide_with_bodies = false
		_ray.exclude = _skip
		var hit := space.intersect_ray(_ray)
		if hit.is_empty():
			return null
		var item := hit["collider"] as Interactable
		if item != null and _items.has(item):
			return item if _visible(space, eye, item, exclude) else null
		_skip.append(hit["rid"] as RID)
	return null


## Ближайший видимый объект в конусе взгляда; при равных расстояниях — первый по порядку
## регистрации (порядок дверей уровня), выбор детерминирован.
func _in_cone(space: PhysicsDirectSpaceState3D, eye: Vector3, aim: Vector3, exclude: Array[RID]) -> Interactable:
	var best: Interactable = null
	var best_distance := INF
	for item in _items:
		if not is_instance_valid(item) or not item.is_inside_tree():
			continue
		var to := item.focus_point() - eye
		var distance := to.length()
		if distance > _max_distance or distance >= best_distance or distance <= 0.0:
			continue
		if aim.dot(to / distance) < _cos_cone or not _visible(space, eye, item, exclude):
			continue
		best = item
		best_distance = distance
	return best


## Между глазами и серединой объекта нет геометрии, кроме тела самого объекта.
func _visible(space: PhysicsDirectSpaceState3D, eye: Vector3, item: Interactable, exclude: Array[RID]) -> bool:
	_skip.assign(exclude)
	var own := item.owner_rid()
	if own.is_valid():
		_skip.append(own)
	_ray.from = eye
	_ray.to = item.focus_point()
	_ray.collision_mask = PhysicsLayers.WORLD
	_ray.collide_with_areas = false
	_ray.collide_with_bodies = true
	_ray.exclude = _skip
	return space.intersect_ray(_ray).is_empty()
