extends GutTest
## Метрики части уровня (`level_metrics.gd --region=…`): разбор ключа, охрана региона по точкам
## маршрута, изовисты только по глазам и клеткам внутри, площадь — навмеш, обрезанный по региону,
## отдельное имя отчёта; без ключа — всё как раньше.

const TUNING_DIR := "res://data/tuning"
## Каталог отчётов теста — свой у процесса Godot (`TestDirs`): параллельные прогоны не мешают.
var _report_dir := TestDirs.path("level_metrics_region/")


func after_all() -> void:
	for file: String in ["lvl_metrics.json", "lvl_metrics.md", "lvl_metrics_-5_-80_10_-40.json", "lvl_metrics_-5_-80_10_-40.md", "lvl_metrics_yard.json", "lvl_metrics_yard.md"]:
		DirAccess.remove_absolute(_report_dir + file)


func test_rectangle_corners_in_any_order() -> void:
	var a := _parse("-5,-80,10,-40")
	var b := _parse("10,-40,-5,-80")
	var c := _parse(" 10 , -80 , -5 , -40 ")
	for r: MetricsRegion in [a, b, c]:
		assert_eq(r.rect, Rect2(-5.0, -80.0, 15.0, 40.0), "углы в любом порядке — тот же прямоугольник")
		assert_false(r.whole)
		assert_eq(r.zone, "")
	assert_eq(a.suffix(), "_-5_-80_10_-40")
	assert_eq(_parse("-12.5,0,1.25,3").suffix(), "_-12.5_0_1.25_3", "дробные углы — как есть")


func test_zone_name_gives_its_rectangle() -> void:
	var r := _parse("yard")
	assert_eq(r.rect, Rect2(-7.5, -65.5, 11.5, 12.0))
	assert_eq(r.zone, "yard")
	assert_eq(r.suffix(), "_yard")


func test_bad_region_is_an_error() -> void:
	for value: String in ["", "1,2,3", "1,2,3,4,5", "a,b,c,d", "1,,3,4", "1,2,1,5", "0,0,4,0", "nowhere", "200,200,300,300", "100,0,120,5", "flat"]:
		var parsed := MetricsRegion.parse(value, _level_data())
		assert_null(parsed["region"], "«%s» — не регион" % value)
		assert_ne(String(parsed["error"]), "", "у «%s» понятная ошибка" % value)


func test_script_arguments() -> void:
	var script: GDScript = load("res://tools/level/level_metrics.gd")
	var plain: Dictionary = script.parse_args(PackedStringArray(["lvl"]))
	assert_eq([plain["level_id"], plain["region"], plain["error"]], ["lvl", null, ""], "без ключа — как раньше")
	var keyed: Dictionary = script.parse_args(PackedStringArray(["--region=1,2,3,4", "lvl"]))
	assert_eq([keyed["level_id"], keyed["region"], keyed["error"]], ["lvl", "1,2,3,4", ""])
	for bad: Array in [[], ["a", "b"], ["lvl", "--zone=x"], ["lvl", "--region=1,2,3,4", "--region=yard"], ["--region=yard"]]:
		assert_ne(String(script.parse_args(PackedStringArray(bad))["error"]), "", "%s — ошибка (код 2)" % [bad])


