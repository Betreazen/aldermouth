class_name LevelShells
extends RefCounted
## Оболочки зданий: наружные стены по пятну каждого этажа с проёмами
## `FacadeLayout.openings`, ниши окон — проём на всю толщину стены, крыша с вырезами под пустоты и
## бортиком `roof_cap`, крышки частичных этажей над крышей, плиты балконов, площадки пожарных
## лестниц, вставка сцены интерьера, окклюдеры (`LevelOccluders`) и объёмы комнат (`LevelRooms`).
## Невходимое здание — сплошная коробка объёма.
##
## Коробки оболочки не входят друг в друга (иначе их грани лежат в одной плоскости и мерцают): плита
## крыши или крышки частичного этажа лежит на всё пятно до наружной грани, стены под ней кончаются у
## низа плиты; торец плиты — продолжение стены ниже (край крыши). У скатной крыши так же
## наружу выходит фронтон, а скат кончается у его внутренней грани (`LevelPitchedRoof`).
##
## Толщина стен, плит крыши, балконов и площадок — `shell.wall_thickness` здания; допуск
## «на отметке» — `abilities.ledge.surface_skin` из настроек. Других чисел нет.

const G := preload("res://tools/level/level_builder/level_geometry.gd")
## Группа коробок оболочки здания: стены, крыша, объём (метрики отличают по ней стену от укрытия).
const SHELL_GROUP := "Shell"
## Стекло фонаря кровли: двустороннее (видно и с крыши, и из атриума), без коллизии.
const SKYLIGHT_GLASS := preload("res://materials/skylight_glass.tres")


## Строит здание `b` под `parent`: оболочку, интерьер, блоки, воду, балконы и площадки.
static func build(b: Dictionary, base_y: float, skin: float, parent: Node3D, owner: Node) -> Node3D:
	var root := G.group(parent, _node_name(b["id"]), owner)
	var openings := FacadeLayout.openings(b, {})
	var shell := G.group(root, SHELL_GROUP, owner)
	build_shell(b, openings, skin, shell, owner)
	if b["enterable"]:
		var interior := _interior(b, root, owner)
		LevelOccluders.floors(b, interior, root, skin, owner)
	_balconies(b, shell, owner)
	_landings(b, shell, owner)
	LevelRooms.build(b, root, owner)
	var extras := G.group(root, "Blocks", owner)
	for block: Dictionary in b["blocks"]:
		LevelOutdoor.add_block(block, extras, owner)
	for pool: Dictionary in b["water"]:
		LevelOutdoor.add_water(pool, base_y, extras, owner)
	return root


## Наружная оболочка здания `b` под `parent`: стены и крыша входимого здания или сплошной объём
## невходимого, скатная крыша с люкарнами.
static func build_shell(b: Dictionary, openings: Array[Dictionary], skin: float, parent: Node3D, owner: Node) -> void:
	var pitched: bool = (b["roof"] as Dictionary)["kind"] == "pitched"
	if b["enterable"]:
		var slabs: Array[Dictionary] = []
		if not pitched:
			slabs = _flat_slabs(b, openings, skin)
		_walls(b, openings, pitched, slabs, parent, owner)
		if not pitched:
			_flat_roof(b, slabs, parent, owner)
	else:
		_solid(b, pitched, parent, owner)
	if pitched:
		LevelPitchedRoof.build(b, openings, parent, owner)


## Пятно этажа: своё у частичного этажа, иначе пятно здания.
static func storey_plan(b: Dictionary, storey: Dictionary) -> Rect2:
	return LevelDataMath.plan_rect(storey["footprint"] if storey.has("footprint") else b["footprint"])


## Наружная нормаль стороны `side`.
static func outward(side: String) -> Vector3:
	match side:
		"north":
			return Vector3.FORWARD
		"south":
			return Vector3.BACK
		"east":
			return Vector3.RIGHT
		"west":
			return Vector3.LEFT
	return Vector3.ZERO


## Номер верхнего этажа здания.
static func top_index(b: Dictionary) -> int:
	var top := -1
	for storey: Dictionary in b["levels"]:
		top = maxi(top, int(storey["index"]))
	return top


