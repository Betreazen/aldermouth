extends GutTest
## Метрики на маленькой сцене с числами, посчитанными руками (решений механики): площадка
## 20 × 20 м с навмешем, три здания-коробки (оболочки), ящики, навес со стеной до потолка и пост
## охраны. Шаг сетки 1 м.
##
## - Здания A (x 2…6, z 2…6) и B (x 9…13, z 2…6) высотой 5 м, C (x 2…6, z 14…18) — 9 м.
## - М9: крыши одной высоты — A и B, разрыв 3 м у обеих: медиана 3, все разрывы ≤ 3 м, > 12 м — нет.
## - М10: ближайшая опора A и B — друг друга (3 м), C — A (8 м: z 14 − 6), телепорт долетает; М10 = 8.
## - М21: ящик x 15…16, z 15…16 высотой 2 м (выше глаз стоя) — полное укрытие у восьми клеток вокруг;
##   низкий ящик x 10,25…10,75, z 14…15 высотой 1,3 м (между глазами в приседе и стоя) — низкое у
##   четырёх клеток по сторонам; стена x 17…17,4 под навесом (до потолка 2,2 м) — не укрытие.
##   Клеток навмеша 400 − 3·16 − 2 = 350 (под ящиками нет; стена клеток не занимает).
## - М19: пост в (10,5; 0; 12,5) смотрит на юг. Полный изовист — по конусам профиля и пересечению
##   отрезка глаз → голова с коробками, посчитанным здесь независимо от физики. Суженный уровнем
##   (дальность 3,2 м, угол 80°) — руками: см. `test_m19_narrowed_by_level_by_hand`.

const TUNING_DIR := "res://data/tuning"
const SIZE := 20.0
const BOXES := {
	"A": [Vector3(2, 0, 2), Vector3(6, 5, 6)],
	"B": [Vector3(9, 0, 2), Vector3(13, 5, 6)],
	"C": [Vector3(2, 0, 14), Vector3(6, 9, 18)],
}
const CRATE := [Vector3(15, 0, 15), Vector3(16, 2, 16)]
const LOW_CRATE := [Vector3(10.25, 0, 14), Vector3(10.75, 1.3, 15)]
## Навес (потолок 2,2 м) и стена под ним до потолка.
const CANOPY := [Vector3(15, 2.2, 2.25), Vector3(19, 2.4, 5.75)]
const WALL := [Vector3(17, 0, 2.25), Vector3(17.4, 2.2, 5.75)]
const POST := Vector3(10.5, 0, 12.5)

var _config: GameConfig
var _viewport: SubViewport
var _world: Node3D
var _map: RID
var _data: Dictionary
var _surface: MetricsSurface


func before_all() -> void:
	_config = GameConfig.load_from(TUNING_DIR)
	_data = _scene_data()
	_viewport = SubViewport.new()
	_viewport.own_world_3d = true
	_viewport.render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child(_viewport)
	_world = Node3D.new()
	_viewport.add_child(_world)
	LevelGeometry.add_box(_world, "Ground", Vector3(0, -1, 0), Vector3(SIZE, 0, SIZE), _world)
	var shell := Node3D.new()
	shell.name = LevelShells.SHELL_GROUP
	_world.add_child(shell)
	for id: String in BOXES:
		LevelGeometry.add_box(shell, id, BOXES[id][0], BOXES[id][1], _world)
	LevelGeometry.add_box(_world, "Crate", CRATE[0], CRATE[1], _world)
	LevelGeometry.add_box(_world, "LowCrate", LOW_CRATE[0], LOW_CRATE[1], _world)
	LevelGeometry.add_box(_world, "Canopy", CANOPY[0], CANOPY[1], _world)
	LevelGeometry.add_box(_world, "Wall", WALL[0], WALL[1], _world)
	var region := NavigationRegion3D.new()
	var navmesh := NavigationMesh.new()
	navmesh.vertices = PackedVector3Array([Vector3(0, 0, 0), Vector3(SIZE, 0, 0), Vector3(SIZE, 0, SIZE), Vector3(0, 0, SIZE)])
	navmesh.add_polygon(PackedInt32Array([0, 1, 2, 3]))
	region.navigation_mesh = navmesh
	_world.add_child(region)
	_map = _world.get_world_3d().navigation_map
	for i in 60:
		await get_tree().physics_frame
		if not NavigationServer3D.map_get_path(_map, POST, POST + Vector3.RIGHT, false).is_empty():
			break
	_surface = MetricsSurface.new(_world, _map, _data, _config)
	_surface.scan()


