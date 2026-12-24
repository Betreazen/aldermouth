class_name LevelRooms
extends RefCounted
## Объёмы комнат (`RoomVolume`): по коробке на каждую комнату `[[rooms]]` здания —
## от `floor_y` до верха её этажа, с признаком «видна снаружи».

const ROOMS_GROUP := "Rooms"


## Объёмы комнат здания `b` в группе `Rooms` под `root`.
static func build(b: Dictionary, root: Node3D, owner: Node) -> void:
	if (b["rooms"] as Array).is_empty():
		return
	var group := LevelGeometry.group(root, ROOMS_GROUP, owner)
	var tops := {}
	for storey: Dictionary in b["levels"]:
		tops[int(storey["index"])] = float(storey["elevation"]) + float(storey["height"])
	for room: Dictionary in b["rooms"]:
		var rect := LevelDataMath.plan_rect(room["rect"])
		var bottom := float(room["floor_y"])
		var top: float = tops[int(room["level"])]
		var volume := RoomVolume.new()
		volume.name = String(room["id"]).replace(".", "_")
		volume.room_id = room["id"]
		volume.building_id = b["id"]
		volume.visible_outside = visible_outside(b, room)
		volume.collision_layer = 0
		volume.collision_mask = 0
		volume.monitoring = false
		volume.monitorable = false
		volume.position = Vector3(rect.get_center().x, bottom, rect.get_center().y)
		group.add_child(volume)
		volume.owner = owner
		var shape := CollisionShape3D.new()
		shape.name = "Shape"
		var box := BoxShape3D.new()
		box.size = Vector3(rect.size.x, top - bottom, rect.size.y)
		shape.shape = box
		shape.position = Vector3(0.0, (top - bottom) * 0.5, 0.0)
		volume.add_child(shape)
		shape.owner = owner


## Комната видна снаружи: в неё ведёт вход или её пересекает пустота на её этаже (пустота занимает
## этажи от `from_level` до `to_level`, не включая его).
static func visible_outside(b: Dictionary, room: Dictionary) -> bool:
	for e: Dictionary in b["entrances"]:
		if e["leads_to"] == room["id"]:
			return true
	var level := int(room["level"])
	var rect := LevelDataMath.plan_rect(room["rect"])
	for void_data: Dictionary in b["voids"]:
		var on_level := int(void_data["from_level"]) <= level and level < int(void_data["to_level"])
		if on_level and LevelDataMath.plan_rect(void_data["rect"]).intersects(rect):
			return true
	return false
