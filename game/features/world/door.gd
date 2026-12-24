@tool
class_name Door
extends AnimatableBody3D
## Дверь уровня (двери ставит сборщик по `[[doors]]`). Начало узла — на петле у порога,
## ось X — вдоль проёма, ось Z — лицевая сторона (`facing`). Створка — коробка `size` × толщина
## `leaf_thickness` из сцены `door.tscn`; меш и форму дверь строит сама внутренними детьми.
##
## Состояние двери ведёт ядро (`World.doors`): `bind_context` регистрирует дверь в мире,
## охранник на связи навигации просит открыть её командой (`WorldCommands.open_door`), герой — F
## через `InteractionService` (зона `Interactable` в сцене, по проёму), закрывает ядро по
## `world.toml [doors]`. Дверь только исполняет события `door_state_changed` и `interact_refused`.
##
## Створка поворачивается за `world.toml [doors] open_time` в сторону из события (`swing`:
## герой открывает от себя, охрана — как задано сценой, знаком `open_angle_deg`). Повторное событие
## во время хода разворачивает её из текущего угла.
##
## Зону двери для удержания (проём `frame_depth` и ход створки) дверь передаёт ядру при
## регистрации: это данные правила, не геометрия лучей.
##
## Створка лежит на слое `world` (`PhysicsLayers.VISION`, `HEARING`): закрытая перекрывает лучи
## зрения и глушит слух охраны, у открытой коллизия выключена — то же правило, что у уха игрока
## («Дверь — граница звука»). Коллизия следует за углом створки: она включена, пока створка
## ближе `world.toml [doors] blocking_angle_deg` к закрытой (в проёме) — и в начале открытия, и в
## конце закрытия. Своей геометрии двери у ядра нет.

## Звук ручки запертой двери (отказ «Заперто») — только игроку. Ассета звука пока нет:
## сигнал — место, куда его подключит дальше.
signal handle_rattled
## Створка пошла: открывается (`true`) или закрывается. Звук двери для игрока — тоже дальше;
## для охраны шум двери героя порождает ядро (`noise.toml`), автозакрытие и двери охраны не шумят.
signal swung(open: bool)

const OPEN_TIME_PATH := "world.doors.open_time"
const BLOCKING_ANGLE_PATH := "world.doors.blocking_angle_deg"

## Id двери из данных (`test_house.d1`).
@export var content_id: String = ""
## Ключ из `placement.toml [[keys]]`; пусто — не заперта.
@export var key: String = ""
## Ширина × высота проёма, м (из данных).
@export var size: Vector2 = Vector2.ZERO:
	set(value):
		size = value
		_rebuild()
## Толщина створки, м (свойство сцены двери).
@export var leaf_thickness: float = 0.0:
	set(value):
		leaf_thickness = value
		_rebuild()
## Угол открытой створки, градусы (свойство сцены двери). Знак задаёт сторону, в которую дверь
## открывает охрана; герой открывает от себя на тот же угол.
@export var open_angle_deg: float = 0.0
## Глубина проёма — толщина стены, в середине которой стоит дверь, м (ставит сборщик). Вместе с
## ходом створки задаёт зону двери: тело в ней держит дверь открытой.
@export var frame_depth: float = 0.0

var _mesh: MeshInstance3D
var _shape: CollisionShape3D
var _open: bool = false
## Замок закрыт (из события ядра; до связи с миром — есть ли ключ).
var _locked: bool = false
## Время полного хода створки, с; 0 — до связи с миром (показ в редакторе — сразу). Ставит
## `bind_context` из `world.toml [doors] open_time`.
var open_time: float = 0.0
## Створка ближе этого угла к закрытой (радианы) — в проёме, её коллизия включена. Ставит
## `bind_context` из `world.toml [doors] blocking_angle_deg`.
var blocking_angle: float = 0.0
var _tween: Tween
var _blocks: bool = true


func _ready() -> void:
	_locked = not key.is_empty()
	_rebuild()


## Регистрирует дверь в мире ядра (закрытой; с ключом — запертой) и исполняет её события. Зовёт
## `Main` один раз на миссию. `false` — мир отказал (пустой или повторный id): ошибка уже в журнале.
func bind_context(ctx: GameContext) -> bool:
	var depth := swing_depths()
	if not ctx.world.add_door(content_id, key, global_transform, size.x, depth.x, depth.y):
		push_error("Дверь %s: мир не принял «%s», проверьте id" % [get_path(), content_id])
		return false
	open_time = float(ctx.config.value(OPEN_TIME_PATH))
	blocking_angle = deg_to_rad(float(ctx.config.value(BLOCKING_ANGLE_PATH)))
	if not ctx.events.door_state_changed.is_connected(_on_door_state_changed):
		ctx.events.door_state_changed.connect(_on_door_state_changed)
	if not ctx.events.interact_refused.is_connected(_on_interact_refused):
		ctx.events.interact_refused.connect(_on_interact_refused)
	var item := interactable()
	if item != null and ctx.interaction != null:
		item.content_id = content_id
		item.kind = WorldHost.INTERACT_DOOR
		ctx.interaction.add(item)
	return true


## Зона взаимодействия героя (узел `Interactable` сцены двери); null — в сцене её нет.
func interactable() -> Interactable:
	return get_node_or_null(^"Interactable") as Interactable


