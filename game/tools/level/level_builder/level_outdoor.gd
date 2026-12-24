class_name LevelOutdoor
extends RefCounted
## Улица («Кто строит землю»): зоны, вода, уличные блоки, ступени и пандусы, люки.
##
## Зона `solid` — коробка от `level.base_y` до `elevation`, `slab` — плита `slab_thickness`, `none` —
## ничего. Люк в мостовой — колодец в сплошной зоне до пола того, куда он ведёт. Вода — дно от
## `base_y` до `surface_y − depth` и объём воды без коллизии (группа `WATER_GROUP`: тела в нём
## спрятаны). Все числа — из данных.

const G := preload("res://tools/level/level_builder/level_geometry.gd")
## Группа объёмов воды: прятка тел и проверки уровня находят воду по ней.
const WATER_GROUP := &"level_water"
## Тип блока зоны по её виду (`zones[].kind`) для `[block_materials]`; прочие виды — пол.
const ZONE_KINDS := {"roof": G.KIND_ROOF, "wall": G.KIND_WALL}


## Строит улицу уровня `data` под `parent`, владелец узлов — `owner`.
static func build(data: Dictionary, parent: Node3D, owner: Node) -> void:
	var outdoor: Dictionary = data["outdoor"]
	var base_y := float((data["level"] as Dictionary)["base_y"])
	var floors := _floor_heights(data)
	var zones := G.group(parent, "Zones", owner)
	for zone: Dictionary in outdoor["zones"]:
		_zone(zone, outdoor["hatches"], floors, base_y, zones, owner)
	var blocks := G.group(parent, "Blocks", owner)
	for block: Dictionary in outdoor["blocks"]:
		add_block(block, blocks, owner)
	var water := G.group(parent, "Water", owner)
	for pool: Dictionary in outdoor["water"]:
		add_water(pool, base_y, water, owner)
	var stairs := G.group(parent, "Stairs", owner)
	for stair: Dictionary in outdoor["stairs"]:
		_stair(stair, stairs, owner)


## Блок данных (`[[blocks]]` улицы или здания): коробка `min`…`max`.
static func add_block(block: Dictionary, parent: Node3D, owner: Node) -> void:
	var node := G.add_box(parent, _node_name(block["id"]), LevelDataMath.point(block["min"]), LevelDataMath.point(block["max"]), owner)
	G.paint(node, G.KIND_BLOCK, block["surface"])


## Вода: дно от `base_y` и объём от дна до поверхности (Area3D без коллизии с миром).
static func add_water(pool: Dictionary, base_y: float, parent: Node3D, owner: Node) -> void:
	var rect := LevelDataMath.plan_rect(pool["rect"])
	var surface := float(pool["surface_y"])
	var bottom := surface - float(pool["depth"])
	var name := _node_name(pool["id"])
	G.paint(G.add_box(parent, name + "_bed", Vector3(rect.position.x, base_y, rect.position.y), Vector3(rect.end.x, bottom, rect.end.y), owner), G.KIND_WATER_BED)
	var volume := Area3D.new()
	volume.name = name
	volume.collision_layer = PhysicsLayers.TRIGGERS
	volume.collision_mask = 0
	volume.monitoring = false
	volume.add_to_group(WATER_GROUP, true)
	volume.set_meta(&"content_id", String(pool["id"]))
	parent.add_child(volume)
	volume.owner = owner
	var shape := CollisionShape3D.new()
	shape.name = "Volume"
	var box := BoxShape3D.new()
	box.size = Vector3(rect.size.x, surface - bottom, rect.size.y)
	shape.shape = box
	shape.position = Vector3(rect.get_center().x, (surface + bottom) * 0.5, rect.get_center().y)
	volume.add_child(shape)
	shape.owner = owner
	var top := MeshInstance3D.new()
	top.name = "Surface"
	var plane := PlaneMesh.new()
	plane.size = rect.size
	top.mesh = plane
	top.position = Vector3(rect.get_center().x, surface, rect.get_center().y)
	volume.add_child(top)
	top.owner = owner


