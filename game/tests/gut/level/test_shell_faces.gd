extends GutTest
## Оболочки зданий без совпадающих граней (мерцание, z-fighting): у двух коробок оболочки одного здания
## нет граней в одной плоскости с одной наружной нормалью и перекрытием по площади. Такая пара —
## признак, что коробки входят друг в друга (стена под плитой крыши, крышка над стенами этажа, скат в
## фронтоне, части люкарны), и на экране грань рвётся полосами. Часть пары, прижатая встречной гранью
## третьей коробки (торцы двух скатов у конька за фронтоном), не видна ни с одной стороны и не
## считается. Обратная ошибка — дыра в фасаде (стену срезали, а плиты над ней нет) — тоже ловится.
##
## Проверка — на фикстуре `minimal` (склад как есть, с частичным этажом над крышей и со скатной
## крышей с люкарной; данные правит тест в памяти) и на собранном полигоне
## `levels/test_polygon/generated/`. Здесь же — стекло фонаря кровли: двустороннее.

const FIXTURE := "res://tests/fixtures/levels/minimal"
const POLYGON_ID := "test_polygon"
const POLYGON_DIR := "res://data/levels/test_polygon"
const TUNING_DIR := "res://data/tuning"
const SKIN_PATH := "abilities.ledge.surface_skin"
## Допуски: расстояние между плоскостями граней, м; совпадение нормалей (1 − косинус); площадь
## перекрытия, м² (касание по ребру — ноль).
const PLANE_EPS := 0.001
const NORMAL_EPS := 0.000001
const AREA_EPS := 0.0001
## Шаг округления нормали в ключе корзины граней.
const KEY_STEP := 0.01
## Точек сетки по длине и высоте стены этажа при поиске дыр в фасаде.
const FACADE_SAMPLES := 12
## Ось плоскости из `normal × UP` берётся, если грань не почти горизонтальна (квадрат длины).
const AXIS_MIN := 0.01

var _config: GameConfig


func before_all() -> void:
	_config = GameConfig.load_from(TUNING_DIR)


func test_fixture_flat_roof_lies_on_walls_without_shared_faces() -> void:
	_assert_fixture_sound(func(_b: Dictionary) -> void: pass, "склад", ["Roof0", "L2_north0"])


func test_fixture_partial_storey_cap_without_shared_faces() -> void:
	var partial := func(b: Dictionary) -> void:
		# Будка над крышей в углу пятна: стены у севера и запада — продолжение стен склада.
		(b["levels"] as Array).append({
			"index": 3, "elevation": 7.5, "height": 3.0,
			"footprint": {"min": [0.0, 0.0], "max": [4.0, 4.0]},
		})
	_assert_fixture_sound(partial, "склад с будкой", ["Cap_L3", "L3_north0", "L3_west0"])


func test_fixture_pitched_roof_without_shared_faces() -> void:
	var pitched := func(b: Dictionary) -> void:
		(b["roof"] as Dictionary)["kind"] = "pitched"
		(b["roof"] as Dictionary)["height"] = 7.0
		# Окно чердака на северном скате — в люкарне.
		b["dormers"] = [{"id": "warehouse.dormer", "entrance": "warehouse.v2", "width": 2.0, "height": 3.0, "depth": 1.0}]
	_assert_fixture_sound(pitched, "склад со скатной крышей и люкарной", ["Slope_north0", "Slope_south0", "Dormer_warehouse_dormer_top", "Dormer_warehouse_dormer_cheek_a", "Dormer_warehouse_dormer_back"])


func test_solid_pitched_roof_without_shared_faces() -> void:
	pending("невходимое здание со скатной крышей: скат совпадает с объёмом под карнизом и два ската — у конька в торце; данных с таким зданием нет, фронтонов у невходимого здания нет (упрощение сборщика)")


