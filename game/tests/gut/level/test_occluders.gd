extends GutTest
## Окклюдеры и объёмы комнат собранного полигона (слой 1): окклюдеры есть у стен,
## крыши, перекрытий и объёма невходимого здания и не закрывают проёмы входов, пустоту атриума и
## лестничные проёмы; объём комнаты — у каждой комнаты, признак «видна снаружи» — по входам и пустотам.

const LEVEL_ID := "test_polygon"
const LEVEL_DIR := "res://data/levels/test_polygon"
const TUNING_DIR := "res://data/tuning"
## Насколько ниже отметки этажа щупать перекрытие (внутри толщины плиты), м.
const SLAB_PROBE := 0.1

var _world: Node3D
var _data: Dictionary
var _boxes: Array[AABB] = []


func before_all() -> void:
	_data = LevelData.load(LEVEL_DIR, GameConfig.load_from(TUNING_DIR)).to_dictionary()
	_world = LevelCheckWorld.built_world(LEVEL_ID)
	add_child(_world)
	for node in _world.find_children("*", "OccluderInstance3D", true, false):
		var occluder := node as OccluderInstance3D
		var box := occluder.occluder as BoxOccluder3D
		if box != null:
			_boxes.append(AABB(occluder.global_position - box.size * 0.5, box.size))


func after_all() -> void:
	_world.free()


func test_house_has_wall_roof_and_floor_occluders() -> void:
	var house := _world.get_node(^"Buildings/test_house") as Node3D
	var walls := 0
	var roofs := 0
	for node in house.get_node(^"Shell").get_children():
		if not node.has_node(NodePath(LevelOccluders.OCCLUDER_NAME)):
			continue
		if node.name.begins_with("L"):
			walls += 1
		elif node.name.begins_with("Roof"):
			roofs += 1
	assert_gt(walls, 0, "окклюдеры стен")
	assert_gt(roofs, 0, "окклюдеры крыши")
	assert_gt(house.get_node(NodePath(LevelOccluders.FLOORS_GROUP)).get_child_count(), 0, "окклюдеры перекрытий")
	var shed := _world.get_node(^"Buildings/test_shed/Shell/Volume")
	assert_true(shed.has_node(NodePath(LevelOccluders.OCCLUDER_NAME)), "невходимое здание — окклюдер объёма")


func test_occluders_leave_openings_voids_and_stairwells_open() -> void:
	var probes: Array[Array] = []
	for b: Dictionary in _data["buildings"]:
		var t := float((b["shell"] as Dictionary)["wall_thickness"])
		for e: Dictionary in b["entrances"]:
			var size: Array = e["size"]
			var inward := -LevelShells.outward(e["side"]) * t * 0.5
			probes.append(["%s %s" % ["окно" if e["kind"] == "window" else "проём", e["id"]], LevelDataMath.point(e["base"]) + Vector3.UP * float(size[1]) * 0.5 + inward])
		# Отметки перекрытий по номеру этажа; над верхним — крыша.
		var elevation := {LevelShells.top_index(b) + 1: float((b["roof"] as Dictionary)["height"])}
		for storey: Dictionary in b["levels"]:
			elevation[int(storey["index"])] = float(storey["elevation"])
		for v: Dictionary in b["voids"]:
			var c := LevelDataMath.plan_rect(v["rect"]).get_center()
			# Пустота открыта от пола этажа from_level (сам пол есть) до to_level включительно.
			for level in range(int(v["from_level"]) + 1, int(v["to_level"]) + 1):
				if elevation.has(level):
					var e: float = elevation[level]
					probes.append(["пустота %s на %.1f" % [v["id"], e], Vector3(c.x, e - SLAB_PROBE, c.y)])
		for s: Dictionary in b["stairs"]:
			var mid := (LevelDataMath.point(s["bottom"]) + LevelDataMath.point(s["top"])) * 0.5
			var top := LevelDataMath.point(s["top"])
			probes.append(["лестница %s" % s["id"], Vector3(mid.x, top.y - SLAB_PROBE, mid.z)])
	assert_gt(probes.size(), 0)
	assert_true(probes.any(func(p: Array) -> bool: return String(p[0]).begins_with("окно ")), "пробы окон есть: ниша окна не закрыта")
	for probe in probes:
		var p: Vector3 = probe[1]
		var hits := _boxes.filter(func(box: AABB) -> bool: return box.grow(-0.001).has_point(p))
		assert_eq(hits.size(), 0, "%s %s: окклюдер не закрывает" % [probe[0], p])


func test_every_room_has_a_volume_with_outside_flag() -> void:
	var volumes := {}
	for node in _world.find_children("*", "Area3D", true, false):
		if node is RoomVolume:
			volumes[(node as RoomVolume).room_id] = node
	var rooms := 0
	for b: Dictionary in _data["buildings"]:
		rooms += (b["rooms"] as Array).size()
	assert_eq(volumes.size(), rooms, "объём на каждую комнату")
	assert_true((volumes["test_house.hall"] as RoomVolume).visible_outside, "в зал ведёт дверь")
	assert_true((volumes["test_house.attic"] as RoomVolume).visible_outside, "чердак пересекает атриум")
	assert_false((volumes["test_house.parlor"] as RoomVolume).visible_outside, "гостиная — глубокая комната")
	var hall := volumes["test_house.hall"] as RoomVolume
	assert_eq(hall.collision_layer, 0, "объём ничего не ловит")
	assert_false(hall.monitoring)