## Пол того, куда ведёт люк: `floor_y` комнаты или `elevation` зоны, по id.
static func _floor_heights(data: Dictionary) -> Dictionary:
	var out := {}
	for zone: Dictionary in (data["outdoor"] as Dictionary)["zones"]:
		out[zone["id"]] = float(zone["elevation"])
	for building: Dictionary in data["buildings"]:
		for room: Dictionary in building["rooms"]:
			out[room["id"]] = float(room["floor_y"])
	return out


static func _zone(zone: Dictionary, hatches: Array, floors: Dictionary, base_y: float, parent: Node3D, owner: Node) -> void:
	var rect := LevelDataMath.plan_rect(zone["rect"])
	var top := float(zone["elevation"])
	var name := _node_name(zone["id"])
	match String(zone["support"]):
		"slab":
			var bottom := top - float(zone["slab_thickness"])
			_paint(G.add_box(parent, name, Vector3(rect.position.x, bottom, rect.position.y), Vector3(rect.end.x, top, rect.end.y), owner), zone)
		"solid":
			_solid_zone(zone, rect, hatches, floors, base_y, parent, owner)
		_:
			pass  # support = none: пол строит здание или блок.


## Сплошная зона с колодцами люков: ниже самого глубокого дна — целиком, выше — с дырами по люкам.
static func _solid_zone(zone: Dictionary, rect: Rect2, hatches: Array, floors: Dictionary, base_y: float, parent: Node3D, owner: Node) -> void:
	var top := float(zone["elevation"])
	var name := _node_name(zone["id"])
	var shafts: Array[Rect2] = []
	var floor_y := top
	for hatch: Dictionary in hatches:
		var p := LevelDataMath.point(hatch["position"])
		var size: Array = hatch["size"]
		var hole := Rect2(p.x - float(size[0]) * 0.5, p.z - float(size[1]) * 0.5, float(size[0]), float(size[1]))
		if rect.intersects(hole) and floors.has(hatch["leads_to"]):
			shafts.append(hole)
			floor_y = minf(floor_y, float(floors[hatch["leads_to"]]))
	if shafts.is_empty():
		_paint(G.add_box(parent, name, Vector3(rect.position.x, base_y, rect.position.y), Vector3(rect.end.x, top, rect.end.y), owner), zone)
		return
	_paint(G.add_box(parent, name, Vector3(rect.position.x, base_y, rect.position.y), Vector3(rect.end.x, floor_y, rect.end.y), owner), zone)
	var i := 0
	for piece in G.rect_minus(rect, shafts):
		_paint(G.add_box(parent, "%s_%d" % [name, i], Vector3(piece.position.x, floor_y, piece.position.y), Vector3(piece.end.x, top, piece.end.y), owner), zone)
		i += 1


## Уличная лестница: `step_count` ступеней-коробок или пандус (плита толщиной в подъём).
static func _stair(stair: Dictionary, parent: Node3D, owner: Node) -> void:
	var bottom := LevelDataMath.point(stair["bottom"])
	var top := LevelDataMath.point(stair["top"])
	var width := float(stair["width"])
	var name := _node_name(stair["id"])
	if String(stair["kind"]) == "ramp":
		G.paint(G.add_slope(parent, name, bottom, top, width, top.y - bottom.y, owner), G.KIND_RAMP)
		return
	var flat := Vector3(top.x - bottom.x, 0.0, top.z - bottom.z)
	var forward := flat.normalized()
	var side := Vector3.UP.cross(forward).normalized()
	var basis := Basis(side, Vector3.UP, forward)
	var count := int(stair["step_count"])
	var depth := flat.length() / count
	var rise := (top.y - bottom.y) / count
	for i in count:
		var center := bottom + forward * depth * (i + 0.5)
		G.paint(G.add_oriented_box(parent, "%s_%d" % [name, i], center, Vector3(width, rise * (i + 1), depth), basis, owner), G.KIND_STAIRS)


static func _paint(block: Node, zone: Dictionary) -> void:
	G.paint(block, ZONE_KINDS.get(String(zone["kind"]), G.KIND_FLOOR), zone["surface"])


## Имя узла из id данных: точки недопустимы в именах узлов.
static func _node_name(id: String) -> String:
	return id.replace(".", "_")