func after_all() -> void:
	_viewport.free()


func test_m9_and_m10_roofs() -> void:
	var roofs := MetricsRoofs.new(_surface, _world, _data, _config)
	assert_eq(roofs.roofs.size(), 3, "три крыши (ящик ниже улицы + 2,5 м)")
	var m9 := roofs.m9()
	assert_almost_eq(float(m9["value"]), 3.0, 0.001, "М9: медиана разрыва A↔B")
	assert_almost_eq(float(m9["details"]["near_share"]), 1.0, 0.001, "все разрывы ≤ 3 м")
	assert_almost_eq(float(m9["details"]["far_share"]), 0.0, 0.001, "разрывов > 12 м нет")
	var m10 := roofs.m10()
	assert_almost_eq(float(m10["value"]), 8.0, 0.001, "М10: шаг C → A")
	assert_eq(int(m10["details"]["unsupported"]), 0, "у каждой крыши есть опора по телепорту")


func test_m21_cover_around_crates() -> void:
	var m21 := _surface.m21()
	assert_almost_eq(float(m21["value"]), 8.0 / 350.0, 0.0001, "М21: восемь клеток у высокого ящика из 350")
	assert_almost_eq(float(m21["details"]["low_share"]), 4.0 / 350.0, 0.0001, "низкое — четыре клетки у низкого ящика")
	assert_eq(_surface.cover_at(Vector3(10.5, 0, 13.5)), 1, "у низкого ящика — низкое укрытие")
	assert_eq(_surface.cover_at(Vector3(14.5, 0, 15.5)), 2, "у высокого ящика — полное")


## Стена под навесом доходит до потолка: луч на высоте глаз стоя в неё упирается, но укрытием она не
## считается (по старому правилу «ниже края виса» она была бы полным укрытием: высота 2,2 м).
func test_wall_up_to_ceiling_is_not_cover() -> void:
	var eye: float = _config.value("player.body.stand_eye_height")
	var p := Vector3(16.5, 0, 3.5)
	var query := PhysicsRayQueryParameters3D.create(p + Vector3.UP * eye, p + Vector3.UP * eye + Vector3.RIGHT, PhysicsLayers.WORLD)
	var hit := _world.get_world_3d().direct_space_state.intersect_ray(query)
	assert_false(hit.is_empty(), "луч упирается в стену")
	assert_true(_surface.is_full_height(hit, p), "стена до потолка")
	assert_eq(_surface.cover_at(p), 0, "не укрытие")
	assert_eq(_surface.cover_at(Vector3(17.5, 0, 4.5)), 0, "и с другой стороны")


## М19, суженный уровнем (правило: `isovist_range` и `isovist_fov_deg` только сужают конусы). Дальность
## 3,2 м, угол 80° (±40° от взгляда на юг) — клетки со смещением (dx, dz) от поста, dz ≥ 0:
## dz = 0 — только сама клетка поста; dz = 1 — dx = 0; dz = 2 — dx = −1, 0, 1 (|dx| ≤ 2·tg 40° ≈ 1,68),
## но (0, 2) — под низким ящиком; dz = 3 — dx = −1, 0, 1 (3² + 1² ≤ 3,2²). Стоя видно 1 + 1 + 2 + 3 = 7.
## Присед: голова (10,5; 15,5) за низким ящиком (луч с 1,62 к 1,05 входит в него у z ≈ 14,1) — 6.
func test_m19_narrowed_by_level_by_hand() -> void:
	var data := _data.duplicate(true)
	data["metrics"]["isovist_range"] = 3.2
	data["metrics"]["isovist_fov_deg"] = 80.0
	var isovists := MetricsIsovists.new(_surface, _world, data, _config)
	isovists.cast()
	var m19 := isovists.m19()
	assert_almost_eq(float(m19["value"]), 7.0 / 350.0, 0.0001, "стоя: 7 клеток из 350")
	assert_almost_eq(float(m19["details"]["crouched"]), 6.0 / 350.0, 0.0001, "присед: 6 — одну закрыл низкий ящик")


