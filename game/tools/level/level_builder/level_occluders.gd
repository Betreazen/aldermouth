class_name LevelOccluders
extends RefCounted
## Окклюдеры зданий (слой 1): `BoxOccluder3D` по сплошной геометрии, за которой ничего не
## видно. Окклюдеры не двигаются; отсечение по ним включено в настройках проекта.
##
## - Стены, крыша, крышки частичных этажей и объём невходимого здания — по коробкам оболочки: оболочка
##   уже собрана без проёмов, ниш окон, пустот и вырезов кровли (`LevelShells`), окклюдер — та же коробка.
## - Перекрытия — по плитам пола интерьера на отметках этажей: ширины лестничных проёмов и люков в
##   данных нет, а окклюдер над проёмом прятал бы то, что сквозь него видно. Плита — коробка `Block`
##   без поворота, верх на отметке этажа (допуск `abilities.ledge.surface_skin`), толщина не больше
##   толщины стены здания. Наклонные лестницы, стены и галереи сюда не попадают.

## Имя узла-окклюдера у коробки оболочки и группы окклюдеров перекрытий.
const OCCLUDER_NAME := "Occluder"
const FLOORS_GROUP := "FloorOccluders"


## Окклюдер во всю коробку `block` (начало `Block` — середина нижней грани) дочерним узлом.
static func cover(block: StaticBody3D, owner: Node) -> void:
	var size: Vector3 = block.get(&"size")
	var occluder := OccluderInstance3D.new()
	occluder.name = OCCLUDER_NAME
	var box := BoxOccluder3D.new()
	box.size = size
	occluder.occluder = box
	occluder.position = Vector3(0.0, size.y * 0.5, 0.0)
	block.add_child(occluder)
	occluder.owner = owner


## Окклюдеры перекрытий здания `b` по плитам пола интерьера `interior` (уже под `root`).
static func floors(b: Dictionary, interior: Node3D, root: Node3D, skin: float, owner: Node) -> void:
	var thickness := float((b["shell"] as Dictionary)["wall_thickness"])
	var elevations: Array[float] = []
	for storey: Dictionary in b["levels"]:
		elevations.append(float(storey["elevation"]))
	var group := Node3D.new()
	group.name = FLOORS_GROUP
	root.add_child(group)
	group.owner = owner
	var i := 0
	for node in interior.find_children("*", "StaticBody3D", true, false):
		var block := node as StaticBody3D
		if block.get_script() != LevelGeometry.BLOCK_SCRIPT:
			continue
		var placed := _relative(block, root)
		var size: Vector3 = block.get(&"size")
		if not placed.basis.is_equal_approx(Basis.IDENTITY) or size.y > thickness:
			continue
		var top := placed.origin.y + size.y
		if not elevations.any(func(e: float) -> bool: return absf(top - e) <= skin):
			continue
		var occluder := OccluderInstance3D.new()
		occluder.name = "%s%d" % [OCCLUDER_NAME, i]
		var box := BoxOccluder3D.new()
		box.size = size
		occluder.occluder = box
		occluder.position = placed.origin + Vector3(0.0, size.y * 0.5, 0.0)
		group.add_child(occluder)
		occluder.owner = owner
		i += 1


## Положение `node` в осях предка `ancestor` (мир ещё не в дереве: глобальных координат нет).
static func _relative(node: Node3D, ancestor: Node3D) -> Transform3D:
	var out := node.transform
	var parent := node.get_parent() as Node3D
	while parent != null and parent != ancestor:
		out = parent.transform * out
		parent = parent.get_parent() as Node3D
	return out