func test_wall_is_cut_only_under_slab_over_its_whole_thickness() -> void:
	var plan := Rect2(0.0, 0.0, 10.0, 8.0)
	var full: Array[Dictionary] = [{"rect": Rect2(0.0, 0.0, 10.0, 8.0), "y0": 7.0, "y1": 7.5}]
	assert_eq(LevelShells.under_slabs("north", plan, 0.5, full), [Rect2(0.0, 7.0, 10.0, 0.5)] as Array[Rect2], "плита на всё пятно — стена до низа плиты")
	var thin: Array[Dictionary] = [{"rect": Rect2(0.0, 0.3, 10.0, 7.7), "y0": 7.0, "y1": 7.5}]
	assert_eq(LevelShells.under_slabs("north", plan, 0.5, thin), [] as Array[Rect2], "плита не на всю толщину стену не режет")
	assert_eq(LevelShells.under_slabs("west", plan, 0.5, full), [Rect2(0.5, 7.0, 7.0, 0.5)] as Array[Rect2], "запад — между севером и югом")


func test_skylight_glass_is_two_sided_and_open_cap_has_none() -> void:
	for kind: String in ["skylight", "open"]:
		var atrium := func(b: Dictionary) -> void:
			# Проём тали — до крыши, с вырезом кровли.
			var hoist: Dictionary = (b["voids"] as Array)[0]
			hoist["to_level"] = LevelShells.top_index(b) + 1
			hoist["roof_cap"] = {"kind": kind, "curb_height": 0.3}
		var glass := _shell_of(_fixture(atrium)).get_node_or_null(^"Skylight_warehouse_hoist") as MeshInstance3D
		if kind == "open":
			assert_null(glass, "открытый вырез — без стекла")
			continue
		assert_not_null(glass, "фонарь построен")
		if glass == null:
			continue
		var material := glass.material_override as BaseMaterial3D
		assert_not_null(material, "у стекла фонаря есть материал")
		if material != null:
			assert_eq(material.cull_mode, BaseMaterial3D.CULL_DISABLED, "стекло фонаря видно с обеих сторон")


func test_built_polygon_shells_have_no_shared_faces() -> void:
	var world := LevelCheckWorld.built_world(POLYGON_ID)
	assert_not_null(world, "полигон собран")
	if world == null:
		return
	autofree(world)
	var checked := 0
	for b: Dictionary in LevelData.load(POLYGON_DIR, _config).to_dictionary()["buildings"]:
		var shell := world.get_node_or_null(NodePath("Buildings/%s/%s" % [String(b["id"]).replace(".", "_"), LevelShells.SHELL_GROUP]))
		assert_not_null(shell, "оболочка %s собрана" % b["id"])
		if shell != null:
			_assert_shell_sound(shell, b, String(b["id"]))
			checked += 1
	assert_gt(checked, 5, "здания полигона проверены")


## Склад фикстуры после правки данных `edit`.
func _fixture(edit: Callable) -> Dictionary:
	var loaded := LevelData.load(FIXTURE, _config)
	assert_true(loaded.ok(), "фикстура читается: %s" % [loaded.errors()])
	var b: Dictionary = (loaded.to_dictionary()["buildings"] as Array)[0]
	edit.call(b)
	return b


## Оболочка здания `b` (стены и крыша, без интерьера).
func _shell_of(b: Dictionary) -> Node3D:
	var shell := Node3D.new()
	autofree(shell)
	LevelShells.build_shell(b, FacadeLayout.openings(b, {}), float(_config.value(SKIN_PATH)), shell, shell)
	return shell


## Оболочка склада после правки `edit` цела, и в ней есть коробки `expected` (правка данных сработала).
func _assert_fixture_sound(edit: Callable, what: String, expected: Array[String]) -> void:
	var b := _fixture(edit)
	var shell := _shell_of(b)
	for name in expected:
		assert_not_null(shell.get_node_or_null(NodePath(name)), "%s: коробка %s построена" % [what, name])
	_assert_shell_sound(shell, b, what)


## Оболочка без совпадающих граней и без дыр в фасаде.
func _assert_shell_sound(shell: Node, b: Dictionary, what: String) -> void:
	var blocks: Array[Node3D] = []
	for node in shell.find_children("*", "StaticBody3D", true, false):
		if node.get_script() == LevelGeometry.BLOCK_SCRIPT:
			blocks.append(node as Node3D)
	assert_gt(blocks.size(), 0, "%s: коробки оболочки есть" % what)
	var shared := _shared_faces(blocks, shell)
	assert_eq(shared.size(), 0, "%s: совпадающие грани коробок оболочки:\n%s" % [what, "\n".join(shared)])
	var gaps := _facade_gaps(blocks, shell, b)
	assert_eq(gaps.size(), 0, "%s: дыры в фасаде:\n%s" % [what, "\n".join(gaps)])


