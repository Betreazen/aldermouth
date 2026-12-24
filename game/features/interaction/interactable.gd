@tool
class_name Interactable
extends Area3D
## Объект взаимодействия героя: зона на слое `triggers` с id из данных и видом. По ней
## `InteractionService` выбирает объект в фокусе лучом взгляда или конусом и спрашивает ядро, что
## сделает F. Правила у узла нет: «можно ли» решает ядро (`WorldHost.query_interact`).
##
## Форму зоны задаёт владелец (`set_box`): дверь — по проёму. Узел только выбирается, сам ничего не
## ловит (`monitoring` выключен).

## Id объекта из данных (`test_house.d1`).
@export var content_id: String = ""
## Вид объекта (`WorldHost.INTERACT_*`).
@export var kind: int = 0

var _shape: CollisionShape3D


func _ready() -> void:
	collision_layer = PhysicsLayers.TRIGGERS
	collision_mask = 0
	monitoring = false


## Зона — коробка `size` с серединой в `center` (локальные координаты узла).
func set_box(size: Vector3, center: Vector3) -> void:
	if _shape == null:
		_shape = CollisionShape3D.new()
		add_child(_shape, false, Node.INTERNAL_MODE_FRONT)
	var box := BoxShape3D.new()
	box.size = size
	_shape.shape = box
	_shape.position = center


## Точка, на которую смотрят: середина зоны в мире.
func focus_point() -> Vector3:
	return global_transform * (_shape.position if _shape != null else Vector3.ZERO)


## Физическое тело владельца (створка двери): луч «видно ли» его не считает преградой.
func owner_rid() -> RID:
	var body := get_parent() as CollisionObject3D
	return body.get_rid() if body != null else RID()