func test_m19_matches_cone_and_segment_count() -> void:
	var isovists := MetricsIsovists.new(_surface, _world, _data, _config)
	isovists.cast()
	var eye_h: float = _config.value("player.body.stand_eye_height")
	var vision := MetricsData.vision_of(_config, "guard")
	var eye := POST + Vector3.UP * eye_h
	var visible := 0
	var cells := 0
	for i in int(SIZE):
		for j in int(SIZE):
			var floor_point := Vector3(i + 0.5, 0, j + 0.5)
			if _inside_any(floor_point):
				continue
			cells += 1
			if _in_cones(eye, floor_point, vision) and not _blocked(eye, floor_point + Vector3.UP * eye_h):
				visible += 1
	assert_eq(cells, 350)
	assert_gt(visible, 0, "пост что-то видит")
	assert_almost_eq(float(isovists.m19()["value"]), float(visible) / cells, 0.0001, "М19 стоя: %d из %d" % [visible, cells])
	assert_almost_eq(float(isovists.m19()["details"]["posts_only"]), float(visible) / cells, 0.0001, "патрулей нет — посты то же")


## Данные сцены: только поля, которые читают метрики.
func _scene_data() -> Dictionary:
	var blocks: Array = []
	for id: String in BOXES:
		var hi: Vector3 = BOXES[id][1]
		blocks.append({"max": [hi.x, hi.y, hi.z]})
	return {
		"level": {"bounds": {"min": [0.0, 0.0], "max": [SIZE, SIZE]}, "base_y": -1.0, "ground": 0.0, "start": {"position": [POST.x, 0.0, POST.z]}},
		"metrics": {
			"isovist_step": 1.0, "isovist_range": 30.0, "isovist_fov_deg": 360.0, "probe_points": 4, "corridors": [],
			"params": {"above_street": 2.5, "same_height": 2.0, "roof_gap_near": 3.0, "roof_gap_far": 12.0, "cover_reach": 1.0, "ambush_height": [2.0, 4.0], "ambush_reach": 2.0},
			"checks": {"navmesh_distance": 0.75, "blink_aim_steps": 8},
		},
		"buildings": [],
		"outdoor": {"blocks": blocks},
		"placement": {"guards": [{"id": "post", "archetype": "guard", "kind": "post", "zone": "z", "points": [{"position": [POST.x, 0.0, POST.z], "wait": 0.0, "facing": [0.0, 1.0]}]}]},
	}


func _boxes() -> Array[AABB]:
	var out: Array[AABB] = []
	for id: String in BOXES:
		out.append(AABB(BOXES[id][0], BOXES[id][1] - BOXES[id][0]))
	for box: Array in [CRATE, LOW_CRATE, CANOPY, WALL]:
		out.append(AABB(box[0], box[1] - box[0]))
	return out


func _inside_any(p: Vector3) -> bool:
	for box in _boxes():
		if box.has_point(p + Vector3.UP * 0.01):
			return true
	return false


func _blocked(from: Vector3, to: Vector3) -> bool:
	for box in _boxes():
		if box.intersects_segment(from, to) != null:
			return true
	return false


## Конусы профиля «guard» (ближний, дальний, широкая периферия), взгляд поста — на юг (+z).
func _in_cones(eye: Vector3, target: Vector3, vision: Dictionary) -> bool:
	var flat := Vector2(target.x - eye.x, target.z - eye.z)
	var angle := rad_to_deg(Vector2(0, 1).angle_to(flat)) if not flat.is_zero_approx() else 0.0
	for cone: Array in [["near_range", "near_half_angle_deg"], ["far_range", "far_half_angle_deg"], ["wide_range", "wide_half_angle_deg"]]:
		if flat.length() <= float(vision[cone[0]]) and absf(angle) <= float(vision[cone[1]]):
			return true
	return false


