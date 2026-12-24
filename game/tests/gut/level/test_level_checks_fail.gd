extends GutTest
## Тест на тест: каждая проверка уровня 1–10 и проверка точек замера падает на
## специально испорченной копии полигона. Копии — в `user://`, поставляемые данные не трогаются.
## Проверки, которым хватает данных, идут против собранного мира полигона; «дверь в проёме» — против
## сборки испорченной копии в памяти.

const ID := "test_polygon"
const SHIPPED := "res://data/levels/test_polygon"
var _copies := TestDirs.path("levels/")

var _shipped: LevelCheckWorld


func before_all() -> void:
	_shipped = LevelCheckWorld.load_data(ID, SHIPPED)
	var opened := await _shipped.open(self, LevelCheckWorld.built_world(ID))
	assert_true(opened, "собранный полигон поднят")


func after_all() -> void:
	_shipped.close()


func test_1_fails_on_unknown_field() -> void:
	var dir := _copy("unknown_field")
	_edit(dir, "outdoor.toml", "# Улица полигона", "bogus = 1\n# Улица полигона")
	_assert_fails(LevelChecks.data_loads(dir, _shipped.config), 1, "bogus")
	var clean := _copy("clean_copy")
	assert_eq(LevelChecks.data_loads(clean, _shipped.config).size(), 0, "чистая копия проходит")


func test_2_fails_on_changed_input() -> void:
	var dir := _copy("stale")
	assert_eq(LevelChecks.build_is_fresh(_against_shipped(dir)).size(), 0, "чистая копия — сборка свежая")
	_edit(dir, "routes.toml", "# Пути игрока", "# Изменённые пути игрока")
	_assert_fails(LevelChecks.build_is_fresh(_against_shipped(dir)), 2, "сборка устарела")


func test_3_fails_on_floor_and_light_in_interior() -> void:
	var dir := _copy("interior_floor")
	_edit(dir, "buildings/test_house.toml", "level = 1\nfloor_y = 0.0\nrect = { min = [12.0, -32.0], max = [18.0, -18.0] }", "level = 1\nfloor_y = 0.6\nrect = { min = [12.0, -32.0], max = [18.0, -18.0] }")
	_assert_fails(LevelChecks.interior_contract(_against_shipped(dir)), 3, "test_house.parlor")
	var lit := _copy("interior_light")
	var scene := (load("res://levels/test_polygon/interiors/test_house.tscn") as PackedScene).instantiate()
	var lamp := OmniLight3D.new()
	scene.add_child(lamp)
	lamp.owner = scene
	var packed := PackedScene.new()
	packed.pack(scene)
	scene.free()
	var bad := _copies + "lit_house.tscn"
	assert_eq(ResourceSaver.save(packed, bad), OK, "испорченный интерьер сохранён")
	_edit(lit, "buildings/test_house.toml", "res://levels/test_polygon/interiors/test_house.tscn", bad)
	_assert_fails(LevelChecks.interior_contract(_against_shipped(lit)), 3, "Light3D")


func test_4_fails_on_point_in_the_air() -> void:
	var dir := _copy("point_in_air")
	_edit(dir, "placement.toml", "position = [-20.0, 0.0, -21.0]", "position = [-20.0, 3.0, -21.0]")
	_assert_fails(LevelChecks.points_on_navmesh(_against_shipped(dir)), 4, "yard_post")


func test_5_fails_on_patrol_behind_foreign_lock() -> void:
	var dir := _copy("foreign_lock")
	# Точка патруля дома — в кабинете за дверью с ключом цели, а у охранника ключ гостиной.
	_edit(dir, "placement.toml", "{ position = [15.0, 0.0, -28.0], wait = 3.0", "{ position = [15.0, 4.5, -28.0], wait = 3.0")
	_assert_fails(LevelChecks.patrols_connected(_against_shipped(dir)), 5, "house_patrol")


