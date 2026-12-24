class_name Level
extends Node3D
## Уровень во время игры: собранный мир, точка появления игрока, зона эвакуации,
## население. Навмеш готов из сборки — при старте он не запекается.
##
## Уровень ничего не знает о сервисах игры: их раздаёт персонажам композиционный корень (Main).

const LEVELS_DIR := "res://data/levels/"

## Id уровня: папка данных `data/levels/<id>/` и сцен `levels/<id>/`.
@export var level_id: String = ""
@export var player_spawn: Marker3D
@export var extraction_zone: ExtractionZone
## Расстановка охраны и предметов по данным уровня; нет — население уже в сцене.
@export var population: PopulationSpawner

@onready var _actors: Node3D = %Actors

## Свет и графика уровня (`apply_graphics`); узлы, появившиеся позже, настраиваются тем же путём.
var _graphics: LevelGraphics
## Данные уровня после `prepare`.
var _data: LevelData


## Готовит уровень к миссии до того, как Main раздаст контекст: загружает и проверяет данные уровня
## (если у уровня есть `level_id`) и расставляет по ним население. `false` — данные не загрузились
## (ошибки уже в журнале).
func prepare(config: GameConfig) -> bool:
	if level_id.is_empty():
		return true
	var loaded := LevelData.load(LEVELS_DIR + level_id, config)
	if not loaded.ok():
		push_error("Данные уровня %s не загрузились: %s" % [level_id, loaded.errors()])
		return false
	_data = loaded
	if population != null:
		population.spawn(_data, _actors)
	return true


## Проверенные данные уровня (`data/levels/<level_id>/`); `null` — у уровня нет данных (стенд, сцена,
## собранная руками) или они не загрузились.
func data() -> LevelData:
	return _data


## Раздаёт светильникам числа ламп и затухание, луне и окружению — пресет графики. Узлы,
## добавленные в уровень позже (вариант оформления), получают то же.
func apply_graphics(graphics: LevelGraphics) -> void:
	_graphics = graphics
	graphics.apply(self)
	if not get_tree().node_added.is_connected(_on_node_added):
		get_tree().node_added.connect(_on_node_added)


func _on_node_added(node: Node) -> void:
	if is_ancestor_of(node):
		_graphics.apply_node(node)


## Двери уровня (их ставит сборщик по `[[doors]]`) в порядке дерева.
func doors() -> Array[Door]:
	var result: Array[Door] = []
	for node in find_children("*", "AnimatableBody3D", true, false):
		if node is Door:
			result.append(node as Door)
	return result


func guards() -> Array[Guard]:
	var result: Array[Guard] = []
	for node in _actors.find_children("*", "", true, false):
		if node is Guard:
			result.append(node as Guard)
	return result