## Середина проёма на уровне порога, в мировых координатах: от неё ядро меряет, есть ли кто рядом.
func opening_center() -> Vector3:
	return global_transform * Vector3(size.x * 0.5, 0.0, 0.0)


## Глубина зоны двери вперёд (x, к лицевой стороне) и назад (y) от плоскости двери, м: половина
## проёма с каждой стороны, а со стороны, куда ходит створка, — ещё и ширина створки.
func swing_depths() -> Vector2:
	var frame := frame_depth * 0.5
	var swing := maxf(size.x, frame)
	return Vector2(swing, frame) if _authored_front() else Vector2(frame, swing)


func is_open() -> bool:
	return _open


func is_locked() -> bool:
	return _locked


## Угол створки открытой двери в сторону `swing` (`WorldHost.SWING_*`), радианы. Конец створки
## уходит туда, куда указывает −sin(угла) по Z: вперёд — отрицательный угол.
func open_angle_for(swing: int) -> float:
	var magnitude := deg_to_rad(absf(open_angle_deg))
	return -magnitude if swing == WorldHost.SWING_FRONT else magnitude


func _authored_front() -> bool:
	return -sin(deg_to_rad(open_angle_deg)) >= 0.0


func _on_door_state_changed(door: String, open: bool, locked: bool, swing: int) -> void:
	if door != content_id:
		return
	_locked = locked
	swing_to(open, swing)


func _on_interact_refused(kind: int, target: String, refusal: int) -> void:
	if kind == WorldHost.INTERACT_DOOR and target == content_id and refusal == WorldHost.REFUSAL_LOCKED:
		handle_rattled.emit()


## Ведёт створку: открыть в сторону `swing` (`WorldHost.SWING_*`) или закрыть, из текущего угла с
## постоянной скоростью (полный ход — `open_time`, разворот на полпути — половина). Коллизия — по
## углу (`leaf_blocks`). Это исполнение события ядра; без связи с миром (`open_time` = 0) — сразу.
func swing_to(open: bool, swing: int) -> void:
	_open = open
	swung.emit(open)
	if _tween != null and _tween.is_valid():
		_tween.kill()
	var leaf := get_node_or_null(^"Leaf") as Node3D
	var target := open_angle_for(swing) if open else 0.0
	if leaf == null or open_time <= 0.0 or not is_inside_tree():
		_set_leaf_angle(target)
		return
	var full := deg_to_rad(absf(open_angle_deg))
	var left := absf(target - leaf.rotation.y)
	if full <= 0.0 or left <= 0.0:
		_set_leaf_angle(target)
		return
	_tween = create_tween()
	_tween.set_process_mode(Tween.TWEEN_PROCESS_PHYSICS)
	_tween.tween_method(_set_leaf_angle, leaf.rotation.y, target, open_time * minf(left / full, 1.0))


## Створка в проёме — её коллизия перекрывает проход, зрение и слух охраны.
func leaf_blocks() -> bool:
	return _blocks


## Угол створки сейчас, радианы (0 — закрыта).
func leaf_angle() -> float:
	var leaf := get_node_or_null(^"Leaf") as Node3D
	return leaf.rotation.y if leaf != null else 0.0


## Поворот створки и коллизия по углу: ближе `blocking_angle` к закрытой — в проёме. Без связи с
## миром (`blocking_angle` = 0) в проёме только закрытая.
func _set_leaf_angle(angle: float) -> void:
	var leaf := get_node_or_null(^"Leaf") as Node3D
	if leaf != null:
		leaf.rotation.y = angle
	var blocks := absf(angle) <= blocking_angle if blocking_angle > 0.0 else is_zero_approx(angle)
	if blocks != _blocks and _shape != null:
		_shape.set_deferred(&"disabled", not blocks)
	_blocks = blocks


## Открывает или закрывает дверь сразу, в сторону сцены. Это только показ (редактор, тесты
## анимации): в игре дверь ведут события ядра, мир о прямом вызове не знает.
func set_open(open: bool) -> void:
	_open = open
	if _tween != null and _tween.is_valid():
		_tween.kill()
	var swing := WorldHost.SWING_FRONT if _authored_front() else WorldHost.SWING_BACK
	_set_leaf_angle(open_angle_for(swing) if open else 0.0)


func _rebuild() -> void:
	if not is_inside_tree():
		return
	var leaf := get_node_or_null(^"Leaf") as Node3D
	if leaf == null:
		return
	if _mesh == null:
		_mesh = MeshInstance3D.new()
		leaf.add_child(_mesh, false, Node.INTERNAL_MODE_FRONT)
		_shape = CollisionShape3D.new()
		add_child(_shape, false, Node.INTERNAL_MODE_FRONT)
	var box := Vector3(size.x, size.y, leaf_thickness)
	var mesh := BoxMesh.new()
	mesh.size = box
	_mesh.mesh = mesh
	_mesh.position = box * 0.5 - Vector3(0.0, 0.0, leaf_thickness * 0.5)
	var shape := BoxShape3D.new()
	shape.size = box
	_shape.shape = shape
	_shape.position = _mesh.position
	_shape.disabled = not _blocks
	var item := interactable()
	if item != null:
		var depth := maxf(frame_depth, leaf_thickness)
		item.set_box(Vector3(size.x, size.y, depth), Vector3(size.x * 0.5, size.y * 0.5, 0.0))
