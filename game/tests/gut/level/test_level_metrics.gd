extends GutTest
## Счёт скрипта метрик на малых данных: медиана и перцентиль, связные области сетки
## с этажами, площадь навмеша и доля выше улицы, длина и окно патруля, «смотрит в спину»,
## сравнение с коридором.

const TUNING_DIR := "res://data/tuning"
## Эталон `test_report_without_region_matches_golden` — посчитан на main до ключа `--region`.
const GOLDEN_M1 := 137.5
const GOLDEN_M2 := 0.065454545
const GOLDEN_MD_SHA256 := "72c400b2a5bfa2e60e8ceabc1dc77aa9ea53501edc3bedd958409d9cf9f9527d"


func test_median_and_percentile() -> void:
	var values: Array[float] = [4.0, 1.0, 3.0, 2.0]
	assert_almost_eq(MetricsMath.median(values), 2.5, 0.0001)
	assert_almost_eq(MetricsMath.percentile(values, 0.0), 1.0, 0.0001)
	assert_almost_eq(MetricsMath.percentile(values, 1.0), 4.0, 0.0001)
	var empty: Array[float] = []
	assert_true(is_nan(MetricsMath.median(empty)), "пустой список — NAN")


func test_components_keep_storeys_apart() -> void:
	# Две клетки рядом на двух этажах (0 и 3 м) и отдельная клетка через пропуск.
	var columns := {
		Vector2i(0, 0): [0.0, 3.0],
		Vector2i(1, 0): [0.2, 3.0],
		Vector2i(3, 0): [0.0],
	}
	var areas := MetricsMath.components(columns, 0.5)
	assert_eq(areas.size(), 3, "пол, этаж над ним и отдельная клетка")
	var sizes := areas.map(func(a: Array) -> int: return a.size())
	sizes.sort()
	assert_eq(sizes, [1, 2, 2])


func test_navmesh_area_and_share_above_street() -> void:
	var navmesh := NavigationMesh.new()
	# Квадрат 10 × 10 на земле и квадрат 2 × 2 на 4 м.
	navmesh.vertices = PackedVector3Array([
		Vector3(0, 0, 0), Vector3(10, 0, 0), Vector3(10, 0, 10), Vector3(0, 0, 10),
		Vector3(0, 4, 0), Vector3(2, 4, 0), Vector3(2, 4, 2), Vector3(0, 4, 2),
	])
	navmesh.add_polygon(PackedInt32Array([0, 1, 2, 3]))
	navmesh.add_polygon(PackedInt32Array([4, 5, 6, 7]))
	var polys := MetricsNavmesh.polygons(navmesh)
	assert_almost_eq(float(MetricsNavmesh.m1(polys)["value"]), 104.0, 0.001, "М1 — площадь")
	var data := {"level": {"ground": 0.0}, "metrics": {"params": {"above_street": 2.5}}}
	assert_almost_eq(float(MetricsNavmesh.m2(polys, data)["value"]), 4.0 / 104.0, 0.0001, "М2 — доля выше улицы")


## М18 руками: патруль 0 → 6 м по x и обратно, ожидание по 2 с, скорость патруля v.
## М16 считается как в разборе оригиналов: ломаная по точкам маршрута в порядке данных, без отрезка от
## последней точки к первой. Полный круг (сколько охранник проходит за цикл) — в подробностях `loop`.
func test_m16_is_open_route_length_like_reference() -> void:
	var line := _patrol([{"position": [0.0, 0.0, 0.0], "wait": 2.0}, {"position": [16.0, 0.0, 0.0], "wait": 2.0}])
	var square := _patrol([
		{"position": [0.0, 0.0, 0.0], "wait": 0.0}, {"position": [4.0, 0.0, 0.0], "wait": 0.0},
		{"position": [4.0, 0.0, 4.0], "wait": 0.0}, {"position": [0.0, 0.0, 4.0], "wait": 0.0},
	])
	assert_almost_eq(MetricsData.route_length(line), 16.0, 0.0001, "две точки — одна сторона, как у оригиналов")
	assert_almost_eq(MetricsData.route_length(square), 12.0, 0.0001, "квадрат 4 м по трём сторонам, без замыкания")
	var report := MetricsData.m16({"placement": {"guards": [line]}})
	assert_almost_eq(float(report["value"]), 16.0, 0.0001, "медиана М16 — длина маршрута, а не круга")
	assert_almost_eq(float(report["details"]["loops"]["p"]), 32.0, 0.01, "полный круг — в подробностях")


