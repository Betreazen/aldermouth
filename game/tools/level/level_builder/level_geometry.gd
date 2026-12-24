class_name LevelGeometry
extends RefCounted
## Общие кирпичики сборки уровня: вычитание прямоугольников и коробки `Block` по углам.
##
## Сборщик (`build_level.gd`) и сцены интерьеров собирают геометрию только из `Block` (коллизия на
## слое `world` и серый меш): по ней запекается навмеш и работают лучи перемещения. Чисел геометрии
## здесь нет — размеры приходят из данных уровня.

const BLOCK_SCRIPT := preload("res://features/level_kit/block.gd")
## Материал по имени поверхности или материала оболочки из данных: `<имя>.tres` здесь.
const MATERIALS_DIR := "res://materials/"
## Материалы-заготовки (сетка в метрах, `materials/shaders/blockout_grid.gdshader`): имя в таблице
## уровня `level.toml [block_materials]` — файл `<имя>.tres` здесь.
const BLOCKOUT_DIR := "res://materials/blockout/"
## Шейдер заготовок — вход сборки вместе с ними.
const BLOCKOUT_SHADER := "res://materials/shaders/blockout_grid.gdshader"
## Типы блоков сборщика — ключи `level.toml [block_materials]` (как `BlockKind` ядра).
const KIND_WALL := "wall"
const KIND_FLOOR := "floor"
const KIND_ROOF := "roof"
const KIND_STAIRS := "stairs"
const KIND_RAMP := "ramp"
const KIND_BALCONY := "balcony"
const KIND_LANDING := "landing"
const KIND_CURB := "curb"
const KIND_WATER_BED := "water_bed"
const KIND_BLOCK := "block"
const KINDS: Array[String] = [
	KIND_WALL, KIND_FLOOR, KIND_ROOF, KIND_STAIRS, KIND_RAMP, KIND_BALCONY, KIND_LANDING, KIND_CURB,
	KIND_WATER_BED, KIND_BLOCK,
]

## Таблица уровня на время сборки (`use_block_materials`).
static var _block_materials: Dictionary = {}


## Прямоугольник `rect` без дыр `holes`: непересекающиеся куски по порядку дыр (повторяемо).
## Дыры, не задевающие прямоугольник, пропускаются; куски нулевой площади отбрасываются.
static func rect_minus(rect: Rect2, holes: Array[Rect2]) -> Array[Rect2]:
	var pieces: Array[Rect2] = [rect]
	for hole in holes:
		var next: Array[Rect2] = []
		for piece in pieces:
			next.append_array(_cut(piece, hole))
		pieces = next
	return pieces


## Коробка `Block` с углами `min`/`max` (мировые или локальные оси `parent`), владелец — `owner`.
static func add_box(parent: Node3D, node_name: String, min: Vector3, max: Vector3, owner: Node) -> StaticBody3D:
	var size := max - min
	var block := StaticBody3D.new()
	block.set_script(BLOCK_SCRIPT)
	block.name = node_name
	block.set(&"size", size)
	block.position = Vector3((min.x + max.x) * 0.5, min.y, (min.z + max.z) * 0.5)
	parent.add_child(block)
	block.owner = owner
	return block


## Наклонная плита: верх проходит через `bottom` и `top` (середины нижнего и верхнего края),
## ширина `width`, толщина `thickness` вниз от верха. Так строятся пандусы и скаты.
static func add_slope(
	parent: Node3D, node_name: String, bottom: Vector3, top: Vector3, width: float, thickness: float, owner: Node
) -> StaticBody3D:
	var run := top - bottom
	var length := run.length()
	var forward := run / length
	var side := Vector3.UP.cross(forward).normalized()
	if side.is_zero_approx():
		side = Vector3.RIGHT
	var up := forward.cross(side).normalized()
	if up.y < 0.0:
		up = -up
		side = -side
	var block := StaticBody3D.new()
	block.set_script(BLOCK_SCRIPT)
	block.name = node_name
	block.set(&"size", Vector3(width, thickness, length))
	# Начало Block — середина нижней грани; ось Z блока — вдоль подъёма.
	var basis := Basis(side, up, forward)
	var center_top := (bottom + top) * 0.5
	block.transform = Transform3D(basis, center_top - up * thickness)
	parent.add_child(block)
	block.owner = owner
	return block


## Красит блок типа `kind` (ключ `[block_materials]`): есть заготовка для типа в таблице уровня —
## ею, иначе материалом поверхности `MATERIALS_DIR/<material_name>.tres`, если такой есть (иначе
## блок серый). Пустое `material_name` — у блока нет поверхности в данных.
static func paint(block: Node, kind: String, material_name: String = "") -> void:
	var material := blockout_material(kind)
	if material == null and not material_name.is_empty():
		var path := MATERIALS_DIR + material_name + ".tres"
		if ResourceLoader.exists(path):
			material = load(path)
	if material != null:
		block.set(&"material", material)


## Таблица уровня `level.toml [block_materials]` на время сборки: `build_world` задаёт её в начале
## каждой сборки (пустой словарь — таблицы нет).
static func use_block_materials(table: Dictionary) -> void:
	_block_materials = table


## Путь заготовки по имени из таблицы уровня.
static func blockout_path(material_name: String) -> String:
	return BLOCKOUT_DIR + material_name + ".tres"


## Заготовка для типа `kind` из таблицы уровня; нет записи — `null`. Нет файла — `null` и ошибка
## (проверка уровня `LevelChecks.data_loads` ловит это до сборки).
static func blockout_material(kind: String) -> Material:
	if not _block_materials.has(kind):
		return null
	var path := blockout_path(String(_block_materials[kind]))
	if not ResourceLoader.exists(path):
		push_error("Нет материала-заготовки %s для блоков «%s»" % [path, kind])
		return null
	return load(path) as Material


## Коробка `Block` размера `size` с базисом `basis`: начало — середина нижней грани `bottom_center`.
static func add_oriented_box(
	parent: Node3D, node_name: String, bottom_center: Vector3, size: Vector3, basis: Basis, owner: Node
) -> StaticBody3D:
	var block := StaticBody3D.new()
	block.set_script(BLOCK_SCRIPT)
	block.name = node_name
	block.set(&"size", size)
	block.transform = Transform3D(basis, bottom_center)
	parent.add_child(block)
	block.owner = owner
	return block


## Пустой узел-группа `node_name` под `parent`.
static func group(parent: Node, node_name: String, owner: Node) -> Node3D:
	var node := Node3D.new()
	node.name = node_name
	parent.add_child(node)
	node.owner = owner
	return node


static func _cut(piece: Rect2, hole: Rect2) -> Array[Rect2]:
	var overlap := piece.intersection(hole)
	if overlap.get_area() <= 0.0:
		return [piece]
	var out: Array[Rect2] = []
	var p_end := piece.end
	var o_end := overlap.end
	# Полосы слева и справа от дыры — на всю высоту куска; сверху и снизу — над и под дырой.
	_keep(out, Rect2(piece.position.x, piece.position.y, overlap.position.x - piece.position.x, piece.size.y))
	_keep(out, Rect2(o_end.x, piece.position.y, p_end.x - o_end.x, piece.size.y))
	_keep(out, Rect2(overlap.position.x, piece.position.y, overlap.size.x, overlap.position.y - piece.position.y))
	_keep(out, Rect2(overlap.position.x, o_end.y, overlap.size.x, p_end.y - o_end.y))
	return out


static func _keep(out: Array[Rect2], rect: Rect2) -> void:
	if rect.size.x > 1e-4 and rect.size.y > 1e-4:
		out.append(rect)
