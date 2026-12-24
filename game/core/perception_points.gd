class_name PerceptionPoints
extends Node3D
## Точки цели восприятия (пакет поз): дочерние `Node3D` (`Head`, `Chest`, `Torso`, …).
## Их веса задаёт профиль `perception.toml [targets.<profile>]`; точки с именами вне профиля ядро не
## учитывает. Узел ничего не решает: отдаёт ядру имена и мировые позиции точек.

## Профиль цели из `perception.toml` → `[targets.*]`.
@export var profile: StringName

var _names := PackedStringArray()
var _points := PackedVector3Array()
var _nodes: Array[Node3D] = []


func _ready() -> void:
	for child in get_children():
		var point := child as Node3D
		if point != null:
			_nodes.append(point)
			_names.append(String(point.name))
	_points.resize(_nodes.size())


## Отдаёт миру точки цели под ключом `key` (`WorldHost.PLAYER_TARGET` или индекс агента — его
## тело) с заметностью `exposure`.
func report(world: WorldHost, key: int, exposure: float) -> void:
	for i in _nodes.size():
		_points[i] = _nodes[i].global_position
	world.report_target(key, profile, global_position, exposure, _names, _points)