## Точка подхода в 1 м за началом: спина к ней на ходу туда (6/v) и на стоянке в конце лицом по ходу
## (2 с) — окно 6/v + 2. Если в конце охранник смотрит назад, на подход, окно — только ход 6/v.
func test_patrol_window_by_hand() -> void:
	var config := GameConfig.load_from(TUNING_DIR)
	var speed := MetricsData.patrol_speed(config, "guard")
	var patrol := _patrol([{"position": [0.0, 0.0, 0.0], "wait": 2.0}, {"position": [6.0, 0.0, 0.0], "wait": 2.0}])
	assert_almost_eq(MetricsData.loop_length(patrol), 12.0, 0.0001, "две точки — туда и обратно")
	var with_entrance := _patrol_data(patrol, true)
	assert_almost_eq(float(MetricsData.m18(with_entrance, config)["value"]), 6.0 / speed + 2.0, 0.001, "с точкой подхода")
	var no_entrance := _patrol_data(patrol, false)
	assert_almost_eq(float(MetricsData.m18(no_entrance, config)["value"]), 6.0 / speed + 2.0, 0.001, "без точки: ход от начала и стоянка лицом от него")
	var looking_back := _patrol([{"position": [0.0, 0.0, 0.0], "wait": 2.0}, {"position": [6.0, 0.0, 0.0], "wait": 2.0, "facing": [-1.0, 0.0]}])
	assert_almost_eq(float(MetricsData.m18(_patrol_data(looking_back, true), config)["value"]), 6.0 / speed, 0.001, "в конце смотрит на подход")
	# Без точки подхода другой отрезок (6 → 0, стоянка в начале лицом от конца) даёт 6/v + 2.
	assert_almost_eq(float(MetricsData.m18(_patrol_data(looking_back, false), config)["value"]), 6.0 / speed + 2.0, 0.001)
	var bare := _patrol([{"position": [0.0, 0.0, 0.0], "wait": 0.0}, {"position": [6.0, 0.0, 0.0], "wait": 0.0}])
	assert_almost_eq(float(MetricsData.m18(_patrol_data(bare, false), config)["value"]), 12.0 / speed * 0.5, 0.001, "две точки без стоянок — половина круга")