## Стена стороны `side` пятна `plan` от `y0` до `y1` толщиной `t` без проёмов `holes` (в плоскости
## стены). Север и юг — на всю длину, восток и запад — между ними.
static func add_wall(side: String, plan: Rect2, y0: float, y1: float, t: float, holes: Array[Rect2], parent: Node3D, node_name: String, owner: Node, material: String) -> void:
	var strip := wall_strip(side, plan, t)
	var u0 := strip.position.x if _along_x(side) else strip.position.y
	var u1 := strip.end.x if _along_x(side) else strip.end.y
	var i := 0
	for piece in G.rect_minus(Rect2(u0, y0, u1 - u0, y1 - y0), holes):
		var lo: Vector3
		var hi: Vector3
		match side:
			"north":
				lo = Vector3(piece.position.x, piece.position.y, plan.position.y)
				hi = Vector3(piece.end.x, piece.end.y, plan.position.y + t)
			"south":
				lo = Vector3(piece.position.x, piece.position.y, plan.end.y - t)
				hi = Vector3(piece.end.x, piece.end.y, plan.end.y)
			"west":
				lo = Vector3(plan.position.x, piece.position.y, piece.position.x)
				hi = Vector3(plan.position.x + t, piece.end.y, piece.end.x)
			_:
				lo = Vector3(plan.end.x - t, piece.position.y, piece.position.x)
				hi = Vector3(plan.end.x, piece.end.y, piece.end.x)
		var wall := G.add_box(parent, "%s%d" % [node_name, i], lo, hi, owner)
		G.paint(wall, G.KIND_WALL, material)
		LevelOccluders.cover(wall, owner)
		i += 1


## Проёмы стены как прямоугольники в её плоскости.
static func wall_holes(openings: Array[Dictionary], side: String, level: int) -> Array[Rect2]:
	var out: Array[Rect2] = []
	for o in FacadeLayout.on_wall(openings, side, level):
		var lo: Vector2 = o["rect_min"]
		var hi: Vector2 = o["rect_max"]
		out.append(Rect2(lo, hi - lo))
	return out


## Полоса стены стороны `side` в плане (x, z): толщина `t` у грани пятна `plan`; север и юг — на всю
## длину, восток и запад — между ними.
static func wall_strip(side: String, plan: Rect2, t: float) -> Rect2:
	match side:
		"north":
			return Rect2(plan.position.x, plan.position.y, plan.size.x, t)
		"south":
			return Rect2(plan.position.x, plan.end.y - t, plan.size.x, t)
		"west":
			return Rect2(plan.position.x, plan.position.y + t, t, plan.size.y - 2.0 * t)
	return Rect2(plan.end.x - t, plan.position.y + t, t, plan.size.y - 2.0 * t)


## Места стены стороны `side` под плитами `slabs` (в плоскости стены): там стена кончается у низа
## плиты. Плита, накрывшая полосу стены не на всю толщину, стену не режет.
static func under_slabs(side: String, plan: Rect2, t: float, slabs: Array[Dictionary]) -> Array[Rect2]:
	var strip := wall_strip(side, plan, t)
	var along_x := _along_x(side)
	var out: Array[Rect2] = []
	for slab in slabs:
		var cover := strip.intersection(slab["rect"])
		if not cover.has_area() or not is_equal_approx(cover.size.y if along_x else cover.size.x, t):
			continue
		var u0 := cover.position.x if along_x else cover.position.y
		var u1 := cover.end.x if along_x else cover.end.y
		out.append(Rect2(u0, float(slab["y0"]), u1 - u0, float(slab["y1"]) - float(slab["y0"])))
	return out


static func _along_x(side: String) -> bool:
	return side == "north" or side == "south"


## Стены этажей; где на стену легла плита крыши или крышки (`slabs`), стена кончается под плитой.
static func _walls(b: Dictionary, openings: Array[Dictionary], pitched: bool, slabs: Array[Dictionary], parent: Node3D, owner: Node) -> void:
	var t := _thickness(b)
	var material := String((b["shell"] as Dictionary)["material"])
	var top := top_index(b)
	for storey: Dictionary in b["levels"]:
		var index := int(storey["index"])
		var plan := storey_plan(b, storey)
		var y0 := float(storey["elevation"])
		var y1 := y0 + float(storey["height"])
		for side: String in FacadeLayout.WALL_SIDES:
			var wall_plan := plan
			var y_top := y1
			if pitched and index == top:
				# Под скатной крышей у верхнего этажа — только фронтоны до конька, на всю ширину пятна:
				# карнизных стен нет, скаты (LevelPitchedRoof) кончаются у внутренней грани фронтона.
				if LevelPitchedRoof.is_eave_side(b, side):
					continue
				y_top = LevelPitchedRoof.ridge(b)
				if not _along_x(side):
					wall_plan = plan.grow_individual(0.0, t, 0.0, t)
			var holes := wall_holes(openings, side, index)
			holes.append_array(under_slabs(side, wall_plan, t, slabs))
			add_wall(side, wall_plan, y0, y_top, t, holes, parent, "L%d_%s" % [index, side], owner, material)


