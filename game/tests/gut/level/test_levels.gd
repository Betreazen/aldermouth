extends GutTest
## Проверки уровня 1–10, точки замера и полнота отчёта метрик по каждой
## папке `data/levels/*/`. Проверка 1 — у всех уровней;
## 2–10 — у уровней с собранной сценой (`levels/<id>/generated/`). Гавань пока без сцены — только 1.

const LEVELS_DIR := "res://data/levels/"

var _built: Array[LevelCheckWorld] = []
## Уровни с собранной сценой, мир которых не поднялся (данные не читаются или нет навигации).
var _broken: Array[String] = []


func before_all() -> void:
	for id in DirAccess.get_directories_at(LEVELS_DIR):
		var world := LevelCheckWorld.built_world(id)
		if world == null:
			continue
		var w := LevelCheckWorld.load_data(id, LEVELS_DIR + id)
		if w.data.is_empty():
			world.free()
			_broken.append("%s: данные не читаются" % id)
			continue
		if not await w.open(self, world):
			w.close()
			_broken.append("%s: карта навигации не поднялась" % id)
			continue
		_built.append(w)


func after_all() -> void:
	for w in _built:
		w.close()


func test_1_every_level_loads() -> void:
	var config := GameConfig.load_from(LevelCheckWorld.TUNING_DIR)
	var ids := DirAccess.get_directories_at(LEVELS_DIR)
	assert_gt(ids.size(), 0, "есть уровни")
	for id in ids:
		_assert_clean(LevelChecks.data_loads(LEVELS_DIR + id, config), "уровень %s: проверка 1" % id)


## Проверки 5–9 не должны проходить впустую: у полигона есть двери, охрана, входы и пути.
func test_every_built_level_opens() -> void:
	assert_eq(_broken.size(), 0, "собранные уровни поднимаются: %s" % [_broken])


func test_polygon_is_built_and_checked() -> void:
	var found := _built.filter(func(w: LevelCheckWorld) -> bool: return w.level_id == "test_polygon")
	assert_eq(found.size(), 1, "полигон собран и поднят")
	if found.is_empty():
		return
	var w: LevelCheckWorld = found[0]
	assert_gt(w.doors().size(), 0, "в собранном полигоне есть двери")
	assert_gt(w.ladders().size(), 0, "есть лестницы руками")
	assert_gt(((w.data["placement"] as Dictionary)["guards"] as Array).size(), 0, "есть охрана")
	assert_gt(((w.data["placement"] as Dictionary)["refuges"] as Array).size(), 0, "есть укрытие")
	assert_gt(((w.data["routes"] as Dictionary)["routes"] as Array).size(), 0, "есть пути игрока")
	var entrances := 0
	for b: Dictionary in w.data["buildings"]:
		entrances += (b["entrances"] as Array).size()
	assert_gt(entrances, 0, "есть входы зданий (проверка 7)")
	assert_gt(LevelChecks.forbidden_boxes(w).size(), 0, "есть запретные для навмеша объёмы (проверка 10)")


func test_2_build_is_fresh() -> void:
	for w in _built:
		_assert_clean(LevelChecks.build_is_fresh(w), "уровень %s: проверка 2" % w.level_id)


func test_3_interior_contract() -> void:
	for w in _built:
		_assert_clean(LevelChecks.interior_contract(w), "уровень %s: проверка 3" % w.level_id)


func test_4_points_on_navmesh() -> void:
	for w in _built:
		_assert_clean(LevelChecks.points_on_navmesh(w), "уровень %s: проверка 4" % w.level_id)


func test_5_patrols_connected() -> void:
	for w in _built:
		_assert_clean(LevelChecks.patrols_connected(w), "уровень %s: проверка 5" % w.level_id)


func test_6_doors_in_openings() -> void:
	for w in _built:
		_assert_clean(LevelChecks.doors_in_openings(w), "уровень %s: проверка 6" % w.level_id)


func test_7_entrances_reachable() -> void:
	for w in _built:
		_assert_clean(LevelRouteChecks.entrances_reachable(w), "уровень %s: проверка 7" % w.level_id)


func test_8_routes_pass() -> void:
	for w in _built:
		_assert_clean(LevelRouteChecks.routes_pass(w), "уровень %s: проверка 8" % w.level_id)


func test_9_refuges_sound() -> void:
	for w in _built:
		_assert_clean(LevelRouteChecks.refuges_sound(w), "уровень %s: проверка 9" % w.level_id)


func test_10_navmesh_avoids_openings() -> void:
	for w in _built:
		_assert_clean(LevelChecks.navmesh_avoids_openings(w), "уровень %s: проверка 10" % w.level_id)


## Точки замера кадра: у собранного уровня с точками камера и тело не в геометрии.
func test_perf_points_clear() -> void:
	for w in _built:
		_assert_clean(LevelChecks.perf_points_clear(w), "уровень %s: точки замера" % w.level_id)
	var polygon := _built.filter(func(w: LevelCheckWorld) -> bool: return w.level_id == "test_polygon")
	if not polygon.is_empty():
		var points: Array = ((polygon[0] as LevelCheckWorld).data["metrics"] as Dictionary)["perf_points"]
		assert_gt(points.size(), 0, "у полигона есть точки замера")


## Скрипт метрик по каждому собранному уровню: отчёт полон, числа в своих пределах.
## Коридоры тест не проверяет: метрика вне коридора — повод посмотреть, а не ошибка.
func test_metrics_report_is_complete() -> void:
	for w in _built:
		var navmesh := LevelBuilder.navigation_region(w.world).navigation_mesh
		var rows := LevelMetrics.compute(w.data, w.config, w.world, w.map, navmesh)
		var by_id := {}
		for row in rows:
			by_id[row["id"]] = row
		for i in range(1, 25):
			assert_true(by_id.has("m%d" % i), "уровень %s: есть М%d" % [w.level_id, i])
		for id: String in MetricsReport.NOT_COMPUTED:
			assert_true(is_nan(float(by_id[id]["value"])), "%s: М11 и М12 не считаются" % w.level_id)
		for id: String in ["m2", "m3", "m17", "m19", "m21", "m24"]:
			var share := float(by_id[id]["value"])
			assert_true(share >= 0.0 and share <= 1.0, "%s: %s — доля в [0, 1], сейчас %s" % [w.level_id, id, share])
		assert_gt(float(by_id["m1"]["value"]), 0.0, "%s: М1 — навмеш не пуст" % w.level_id)
		var guards: Array = (w.data["placement"] as Dictionary)["guards"]
		assert_eq(int(by_id["m13"]["value"]), guards.size(), "%s: М13 — число охраны" % w.level_id)
		assert_gt(float(by_id["m4"]["value"]), 0.0, "%s: М4 — есть перепад высот" % w.level_id)


func _assert_clean(problems: Array[String], what: String) -> void:
	assert_eq(problems.size(), 0, "%s:\n  %s" % [what, "\n  ".join(problems)])
