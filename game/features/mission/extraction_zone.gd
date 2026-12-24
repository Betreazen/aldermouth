class_name ExtractionZone
extends Area3D
## Зона эвакуации. Пока задача эвакуации не активна, зона выключена и её маяк скрыт.

signal player_entered

## Видимый маяк зоны: светящийся меш, а не источник света. На освещённость для стелса не влияет — свет,
## который видит ядро, только из `lights.toml`.
@export var beacon: Node3D


func _ready() -> void:
	body_entered.connect(_on_body_entered)
	set_active(false)


## Включает или выключает зону. Какие тела она ловит, задаёт маска коллизий в сцене.
func set_active(active: bool) -> void:
	set_deferred(&"monitoring", active)
	if beacon != null:
		beacon.visible = active


func _on_body_entered(body: Node3D) -> void:
	if body is Player:
		player_entered.emit()