func test_guard_in_region_if_any_route_point_inside() -> void:
	var region := MetricsRegion.from_corners(Vector2(0, 0), Vector2(10, 10))
	var one_inside := _guard("p1", "patrol", [[-20.0, 0.0, -20.0], [5.0, 0.0, 5.0], [30.0, 0.0, 30.0]])
	var crossing := _guard("p2", "patrol", [[-20.0, 0.0, 5.0], [30.0, 0.0, 5.0]])
	# Узлы и открытые отрезки снаружи; регион пересекает только отрезок от последнего узла к первому.
	var closing := _guard("p3", "patrol", [[-5.0, 0.0, 5.0], [-5.0, 0.0, -5.0], [15.0, 0.0, -5.0], [15.0, 0.0, 5.0]])
	var outside := _guard("p4", "patrol", [[-20.0, 0.0, -5.0], [30.0, 0.0, -5.0], [30.0, 0.0, -20.0]])
	var post_inside := _guard("s1", "post", [[10.0, 0.0, 10.0]])
	var post_outside := _guard("s2", "post", [[10.5, 0.0, 10.0]])
	assert_true(region.has_guard(one_inside), "одна точка маршрута внутри — в регионе")
	assert_true(region.has_guard(crossing), "узлы снаружи, отрезок пересекает регион — в регионе")
	assert_true(region.has_guard(closing), "пересекает только замыкающий отрезок круга — в регионе")
	assert_false(region.has_guard(outside), "маршрут целиком снаружи — не в регионе")
	var past_corner := _guard("p5", "patrol", [[9.0, 0.0, 12.0], [12.0, 0.0, 9.0]])
	assert_false(region.has_guard(past_corner), "отрезок проходит мимо угла (охваты пересекаются) — не в регионе")
	assert_true(region.has_guard(_guard("p6", "patrol", [[8.0, 0.0, 11.0], [11.0, 0.0, 8.0]])), "срезает угол — в регионе")
	assert_true(region.has_guard(post_inside), "пост на краю — внутри")
	assert_false(region.has_guard(post_outside))
	var data := {"placement": {"guards": [one_inside, crossing, closing, outside, post_inside, post_outside]}, "buildings": []}
	var scoped := region.scope(data)
	var ids := ((scoped["placement"] as Dictionary)["guards"] as Array).map(func(g: Dictionary) -> String: return g["id"])
	assert_eq(ids, ["p1", "p2", "p3", "s1"])
	assert_eq(((data["placement"] as Dictionary)["guards"] as Array).size(), 6, "данные уровня не меняются")
	assert_eq(MetricsData.m13(scoped)["value"], 4.0, "М13 — охрана региона")
	assert_eq(MetricsData.m16(scoped)["details"]["guards"].keys(), ["p1", "p2", "p3"], "М16 — патрули региона, маршрут целиком")


func test_area_is_navmesh_clipped_to_region() -> void:
	var navmesh := NavigationMesh.new()
	# Квадрат 10 × 10 на земле, квадрат 2 × 2 на 4 м и квадрат 2 × 2 далеко за регионом.
	navmesh.vertices = PackedVector3Array([
		Vector3(0, 0, 0), Vector3(10, 0, 0), Vector3(10, 0, 10), Vector3(0, 0, 10),
		Vector3(0, 4, 0), Vector3(2, 4, 0), Vector3(2, 4, 2), Vector3(0, 4, 2),
		Vector3(50, 0, 50), Vector3(52, 0, 50), Vector3(52, 0, 52), Vector3(50, 0, 52),
	])
	for start: int in [0, 4, 8]:
		navmesh.add_polygon(PackedInt32Array([start, start + 1, start + 2, start + 3]))
	var region := MetricsRegion.from_corners(Vector2(5, -1), Vector2(-1, 20))
	var polys := MetricsNavmesh.polygons(navmesh, region)
	assert_eq(polys.size(), 2, "многоугольник за регионом выпал")
	assert_almost_eq(float(MetricsNavmesh.m1(polys)["value"]), 54.0, 0.001, "М1 — половина большого квадрата и малый")
	var data := {"level": {"ground": 0.0}, "metrics": {"params": {"above_street": 2.5}}}
	assert_almost_eq(float(MetricsNavmesh.m2(polys, data)["value"]), 4.0 / 54.0, 0.0001, "М2 — по обрезанной площади")
	assert_almost_eq((polys[0]["centre"] as Vector3).x, 2.5, 0.001, "середина — у обрезанного куска")
	var slope := NavigationMesh.new()
	# Наклонный треугольник: высота растёт по x; обрезка по x = 1 даёт высоту 1 на срезе.
	slope.vertices = PackedVector3Array([Vector3(0, 0, 0), Vector3(2, 2, 0), Vector3(0, 0, 2)])
	slope.add_polygon(PackedInt32Array([0, 1, 2]))
	var cut := MetricsNavmesh.polygons(slope, MetricsRegion.from_corners(Vector2(0, 0), Vector2(1, 2)))
	assert_almost_eq(float(cut[0]["area"]), 1.5, 0.001, "срез треугольника — трапеция 1,5 м²")
	# Квадрат 0…10 касается региона 10…20 только ребром — выпадает; регион внутри квадрата — весь
	# регион; обход вершин в обратную сторону площадь не меняет.
	assert_eq(MetricsNavmesh.polygons(navmesh, MetricsRegion.from_corners(Vector2(10, 0), Vector2(20, 10))).size(), 0, "касание ребром — не площадь")
	var inner := MetricsNavmesh.polygons(navmesh, MetricsRegion.from_corners(Vector2(3, 3), Vector2(7, 8)))
	assert_almost_eq(float(MetricsNavmesh.m1(inner)["value"]), 20.0, 0.001, "регион внутри многоугольника")
	var reversed := NavigationMesh.new()
	reversed.vertices = navmesh.vertices
	reversed.add_polygon(PackedInt32Array([3, 2, 1, 0]))
	assert_almost_eq(float(MetricsNavmesh.m1(MetricsNavmesh.polygons(reversed, region))["value"]), 50.0, 0.001, "обход в обратную сторону")