## М22 при навмеше над полом (собранный уровень печёт его на ~0,5 м выше пола): точки патруля
## опускаются на пол, иначе лучи укрытия идут на 0,5 м выше глаз и низкий ящик 1,2 м не засчитывается.
## Патруль x 2 ↔ 18 по z = 10, шаг 1 м — 32 точки по кругу; ящик x 9…11, z 10,7…11,2 высотой 1,2 в
## 0,7 м от линии. Лучи укрытия (1 м) достают его из x ∈ [8,3; 11,7] — точки 9, 10, 11 туда и обратно.
## Открытые участки — по 13 точек подряд (12…18…12 и 8…2…8): М22 = 13 м. Без опускания — весь круг, 32.
func test_m22_counts_low_crate_beside_raised_navmesh() -> void:
	var surface := await _raised_patrol_surface(0.5)
	var path := surface.patrol_samples(_data_with_patrol()["placement"]["guards"][0])
	assert_almost_eq(path[0].y, 0.0, 0.001, "точка патруля — на полу, а не на навмеше")
	assert_eq(surface.cover_at(path[9]), 1, "у ящика 1,2 м — низкое укрытие")
	var m22 := surface.m22()
	assert_almost_eq(float(m22["value"]), 13.0, 0.001, "М22: открытые участки по 13 м")
	assert_false((m22["details"] as Dictionary).has("floor_misses"), "под каждой точкой нашёлся пол")


## Навмеш выше пола больше допуска `navmesh_distance` (0,75 м): пола под точками не найти — точки
## остаются на навмеше, а М22 говорит об этом в подробностях и примечании, а не молчит.
func test_m22_reports_points_without_floor() -> void:
	var surface := await _raised_patrol_surface(1.0)
	var m22 := surface.m22()
	assert_eq(int(m22["details"].get("floor_misses", 0)), 32, "все 32 точки круга без пола")
	assert_string_contains(String(m22["details"].get("note", "")), "без пола")


## Сцена М22: пол, низкий ящик 1,2 м у линии патруля, навмеш на `lift` над полом; поверхность метрик
## с этим патрулём.
func _raised_patrol_surface(lift: float) -> MetricsSurface:
	var viewport := SubViewport.new()
	viewport.own_world_3d = true
	viewport.render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child_autofree(viewport)
	var world := Node3D.new()
	viewport.add_child(world)
	LevelGeometry.add_box(world, "Ground", Vector3(0, -1, 0), Vector3(SIZE, 0, SIZE), world)
	LevelGeometry.add_box(world, "LowCrate", Vector3(9, 0, 10.7), Vector3(11, 1.2, 11.2), world)
	var region := NavigationRegion3D.new()
	var navmesh := NavigationMesh.new()
	navmesh.vertices = PackedVector3Array([Vector3(0, lift, 0), Vector3(SIZE, lift, 0), Vector3(SIZE, lift, SIZE), Vector3(0, lift, SIZE)])
	navmesh.add_polygon(PackedInt32Array([0, 1, 2, 3]))
	region.navigation_mesh = navmesh
	world.add_child(region)
	assert_true(await SceneHelpers.wait_navigation(get_tree(), world), "навмеш в карте")
	return MetricsSurface.new(world, world.get_world_3d().navigation_map, _data_with_patrol(), _config)


func _data_with_patrol() -> Dictionary:
	var data := _scene_data()
	data["placement"] = {"guards": [{"id": "street", "archetype": "guard", "kind": "patrol", "zone": "z", "points": [
		{"position": [2.0, 0.0, 10.0], "wait": 0.0}, {"position": [18.0, 0.0, 10.0], "wait": 0.0},
	]}]}
	return data
