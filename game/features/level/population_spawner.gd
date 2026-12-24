class_name PopulationSpawner
extends Node
## Расстановка при запуске: охрана и предметы по `placement.toml` уровня.
##
## Пока владельцем расстановки не стало ядро (М15), спавнер ставит узлы по данным `LevelData`,
## которые загрузил уровень: охранник — `guard.tscn` с id из данных, маршрутом из `points`, ключом на
## поясе (слой навигации ключа) и пометкой цели из `mission.toml`; предмет — метка с id и видом.
## Потом спавнер будет только отвечать на события ядра `AgentSpawned` и `ItemSpawned`.

const GUARD_SCENE := preload("res://features/guard/guard.tscn")


## Расставляет население по проверенным данным уровня `level` под `actors`.
func spawn(level: LevelData, actors: Node3D) -> void:
	var data := level.to_dictionary()
	var targets := _mission_targets(data)
	var placement: Dictionary = data["placement"]
	for g: Dictionary in placement["guards"]:
		_guard(data, g, targets.has(g["id"]), actors)
	var items := Node3D.new()
	items.name = "Items"
	actors.add_child(items)
	for p: Dictionary in placement["pickups"]:
		var item := Marker3D.new()
		item.name = String(p["id"])
		item.position = LevelDataMath.point(p["position"])
		item.set_meta(&"content_id", p["id"])
		item.set_meta(&"kind", StringName(p["kind"]))
		items.add_child(item)


static func _mission_targets(data: Dictionary) -> Dictionary:
	var out := {}
	for o: Dictionary in (data["mission"] as Dictionary)["objectives"]:
		if o["kind"] == "eliminate" and o.has("target"):
			out[o["target"]] = true
	return out


func _guard(data: Dictionary, g: Dictionary, is_target: bool, actors: Node3D) -> void:
	var route := PatrolRoute.new()
	route.name = "Route_" + String(g["id"])
	actors.add_child(route)
	var points: Array = g["points"]
	for i in points.size():
		var p: Dictionary = points[i]
		var point := PatrolPoint.new()
		point.name = "P%d" % i
		point.position = LevelDataMath.point(p["position"])
		point.wait_seconds = float(p["wait"])
		if p.has("facing"):
			point.facing = _heading(p["facing"])
		route.add_child(point)
	var guard := GUARD_SCENE.instantiate() as Guard
	guard.name = String(g["id"])
	guard.content_id = g["id"]
	guard.archetype = StringName(g["archetype"])
	guard.patrol_route = route
	guard.is_mission_target = is_target
	var first: Dictionary = points[0]
	guard.position = LevelDataMath.point(first["position"])
	if first.has("facing"):
		var facing := _heading(first["facing"])
		guard.rotation.y = atan2(-facing.x, -facing.y)
	if g.has("carries_key"):
		guard.key = g["carries_key"]
		guard.extra_navigation_layers = LevelDataMath.key_layer(data, g["carries_key"])
	actors.add_child(guard)


## Направление на плане `[x, z]` из данных (`facing`) — как `Vector2(x, z)`.
static func _heading(data: Array) -> Vector2:
	return Vector2(float(data[0]), float(data[1]))