func test_isovists_use_only_eyes_and_cells_inside() -> void:
	var config := GameConfig.load_from(TUNING_DIR)
	var data := _surface_data([
		_guard("in", "post", [[1.0, 0.0, 1.0]]),
		_guard("out", "post", [[30.0, 0.0, 30.0]]),
	])
	var region := MetricsRegion.from_corners(Vector2(0, 0), Vector2(10, 10))
	var world := Node3D.new()
	add_child_autofree(world)
	var surface := MetricsSurface.new(world, world.get_world_3d().navigation_map, data, config, region)
	surface.samples = [
		{"cell": Vector2i(0, 0), "p": Vector3(1, 0, 1), "sky": true, "guard": true},
		{"cell": Vector2i(1, 0), "p": Vector3(3, 0, 1), "sky": true, "guard": true},
		{"cell": Vector2i(20, 20), "p": Vector3(30, 0, 30), "sky": true, "guard": true},
		{"cell": Vector2i(2, 0), "p": Vector3(5, 0, 1), "sky": true, "guard": false},
	]
	var isovists := MetricsIsovists.new(surface, world, data, config)
	var eyes := isovists.eyes()
	assert_eq(eyes.size(), 1, "глаз за регионом нет, даже если охранник в данных")
	assert_eq(eyes[0][0], Vector3(1, 0, 1))
	assert_eq(int(isovists.m19()["details"]["cells"]), 2, "клетки М19 — грани навмеша внутри региона")
	assert_almost_eq(float(surface.m3()["value"]), 1.0 / 3.0, 0.0001, "М3 — по граням внутри")
	assert_eq(int(surface.m3()["details"]["faces"]), 3)
	surface.samples[2]["p"] = Vector3(30, 40, 30)  # грань за регионом высоко — на М4 не влияет
	assert_almost_eq(float(surface.m4()["value"]), 0.0, 0.0001, "М4 — перепад граней внутри")
	var whole := MetricsSurface.new(world, world.get_world_3d().navigation_map, data, config)
	whole.samples = surface.samples
	var all := MetricsIsovists.new(whole, world, data, config)
	assert_eq(all.eyes().size(), 2, "без региона — все глаза")
	assert_eq(int(all.m19()["details"]["cells"]), 3)


func test_buildings_by_footprint_centre() -> void:
	var near := {"id": "near", "enterable": true, "footprint": {"min": [0.0, 0.0], "max": [6.0, 6.0]}, "levels": [{}, {}], "entrances": [{"kind": "door"}]}
	var far := {"id": "far", "enterable": true, "footprint": {"min": [8.0, 0.0], "max": [20.0, 6.0]}, "levels": [{}, {}, {}, {}], "entrances": [{"kind": "door"}]}
	var data := {"buildings": [near, far]}
	var region := MetricsRegion.from_corners(Vector2(0, 0), Vector2(10, 10))
	assert_eq(MetricsData.m5(data, region)["value"], 2.0, "здание, чья середина вне региона, не считается")
	assert_eq(MetricsData.m5(data)["value"], 3.0, "без региона — оба")
	assert_eq(MetricsData.m6(data, region)["details"]["buildings"].keys(), ["near"], "М6 — те же здания")
	assert_eq(MetricsData.m7(data, region)["value"], 1.0, "М7 — те же здания")