func test_6_fails_on_door_in_solid_wall() -> void:
	var dir := _copy("door_in_wall")
	_edit(dir, "buildings/test_house.toml", "id = \"test_house.d1\"\nbase = [6.0, 0.0, -18.0]", "id = \"test_house.d1\"\nbase = [9.5, 0.0, -18.0]")
	var w := LevelCheckWorld.load_data(ID, dir)
	assert_false(w.data.is_empty(), "испорченная копия читается")
	var world: Node3D = await LevelCheckWorld.build_in_memory(w.data, w.config, self)
	assert_true(await w.open(self, world), "сборка копии поднята")
	_assert_fails(LevelChecks.doors_in_openings(w), 6, "test_house.d1")
	w.close()


func test_7_fails_on_entrance_without_way_in() -> void:
	var dir := _copy("no_dormer_route")
	_edit(dir, "routes.toml", "steps = [{ kind = \"blink\", to = [29.0, 3.85, -29.75] }]", "steps = [{ kind = \"walk\", to = [29.0, 0.0, -33.0] }]")
	_assert_fails(LevelRouteChecks.entrances_reachable(_against_shipped(dir)), 7, "test_kiosk.v2")


func test_8_fails_on_route_to_wrong_height() -> void:
	var dir := _copy("wrong_route")
	_edit(dir, "routes.toml", "to = [-27.25, 2.0, 22.75]", "to = [-27.25, 3.0, 22.75]")
	_assert_fails(LevelRouteChecks.routes_pass(_against_shipped(dir)), 8, "crate_high")


func test_9_fails_on_refuge_with_one_way_in() -> void:
	var dir := _copy("one_way_refuge")
	_edit(dir, "placement.toml", "entrances = [\"test_house.v6\"]", "entrances = []")
	_assert_fails(LevelRouteChecks.refuges_sound(_against_shipped(dir)), 9, "study_refuge")


func test_10_fails_on_navmesh_in_water() -> void:
	var dir := _copy("puddle")
	_edit(dir, "outdoor.toml", "[[water]]\nid = \"canal\"", "[[water]]\nid = \"puddle\"\nrect = { min = [0.0, 10.0], max = [4.0, 14.0] }\nsurface_y = 0.1\ndepth = 0.5\nexits = [[0.0, 0.1, 12.0]]\n\n[[water]]\nid = \"canal\"")
	_assert_fails(LevelChecks.navmesh_avoids_openings(_against_shipped(dir)), 10, "puddle")


func test_perf_point_fails_inside_wall() -> void:
	var dir := _copy("perf_in_wall")
	# Точка «улица» — внутри западной стены дома (x 0…0,5).
	_edit(dir, "metrics.toml", "position = [5.0, 0.0, 20.0]", "position = [0.25, 0.0, -25.0]")
	_assert_fails(LevelChecks.perf_points_clear(_against_shipped(dir)), 11, "street")


func _copy(name: String) -> String:
	var dir := _copies + name
	_remove(dir)
	LevelCheckWorld.copy_dir(SHIPPED, dir)
	return dir


func _edit(dir: String, file: String, what: String, with: String) -> void:
	assert_true(LevelCheckWorld.edit(dir.path_join(file), what, with), "в %s есть «%s»" % [file, what.left(40)])


## Данные копии против собранного мира полигона.
func _against_shipped(dir: String) -> LevelCheckWorld:
	var w := LevelCheckWorld.load_data(ID, dir)
	assert_false(w.data.is_empty(), "испорченная копия %s читается" % dir)
	w.share_world(_shipped)
	return w


## Проверка `check` нашла порчу, и в одном из сообщений есть `expected` (id испорченного места).
func _assert_fails(problems: Array[String], check: int, expected: String) -> void:
	assert_gt(problems.size(), 0, "проверка %d нашла порчу" % check)
	var named := problems.any(func(p: String) -> bool: return p.contains(expected))
	assert_true(named, "проверка %d называет «%s»: %s" % [check, expected, problems])


func _remove(dir: String) -> void:
	if not DirAccess.dir_exists_absolute(dir):
		return
	for name in DirAccess.get_files_at(dir):
		DirAccess.remove_absolute(dir.path_join(name))
	for sub in DirAccess.get_directories_at(dir):
		_remove(dir.path_join(sub))
	DirAccess.remove_absolute(dir)
