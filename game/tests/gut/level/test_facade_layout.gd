extends GutTest
## `FacadeLayout.openings`: проёмы — ровно входы из данных, и собранная оболочка
## полигона пуста в каждом проёме стены (оболочка и фасад режут по одной функции).

const LEVEL_DIR := "res://data/levels/test_polygon"
const WORLD := "res://levels/test_polygon/generated/test_polygon_world.tscn"
const TUNING := "res://data/tuning"

var _data: Dictionary


func before_all() -> void:
	_data = LevelData.load(LEVEL_DIR, GameConfig.load_from(TUNING)).to_dictionary()


func test_openings_match_entrances_of_every_building() -> void:
	for b: Dictionary in _data["buildings"]:
		var openings := FacadeLayout.openings(b, {})
		var entrances: Array = b["entrances"]
		assert_eq(openings.size(), entrances.size(), "здание %s: проёмов столько же, сколько входов" % b["id"])
		for i in entrances.size():
			var e: Dictionary = entrances[i]
			var o := openings[i]
			assert_eq(o["entrance_id"], e["id"])
			assert_eq(o["side"], e["side"])
			assert_eq(o["level"], int(e["level"]))
			assert_eq(o["insert"], StringName(e["kind"]))
			var size: Array = e["size"]
			var rect := Rect2(o["rect_min"], (o["rect_max"] as Vector2) - (o["rect_min"] as Vector2))
			assert_almost_eq(rect.size.x, float(size[0]), 1e-4, "%s: ширина" % e["id"])
			if e["side"] in FacadeLayout.WALL_SIDES:
				assert_almost_eq(rect.size.y, float(size[1]), 1e-4, "%s: высота" % e["id"])
				assert_almost_eq(rect.position.y, float((e["base"] as Array)[1]), 1e-4, "%s: низ" % e["id"])


func test_style_free_layout_has_no_decorative_windows() -> void:
	for b: Dictionary in _data["buildings"]:
		for o: Dictionary in FacadeLayout.openings(b, {}):
			assert_false(String(o["entrance_id"]).is_empty(), "без стиля — только входы")


func test_built_shell_is_open_in_every_wall_opening() -> void:
	var world := (load(WORLD) as PackedScene).instantiate() as Node3D
	add_child_autofree(world)
	await wait_physics_frames(2)
	var space := world.get_world_3d().direct_space_state
	for b: Dictionary in _data["buildings"]:
		var t := float((b["shell"] as Dictionary)["wall_thickness"])
		for e: Dictionary in b["entrances"]:
			if not e["side"] in FacadeLayout.WALL_SIDES:
				continue
			var base := LevelDataMath.point(e["base"])
			var size: Array = e["size"]
			var inside := base - LevelShells.outward(e["side"]) * t * 0.5 + Vector3.UP * float(size[1]) * 0.5
			var query := PhysicsPointQueryParameters3D.new()
			query.position = inside
			query.collision_mask = PhysicsLayers.WORLD
			var hits := space.intersect_point(query)
			var blockers := hits.filter(func(h: Dictionary) -> bool: return not h["collider"] is Door)
			assert_eq(blockers.size(), 0, "%s: в проёме стены пусто (%s)" % [e["id"], inside])