## Плиты плоской крыши толщиной стены: крышки частичных этажей над крышей и куски крыши на
## `roof.height` без пятен этих этажей, пустот до крыши и проёмов сверху. Плита — словарь `name`,
## `rect` (план x, z), `y0`, `y1`.
static func _flat_slabs(b: Dictionary, openings: Array[Dictionary], skin: float) -> Array[Dictionary]:
	var t := _thickness(b)
	var height := float((b["roof"] as Dictionary)["height"])
	var out: Array[Dictionary] = []
	var holes: Array[Rect2] = []
	for storey: Dictionary in b["levels"]:
		if float(storey["elevation"]) >= height - skin:
			var plan := storey_plan(b, storey)
			holes.append(plan)
			var cap_top := float(storey["elevation"]) + float(storey["height"])
			out.append({"name": "Cap_L%d" % int(storey["index"]), "rect": plan, "y0": cap_top - t, "y1": cap_top})
	for void_data in _roof_voids(b):
		holes.append(LevelDataMath.plan_rect(void_data["rect"]))
	for o: Dictionary in openings:
		if o["side"] == "top":
			var lo: Vector2 = o["rect_min"]
			var hi: Vector2 = o["rect_max"]
			holes.append(Rect2(lo, hi - lo))
	var i := 0
	for piece in G.rect_minus(LevelDataMath.plan_rect(b["footprint"]), holes):
		out.append({"name": "Roof%d" % i, "rect": piece, "y0": height - t, "y1": height})
		i += 1
	return out


## Пустоты, открытые до крыши (над верхним этажом).
static func _roof_voids(b: Dictionary) -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	var roof_level := top_index(b) + 1
	for void_data: Dictionary in b["voids"]:
		if int(void_data["to_level"]) == roof_level:
			out.append(void_data)
	return out


## Плоская крыша: плиты `slabs` (`_flat_slabs`), бортики и стёкла вырезов кровли.
static func _flat_roof(b: Dictionary, slabs: Array[Dictionary], parent: Node3D, owner: Node) -> void:
	var roof: Dictionary = b["roof"]
	for slab in slabs:
		var rect: Rect2 = slab["rect"]
		var box := G.add_box(parent, slab["name"], Vector3(rect.position.x, slab["y0"], rect.position.y), Vector3(rect.end.x, slab["y1"], rect.end.y), owner)
		G.paint(box, G.KIND_ROOF, roof["surface"])
		LevelOccluders.cover(box, owner)
	for void_data in _roof_voids(b):
		_roof_cap(void_data, LevelDataMath.plan_rect(void_data["rect"]), float(roof["height"]), _thickness(b), parent, owner)


## Бортик выреза кровли высотой `curb_height` вокруг пустоты; у `skylight` — стекло без коллизии.
static func _roof_cap(void_data: Dictionary, rect: Rect2, height: float, t: float, parent: Node3D, owner: Node) -> void:
	var cap: Dictionary = void_data["roof_cap"]
	var curb_top := height + float(cap["curb_height"])
	var name := "Curb_" + _node_name(void_data["id"])
	var lo := rect.position
	var hi := rect.end
	G.paint(G.add_box(parent, name + "_n", Vector3(lo.x - t, height, lo.y - t), Vector3(hi.x + t, curb_top, lo.y), owner), G.KIND_CURB)
	G.paint(G.add_box(parent, name + "_s", Vector3(lo.x - t, height, hi.y), Vector3(hi.x + t, curb_top, hi.y + t), owner), G.KIND_CURB)
	G.paint(G.add_box(parent, name + "_w", Vector3(lo.x - t, height, lo.y), Vector3(lo.x, curb_top, hi.y), owner), G.KIND_CURB)
	G.paint(G.add_box(parent, name + "_e", Vector3(hi.x, height, lo.y), Vector3(hi.x + t, curb_top, hi.y), owner), G.KIND_CURB)
	if cap["kind"] != "skylight":
		return
	var glass := MeshInstance3D.new()
	glass.name = "Skylight_" + _node_name(void_data["id"])
	var plane := PlaneMesh.new()
	plane.size = rect.size
	glass.mesh = plane
	glass.material_override = SKYLIGHT_GLASS
	glass.position = Vector3(rect.get_center().x, curb_top, rect.get_center().y)
	parent.add_child(glass)
	glass.owner = owner