## М18 и М19 — по профилю самого агента (у `noble` широкая периферия 70° на 10 м, у `guard` —
## 75° на 15 м). Стоянки по 10 с лицом на восток в (0,0,0) и на запад в (1,0,0), ход 1 м; вход — в
## 5 м от начала под 72° к востоку. Охранник видит его со стоянки в начале (72° ≤ 75°), знатный — нет.
## Охранник: вне зрения 2-я половина хода туда, стоянка в конце, ход обратно — 0,5/v + 10 + 1/v.
## Знатный: весь круг — 20 + 2/v.
func test_window_and_cones_follow_the_agent_profile() -> void:
	var config := GameConfig.load_from(TUNING_DIR)
	var a := Vector3(cos(deg_to_rad(72.0)), 0.0, sin(deg_to_rad(72.0))) * 5.0
	var points := [
		{"position": [0.0, 0.0, 0.0], "wait": 10.0, "facing": [1.0, 0.0]},
		{"position": [1.0, 0.0, 0.0], "wait": 10.0, "facing": [-1.0, 0.0]},
	]
	var windows := {}
	for archetype: String in ["guard", "noble"]:
		var patrol := {"id": archetype, "archetype": archetype, "kind": "patrol", "zone": "z", "points": points}
		var data := {"placement": {"guards": [patrol]}, "buildings": [{"entrances": [{"base": [a.x, 0.0, a.z]}]}], "metrics": {"isovist_step": 0.5}}
		windows[archetype] = float(MetricsData.m18(data, config)["value"])
	var v_guard := MetricsData.patrol_speed(config, "guard")
	var v_noble := MetricsData.patrol_speed(config, "noble")
	assert_almost_eq(float(windows["guard"]), 0.5 / v_guard + 10.0 + 1.0 / v_guard, 0.001, "охранник видит вход со стоянки в начале")
	assert_almost_eq(float(windows["noble"]), 20.0 + 2.0 / v_noble, 0.001, "знатный — нет: весь круг вне зрения")
	# Изовист: точка под 72° в 9 м — в широкой периферии охранника, но не знатного (70°, 10 м);
	# под 60° в 12 м — у охранника да (15 м), у знатного нет (10 м).
	var metrics := {"isovist_range": 30.0, "isovist_fov_deg": 360.0}
	var guard_cones := MetricsIsovists.cones_of(config, metrics, "guard")
	var noble_cones := MetricsIsovists.cones_of(config, metrics, "noble")
	var look := Vector3(0, 0, 1)
	for probe: Array in [[72.0, 9.0], [60.0, 12.0]]:
		var angle := deg_to_rad(float(probe[0]))
		var target := Vector3(sin(angle), 0.0, cos(angle)) * float(probe[1])
		assert_true(MetricsIsovists.in_cones(Vector3.ZERO, look, target, guard_cones), "охранник видит %s° на %s м" % probe)
		assert_false(MetricsIsovists.in_cones(Vector3.ZERO, look, target, noble_cones), "знатный не видит %s° на %s м" % probe)


## М10 с крышей без опоры: коридор не пройден, даже если наибольший шаг остальных в нём.
func test_unsupported_roof_fails_the_corridor() -> void:
	var m10 := MetricsReport.entry("m10", 5.0, {"unsupported": 1, MetricsReport.CORRIDOR_FAIL: "крыш без опоры телепорта: 1"})
	var metrics := {"corridors": [{"metric": "m10", "min": 0.0, "max": 9.0}]}
	var rows := MetricsReport.with_corridors([m10] as Array[Dictionary], metrics)
	assert_eq(rows[9]["in_corridor"], false, "провал коридора")
	var fine := MetricsReport.with_corridors([MetricsReport.entry("m10", 5.0, {"unsupported": 0})] as Array[Dictionary], metrics)
	assert_eq(fine[9]["in_corridor"], true, "без провала — по значению")


func test_back_watching() -> void:
	var config := GameConfig.load_from(TUNING_DIR)
	# A смотрит на север и видит B в 5 м впереди; B смотрит тоже на север — A у него за спиной.
	var a := {"id": "a", "archetype": "guard", "kind": "post", "zone": "z", "points": [{"position": [0.0, 0.0, 0.0], "wait": 0.0, "facing": [0.0, -1.0]}]}
	var b := {"id": "b", "archetype": "guard", "kind": "post", "zone": "z", "points": [{"position": [0.0, 0.0, -5.0], "wait": 0.0, "facing": [0.0, -1.0]}]}
	assert_true(MetricsData.watches_back(a, b, config), "A смотрит B в спину")
	assert_false(MetricsData.watches_back(b, a, config), "B стоит к A спиной")
	var posts := {"placement": {"guards": [a, b]}}
	assert_eq(int(MetricsData.m23(posts, config)["value"]), 1, "М23 — один смотрит в спину")


## М22: замкнутый круг, длина — по точкам: открытый участок через начало круга склеивается.
func test_longest_open_run_wraps_the_loop() -> void:
	var path: Array[Vector3] = [Vector3(0, 0, 0), Vector3(1, 0, 0), Vector3(3, 0, 0), Vector3(4, 0, 0)]
	var covered: Array[bool] = [false, true, false, false]
	# Открыты 2 → 3 (1 м), 3 → 0 (4 м), 0 → 1 (1 м): 6 м подряд через начало.
	assert_almost_eq(MetricsSurface.longest_open_run(path, covered), 6.0, 0.0001)