## Обратная ошибка — дыра: точки сетки `FACADE_SAMPLES` в середине толщины каждой стены этажа, от
## отметки до верха этажа (у фронтона — до конька), вне проёмов лежат внутри какой-нибудь коробки
## оболочки. Карнизные стороны верхнего этажа под скатом пропускаются: там скат.
static func _facade_gaps(blocks: Array[Node3D], root: Node, b: Dictionary) -> Array[String]:
	var boxes: Array[Array] = []
	for block in blocks:
		boxes.append([_to_root(block, root).affine_inverse(), block.get(&"size")])
	var openings := FacadeLayout.openings(b, {})
	var t := float((b["shell"] as Dictionary)["wall_thickness"])
	var pitched: bool = (b["roof"] as Dictionary)["kind"] == "pitched"
	var top := LevelShells.top_index(b)
	var out: Array[String] = []
	for storey: Dictionary in b["levels"]:
		var index := int(storey["index"])
		var y0 := float(storey["elevation"])
		for side: String in FacadeLayout.WALL_SIDES:
			var y1 := y0 + float(storey["height"])
			if pitched and index == top:
				if LevelPitchedRoof.is_eave_side(b, side):
					continue
				y1 = LevelPitchedRoof.ridge(b)
			var strip := LevelShells.wall_strip(side, LevelShells.storey_plan(b, storey), t)
			var holes := LevelShells.wall_holes(openings, side, index)
			for i in FACADE_SAMPLES:
				for j in FACADE_SAMPLES:
					var f := (i + 0.5) / FACADE_SAMPLES
					var p := strip.position + strip.size * (Vector2(f, 0.5) if side == "north" or side == "south" else Vector2(0.5, f))
					var y := y0 + (y1 - y0) * (j + 0.5) / FACADE_SAMPLES
					var u := p.x if side == "north" or side == "south" else p.y
					if holes.any(func(h: Rect2) -> bool: return h.has_point(Vector2(u, y))):
						continue
					var q := Vector3(p.x, y, p.y)
					if not boxes.any(func(box: Array) -> bool: return _inside(box, q)):
						out.append("L%d %s: %s" % [index, side, q])
	return out


## Точка `p` внутри коробки `Block` [обратное преобразование, размер].
static func _inside(box: Array, p: Vector3) -> bool:
	var local: Vector3 = (box[0] as Transform3D) * p
	var size: Vector3 = box[1]
	return absf(local.x) <= size.x * 0.5 + PLANE_EPS and local.y >= -PLANE_EPS and local.y <= size.y + PLANE_EPS and absf(local.z) <= size.z * 0.5 + PLANE_EPS


## Пары коробок с гранями в одной плоскости, одной нормалью и перекрытием по площади. Грани
## собираются по нормали и сортируются по смещению плоскости: одну плоскость сравнивают соседи в
## окне `PLANE_EPS` (округление смещения в ключ могло бы развести одну плоскость в две корзины).
static func _shared_faces(blocks: Array[Node3D], root: Node) -> Array[String]:
	var by_normal := {}
	for block in blocks:
		for face in _faces(block, _to_root(block, root)):
			var key := _normal_key(face["normal"])
			if not by_normal.has(key):
				by_normal[key] = []
			(by_normal[key] as Array).append(face)
	for faces: Array in by_normal.values():
		faces.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return float(a["offset"]) < float(b["offset"]))
	var out: Array[String] = []
	for key: String in by_normal:
		var faces: Array = by_normal[key]
		for i in faces.size():
			var a: Dictionary = faces[i]
			for j in range(i + 1, faces.size()):
				var b: Dictionary = faces[j]
				if float(b["offset"]) - float(a["offset"]) >= PLANE_EPS:
					break
				if a["block"] == b["block"] or not _same_plane(a, b):
					continue
				var area := _overlap_area(a, b, _pressed(a, by_normal))
				if area > AREA_EPS:
					out.append("%s ~ %s: %.3f м²" % [a["block"].name, b["block"].name, area])
	out.sort()
	return out