## Невходимое здание: сплошная коробка от `ground` до крыши (у скатной — до карниза).
static func _solid(b: Dictionary, pitched: bool, parent: Node3D, owner: Node) -> void:
	var plan := LevelDataMath.plan_rect(b["footprint"])
	var top := LevelPitchedRoof.eave(b) if pitched else float((b["roof"] as Dictionary)["height"])
	var block := G.add_box(parent, "Volume", Vector3(plan.position.x, float(b["ground"]), plan.position.y), Vector3(plan.end.x, top, plan.end.y), owner)
	G.paint(block, G.KIND_WALL, (b["shell"] as Dictionary)["material"])
	LevelOccluders.cover(block, owner)


## Сцена интерьера дочерним узлом здания в `(footprint.min.x, ground, footprint.min.z)`.
static func _interior(b: Dictionary, parent: Node3D, owner: Node) -> Node3D:
	var scene := load(String(b["interior"])) as PackedScene
	var interior := scene.instantiate() as Node3D
	var plan := LevelDataMath.plan_rect(b["footprint"])
	interior.name = "Interior"
	interior.position = Vector3(plan.position.x, float(b["ground"]), plan.position.y)
	parent.add_child(interior)
	interior.owner = owner
	return interior


## Плиты балконов: шире проёма на толщину стены с каждой стороны, глубина `depth` наружу.
static func _balconies(b: Dictionary, parent: Node3D, owner: Node) -> void:
	var t := _thickness(b)
	for e: Dictionary in b["entrances"]:
		if e["kind"] != "balcony":
			continue
		var base := LevelDataMath.point(e["base"])
		var half := float((e["size"] as Array)[0]) * 0.5 + t
		var out := outward(e["side"])
		var reach := base + out * float(e["depth"])
		var across := Vector3(absf(out.z), 0.0, absf(out.x)) * half
		var lo := base.min(reach) - across - Vector3(0.0, t, 0.0)
		var hi := base.max(reach) + across
		G.paint(G.add_box(parent, "Balcony_" + _node_name(e["id"]), lo, hi, owner), G.KIND_BALCONY)


## Площадки пожарных лестниц у окон `landings`: от края окна до лестницы, вровень с подоконником.
static func _landings(b: Dictionary, parent: Node3D, owner: Node) -> void:
	var t := _thickness(b)
	var windows := {}
	for e: Dictionary in b["entrances"]:
		windows[e["id"]] = e
	for ladder: Dictionary in b["ladders"]:
		var foot := LevelDataMath.point(ladder["bottom"])
		for id: String in ladder["landings"]:
			if not windows.has(id):
				continue  # окно другого здания: площадку строит его здание
			var e: Dictionary = windows[id]
			var base := LevelDataMath.point(e["base"])
			var out := outward(e["side"])
			var half := float((e["size"] as Array)[0]) * 0.5
			var along := Vector3(absf(out.z), 0.0, absf(out.x))
			var reach := maxf(t, absf((foot - base).dot(out)) + t)
			var ends := [base - along * half, base + along * half, foot - along * t, foot + along * t]
			var lo := Vector3(INF, base.y - t, INF)
			var hi := Vector3(-INF, base.y, -INF)
			for p: Vector3 in ends:
				for q: Vector3 in [p, p + out * reach]:
					lo = Vector3(minf(lo.x, q.x), lo.y, minf(lo.z, q.z))
					hi = Vector3(maxf(hi.x, q.x), hi.y, maxf(hi.z, q.z))
			# Площадка стоит снаружи стены: от грани наружу.
			G.paint(G.add_box(parent, "Landing_" + _node_name(id), lo, hi, owner), G.KIND_LANDING)


static func _thickness(b: Dictionary) -> float:
	return float((b["shell"] as Dictionary)["wall_thickness"])


static func _node_name(id: String) -> String:
	return id.replace(".", "_")