func test_metric_names_are_m1_to_m24() -> void:
	var ids: Array = MetricsReport.NAMES.keys()
	assert_eq(ids.size(), 24, "М1–М24 (М25 — кадры, frame_probe)")
	for i in range(1, 25):
		assert_true(ids.has("m%d" % i), "есть М%d" % i)


func test_corridor_verdicts() -> void:
	var entries: Array[Dictionary] = [MetricsReport.entry("m1", 9000.0, {}), MetricsReport.entry("m2", 0.3, {})]
	var metrics := {"corridors": [{"metric": "m1", "min": 8000.0, "max": 9500.0}, {"metric": "m2", "min": 0.45, "max": 0.55}]}
	var rows := MetricsReport.with_corridors(entries, metrics)
	assert_eq(rows.size(), MetricsReport.NAMES.size(), "строка на каждую метрику М1–М24")
	assert_eq(rows[0]["in_corridor"], true, "М1 в коридоре")
	assert_eq(rows[1]["in_corridor"], false, "М2 вне коридора")
	assert_null(rows[2]["in_corridor"], "у М3 коридора нет")
	var md := MetricsReport.markdown("x", rows)
	assert_string_contains(md, "| М2 | Доля площади выше улицы | 0.3 доля | 0.45–0.55 | **нет** |")


func _patrol(points: Array) -> Dictionary:
	return {"id": "p", "archetype": "guard", "kind": "patrol", "zone": "z", "points": points}


## Данные для М18: вход здания в 1 м за началом патруля (точка подхода) или без зданий.
func _patrol_data(patrol: Dictionary, with_entrance: bool) -> Dictionary:
	var buildings: Array = []
	if with_entrance:
		buildings.append({"entrances": [{"base": [-1.0, 0.0, 0.0]}]})
	return {"placement": {"guards": [patrol]}, "buildings": buildings, "metrics": {"isovist_step": 0.5}}


## Отчёт без региона — эталон, посчитанный кодом main до ключа `--region`: М1, М2 и таблица
## `markdown` на малом навмеше (квадрат на земле, треугольник на 4 м, косой пятиугольник).
func test_report_without_region_matches_golden() -> void:
	var navmesh := NavigationMesh.new()
	navmesh.vertices = PackedVector3Array([
		Vector3(0, 0, 0), Vector3(10, 0, 0), Vector3(10, 0, 10), Vector3(0, 0, 10),
		Vector3(0, 4, 0), Vector3(6, 4, 0), Vector3(0, 4, 3),
		Vector3(20, 0, 0), Vector3(24, 1, 0), Vector3(26, 2, 3), Vector3(23, 3, 6), Vector3(19, 1, 4),
	])
	navmesh.add_polygon(PackedInt32Array([0, 1, 2, 3]))
	navmesh.add_polygon(PackedInt32Array([4, 5, 6]))
	navmesh.add_polygon(PackedInt32Array([7, 8, 9, 10, 11]))
	var polys := MetricsNavmesh.polygons(navmesh)
	var data := {"level": {"ground": 0.0}, "metrics": {"params": {"above_street": 2.5}}}
	var entries: Array[Dictionary] = [MetricsNavmesh.m1(polys), MetricsNavmesh.m2(polys, data)]
	var metrics := {"corridors": [{"metric": "m1", "min": 100.0, "max": 200.0}, {"metric": "m2", "min": 0.1, "max": 0.5}]}
	var md := MetricsReport.markdown("golden", MetricsReport.with_corridors(entries, metrics))
	assert_almost_eq(float(entries[0]["value"]), GOLDEN_M1, 0.000001, "М1 — эталон main")
	assert_almost_eq(float(entries[1]["value"]), GOLDEN_M2, 0.000000001, "М2 — эталон main")
	assert_string_contains(md, "| М1 | Проходимая для охраны площадь | 137.5 м² | 100.0–200.0 | да |")
	assert_string_contains(md, "| М2 | Доля площади выше улицы | 0.07 доля | 0.1–0.5 | **нет** |")
	assert_eq(md.sha256_text(), GOLDEN_MD_SHA256, "таблица отчёта целиком — эталон main")
