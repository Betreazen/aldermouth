class_name LevelDoors
extends RefCounted
## Двери и лестницы руками (ставит сборщик по данным). Дверь — `door.tscn` на петле;
## дверь входа стоит посреди толщины наружной стены, внутренняя — на своей точке `base`. Через каждую
## дверь — `NavigationLink3D` (навмеш запекается при закрытых дверях): у запертой — слой ключа.
## Связь лежит вне створки (`top_level`): открытая дверь её не двигает.

const DOOR_SCENE := preload("res://features/world/door.tscn")
const LADDER_SCENE := preload("res://features/world/ladder.tscn")
const AGENT_RADIUS_PATH := "guards.navigation.agent_radius"


## Двери всех зданий под `parent`.
static func build_doors(data: Dictionary, config: GameConfig, parent: Node3D, owner: Node) -> void:
	var radius: float = config.value(AGENT_RADIUS_PATH)
	for b: Dictionary in data["buildings"]:
		var t := float((b["shell"] as Dictionary)["wall_thickness"])
		var entrance_sides := {}
		for e: Dictionary in b["entrances"]:
			if e.has("door"):
				entrance_sides[e["door"]] = e["side"]
		for d: Dictionary in b["doors"]:
			var facing := facing_vector(d["facing"])
			var center := LevelDataMath.point(d["base"])
			if entrance_sides.has(d["id"]):
				center -= LevelShells.outward(entrance_sides[d["id"]]) * t * 0.5
			var layer := LevelDataMath.GENERAL_LAYER
			if d.has("key"):
				layer = LevelDataMath.key_layer(data, d["key"])
			# Концы связи — за гранью стены на диаметр агента: там навмеш, отступивший от стены на радиус.
			_door(d, center, facing, t, t * 0.5 + radius * 2.0, layer, parent, owner)


## Лестницы руками улицы и зданий под `parent`.
static func build_ladders(data: Dictionary, parent: Node3D, owner: Node) -> void:
	var all: Array = ((data["outdoor"] as Dictionary)["ladders"] as Array).duplicate()
	for b: Dictionary in data["buildings"]:
		all.append_array(b["ladders"])
	for l: Dictionary in all:
		var ladder := LADDER_SCENE.instantiate() as Ladder
		ladder.name = String(l["id"]).replace(".", "_")
		ladder.content_id = l["id"]
		ladder.kind = StringName(l["kind"])
		ladder.bottom = LevelDataMath.point(l["bottom"])
		ladder.top = LevelDataMath.point(l["top"])
		ladder.facing = facing_vector(l["facing"])
		ladder.surface = StringName(l["surface"])
		parent.add_child(ladder)
		ladder.owner = owner


## Направление стороны света: north — −Z, south — +Z, east — +X, west — −X.
static func facing_vector(facing: String) -> Vector3:
	return LevelShells.outward(facing)


static func _door(d: Dictionary, center: Vector3, facing: Vector3, frame_depth: float, reach: float, layer: int, parent: Node3D, owner: Node) -> void:
	var size: Array = d["size"]
	var width := float(size[0])
	var along := Vector3(facing.z, 0.0, -facing.x)
	var door := DOOR_SCENE.instantiate() as Door
	door.name = String(d["id"]).replace(".", "_")
	door.content_id = d["id"]
	door.key = d.get("key", "")
	door.size = Vector2(width, float(size[1]))
	door.frame_depth = frame_depth
	door.transform = Transform3D(Basis(along, Vector3.UP, facing), center - along * width * 0.5)
	parent.add_child(door)
	door.owner = owner
	var link := NavigationLink3D.new()
	link.name = "Link"
	link.top_level = true
	link.bidirectional = true
	link.navigation_layers = layer
	link.start_position = center - facing * reach
	link.end_position = center + facing * reach
	door.add_child(link)
	link.owner = owner