func test_without_region_nothing_changes() -> void:
	var whole := MetricsRegion.whole_level()
	assert_true(whole.whole)
	assert_eq(whole.suffix(), "")
	var data := {"placement": {"guards": [_guard("p", "patrol", [[1e6, 0.0, 1e6]])]}}
	assert_same(whole.scope(data), data, "без региона — те же данные")
	var navmesh := NavigationMesh.new()
	navmesh.vertices = PackedVector3Array([Vector3(0, 0, 0), Vector3(10, 1, 0), Vector3(10, 2, 7), Vector3(0, 3, 10)])
	navmesh.add_polygon(PackedInt32Array([0, 1, 2, 3]))
	assert_eq(MetricsNavmesh.polygons(navmesh, whole), MetricsNavmesh.polygons(navmesh), "навмеш без обрезки")
	var rows := MetricsReport.with_corridors([MetricsReport.entry("m1", 9000.0, {})] as Array[Dictionary], {"corridors": []})
	assert_false(rows[0].has("region_rule"), "без региона у строк нет правил региона")
	assert_eq(MetricsReport.write("lvl", rows, _report_dir), OK)
	var plain: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(_report_dir + "lvl_metrics.json"))
	assert_eq(plain.keys(), ["level_id", "metrics"], "полный отчёт — прежний состав")


func test_region_report_has_own_name_and_rules() -> void:
	var region := _parse("-5,-80,10,-40")
	var rows := MetricsRegion.with_rules(MetricsReport.with_corridors([MetricsReport.entry("m16", 16.0, {})] as Array[Dictionary], {"corridors": []}), region)
	assert_eq(rows.size(), MetricsReport.NAMES.size())
	for row in rows:
		assert_ne(String(row.get("region_rule", "")), "", "у %s есть правило региона" % row["id"])
	assert_string_contains(String(rows[10]["region_rule"]), "не ограничивается регионом", "М11 не ограничивается")
	assert_eq(MetricsReport.write("lvl", rows, _report_dir, region), OK)
	assert_true(FileAccess.file_exists(_report_dir + "lvl_metrics_-5_-80_10_-40.json"))
	assert_true(FileAccess.file_exists(_report_dir + "lvl_metrics_-5_-80_10_-40.md"))
	var plain: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(_report_dir + "lvl_metrics_-5_-80_10_-40.json"))
	assert_eq(plain["region"]["rect"], [-5.0, -80.0, 10.0, -40.0])
	var md := FileAccess.get_file_as_string(_report_dir + "lvl_metrics_-5_-80_10_-40.md")
	assert_string_contains(md, "x −5…10, z −80…−40")
	assert_string_contains(md, "| Регион |")
	assert_eq(MetricsReport.write("lvl", rows, _report_dir, _parse("yard")), OK)
	var zone: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(_report_dir + "lvl_metrics_yard.json"))
	assert_eq(zone["region"]["zone"], "yard")


func _parse(value: String) -> MetricsRegion:
	var parsed := MetricsRegion.parse(value, _level_data())
	assert_eq(String(parsed["error"]), "", "«%s» разобран" % value)
	return parsed["region"]


func _level_data() -> Dictionary:
	return {
		"level": {"bounds": {"min": [-100.0, -100.0], "max": [100.0, 100.0]}},
		"outdoor": {"zones": [
			{"id": "yard", "rect": {"min": [-7.5, -65.5], "max": [4.0, -53.5]}},
			{"id": "flat", "rect": {"min": [0.0, 0.0], "max": [0.0, 5.0]}},
		]},
	}


func _surface_data(guards: Array) -> Dictionary:
	return {
		"level": {"bounds": {"min": [0.0, 0.0], "max": [40.0, 40.0]}, "base_y": -1.0, "ground": 0.0},
		"metrics": {"isovist_step": 0.5, "probe_points": 4, "isovist_range": 30.0, "isovist_fov_deg": 360.0},
		"buildings": [], "outdoor": {"blocks": []}, "placement": {"guards": guards},
	}


func _guard(id: String, kind: String, points: Array) -> Dictionary:
	var out := []
	for p: Array in points:
		out.append({"position": p, "wait": 0.0, "facing": [1.0, 0.0]})
	return {"id": id, "archetype": "guard", "kind": kind, "zone": "z", "points": out}
