@tool
class_name Ladder
extends Area3D
## Лестница, по которой лезут руками: стремянка, лестница к люку, пожарная. Ставит сборщик
## по `[[ladders]]`; охрана по ней не ходит (связей навигации нет). Объём — коробка от `bottom` до
## `top` шириной `width` (свойство сцены `ladder.tscn`) на слое `triggers`: по нему состояние
## лазания игрока найдёт лестницу. Данные — в мировых осях.

## Id лестницы из данных.
@export var content_id: String = ""
## Вид из данных: `step`, `hatch`, `fire_escape`.
@export var kind: StringName = &""
## Низ и верх лестницы (мировые).
@export var bottom: Vector3 = Vector3.ZERO
@export var top: Vector3 = Vector3.ZERO
## Сторона, с которой на лестницу встают.
@export var facing: Vector3 = Vector3.ZERO
## Поверхность ступеней.
@export var surface: StringName = &""
## Ширина и глубина объёма лестницы, м (свойства сцены).
@export var width: float = 0.0
@export var depth: float = 0.0

var _shape: CollisionShape3D


func _ready() -> void:
	if _shape == null:
		_shape = CollisionShape3D.new()
		add_child(_shape, false, Node.INTERNAL_MODE_FRONT)
	var box := BoxShape3D.new()
	# Ширина — вдоль стены, глубина — от стены (по facing): у лестницы на восточной или западной
	# стене оси x и z меняются местами.
	var along_x := absf(facing.x) < absf(facing.z)
	var height := maxf(top.y - bottom.y, 0.0)
	box.size = Vector3(width, height, depth) if along_x else Vector3(depth, height, width)
	_shape.shape = box
	# Узел стоит в начале координат мира: объём — между низом и верхом.
	_shape.global_position = Vector3(bottom.x, (bottom.y + top.y) * 0.5, bottom.z)


## Ступни у низа и у верха лестницы: начало и конец подъёма.
func ends() -> PackedVector3Array:
	return PackedVector3Array([bottom, top])