## Встречные грани в плоскости грани `a` (нормаль обратная).
static func _pressed(a: Dictionary, by_normal: Dictionary) -> Array:
	var flipped := {"normal": -(a["normal"] as Vector3), "offset": -float(a["offset"])}
	var faces: Array = by_normal.get(_normal_key(flipped["normal"]), [])
	return faces.filter(func(c: Dictionary) -> bool: return _same_plane(flipped, c))


## Шесть граней коробки `Block` (начало — центр нижней грани, размер `size`) в осях `xf`.
static func _faces(block: Node3D, xf: Transform3D) -> Array[Dictionary]:
	var size: Vector3 = block.get(&"size")
	var half := size * 0.5
	var center := Vector3(0.0, half.y, 0.0)
	var out: Array[Dictionary] = []
	for axis in 3:
		for side: float in [-1.0, 1.0]:
			var n_local := Vector3.ZERO
			n_local[axis] = side
			var du := Vector3.ZERO
			du[(axis + 1) % 3] = half[(axis + 1) % 3]
			var dv := Vector3.ZERO
			dv[(axis + 2) % 3] = half[(axis + 2) % 3]
			var c := center + n_local * half[axis]
			var corners: Array[Vector3] = [xf * (c - du - dv), xf * (c + du - dv), xf * (c + du + dv), xf * (c - du + dv)]
			var normal := (xf.basis * n_local).normalized()
			out.append({"block": block, "normal": normal, "offset": normal.dot(xf * c), "corners": corners})
	return out


static func _to_root(node: Node3D, root: Node) -> Transform3D:
	var xf := node.transform
	var parent := node.get_parent()
	while parent != null and parent != root:
		if parent is Node3D:
			xf = (parent as Node3D).transform * xf
		parent = parent.get_parent()
	return xf


## Ключ нормали: компоненты, округлённые до `KEY_STEP` (нормали граней — оси или наклон ската,
## посчитанный одинаково для всех его кусков).
static func _normal_key(n: Vector3) -> String:
	return "%d,%d,%d" % [roundi(n.x / KEY_STEP), roundi(n.y / KEY_STEP), roundi(n.z / KEY_STEP)]


static func _same_plane(a: Dictionary, b: Dictionary) -> bool:
	var na: Vector3 = a["normal"]
	return na.dot(b["normal"]) > 1.0 - NORMAL_EPS and absf(float(a["offset"]) - float(b["offset"])) < PLANE_EPS


## Площадь перекрытия двух граней одной плоскости (проекция на оси плоскости). Часть перекрытия,
## прижатая встречной гранью третьей коробки (`pressed`), не видна ни с одной стороны и вычитается.
## Встречные грани между собой не перекрываются: иначе они сами — пара с одной нормалью и попадут
## в список.
static func _overlap_area(a: Dictionary, b: Dictionary, pressed: Array) -> float:
	var n: Vector3 = a["normal"]
	var u := n.cross(Vector3.UP)
	if u.length_squared() < AXIS_MIN:
		u = n.cross(Vector3.RIGHT)
	u = u.normalized()
	var v := n.cross(u)
	var area := 0.0
	for piece: PackedVector2Array in Geometry2D.intersect_polygons(_project(a["corners"], u, v), _project(b["corners"], u, v)):
		area += absf(_signed_area(piece))
		for c: Dictionary in pressed:
			if c["block"] == a["block"] or c["block"] == b["block"]:
				continue
			for hidden: PackedVector2Array in Geometry2D.intersect_polygons(piece, _project(c["corners"], u, v)):
				area -= absf(_signed_area(hidden))
	return maxf(area, 0.0)


static func _project(corners: Array[Vector3], u: Vector3, v: Vector3) -> PackedVector2Array:
	var out := PackedVector2Array()
	for p in corners:
		out.append(Vector2(p.dot(u), p.dot(v)))
	return out


static func _signed_area(polygon: PackedVector2Array) -> float:
	var s := 0.0
	for i in polygon.size():
		var p := polygon[i]
		var q := polygon[(i + 1) % polygon.size()]
		s += p.x * q.y - q.x * p.y
	return s * 0.5
