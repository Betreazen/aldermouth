extends GutTest
## Охранник и навигация уровня на дверях полигона: агент получает радиус и рост из
## `guards.toml [navigation]`, ключ на поясе — слой навигации; без ключа путь через запертую дверь не
## строится; связь двери (`link_reached`) открывает дверь командой ядру.

const AGENT_RADIUS_PATH := "guards.navigation.agent_radius"
const AGENT_HEIGHT_PATH := "guards.navigation.agent_height"
const AGENT_MAX_CLIMB_PATH := "guards.navigation.agent_max_climb"
## Стена обзора полигона: гребень 0,5 м на высоте 3,0 (`outdoor.toml`).
const SIGHT_WALL := "sight_wall"
const LEVEL_DIR := "res://data/levels/test_polygon"
const TUNING_DIR := "res://data/tuning"
## Охранник с ключом гостиной (k_parlor) и охранник без ключа.
const KEY_GUARD := "house_patrol"
const KEY := "k_parlor"
const PLAIN_GUARD := "yard_post"
## Запертая ключом k_parlor дверь между залом и гостиной; точки по обе стороны.
const LOCKED_DOOR := "test_house_d2"
const HALL := Vector3(4.0, 0.0, -21.0)
const PARLOR := Vector3(15.0, 0.0, -28.0)

var session: MissionSession


func before_each() -> void:
	session = await MechanicsRig.boot(get_tree())


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())


func test_agent_takes_radius_and_height_from_tuning() -> void:
	for id: String in [KEY_GUARD, PLAIN_GUARD]:
		var agent := _agent(MechanicsRig.guard(session, id))
		assert_almost_eq(agent.radius, MechanicsRig.tuning(session, AGENT_RADIUS_PATH), 1e-6, "%s: радиус" % id)
		assert_almost_eq(agent.height, MechanicsRig.tuning(session, AGENT_HEIGHT_PATH), 1e-6, "%s: рост" % id)


func test_key_on_belt_adds_its_navigation_layer() -> void:
	var data := LevelData.load(LEVEL_DIR, GameConfig.load_from(TUNING_DIR)).to_dictionary()
	var key_bit := LevelDataMath.key_layer(data, KEY)
	assert_gt(key_bit, LevelDataMath.GENERAL_LAYER, "у ключа свой бит")
	assert_eq(_agent(MechanicsRig.guard(session, KEY_GUARD)).navigation_layers, LevelDataMath.GENERAL_LAYER | key_bit, "с ключом — общий слой и слой ключа")
	assert_eq(_agent(MechanicsRig.guard(session, PLAIN_GUARD)).navigation_layers, LevelDataMath.GENERAL_LAYER, "без ключа — только общий слой")


func test_guard_without_key_does_not_path_through_locked_door() -> void:
	var map := session.level.get_world_3d().navigation_map
	var tolerance := _navmesh_tolerance()
	var plain := _agent(MechanicsRig.guard(session, PLAIN_GUARD)).navigation_layers
	var keyed := _agent(MechanicsRig.guard(session, KEY_GUARD)).navigation_layers
	var without := NavigationServer3D.map_get_path(map, HALL, PARLOR, true, plain)
	var with_key := NavigationServer3D.map_get_path(map, HALL, PARLOR, true, keyed)
	assert_true(without.is_empty() or without[without.size() - 1].distance_to(PARLOR) > tolerance, "без ключа в гостиную пути нет")
	assert_false(with_key.is_empty(), "с ключом путь есть")
	if not with_key.is_empty():
		assert_lte(with_key[with_key.size() - 1].distance_to(PARLOR), tolerance, "с ключом путь доходит до гостиной")


## флага «по верху ходить» нет, но охрана за героем по гребню стены не идёт — гребень
## `sight_wall` (0,5 м, верх 3,0) уже узкого навмеша после эрозии на `agent_radius` и выше
## `agent_max_climb`: навмеша на нём нет, путь охранника к точке гребня на него не выводит.
func test_no_navmesh_on_sight_wall_crest() -> void:
	var map := session.level.get_world_3d().navigation_map
	var tolerance := _navmesh_tolerance()
	var crest := _block_top_center(SIGHT_WALL)
	var nearest := NavigationServer3D.map_get_closest_point(map, crest)
	assert_true(nearest.distance_to(crest) > tolerance, "ближайший навмеш не на гребне: %s" % nearest)
	assert_lt(nearest.y, crest.y - MechanicsRig.tuning(session, AGENT_MAX_CLIMB_PATH), "он ниже гребня")
	var layers := _agent(MechanicsRig.guard(session, PLAIN_GUARD)).navigation_layers
	var post := MechanicsRig.guard(session, PLAIN_GUARD).global_position
	var path := NavigationServer3D.map_get_path(map, post, crest, true, layers)
	assert_false(path.is_empty(), "путь к гребню строится до ближайшей точки снизу")
	for point in path:
		assert_lt(point.y, crest.y - 1.0, "путь не поднимается на стену: %s" % point)


## Связь двери → команда охранника → ядро открывает дверь → событие → створка: дверь открыта
## не сразу, а через такт мира.
func test_link_reached_opens_the_door() -> void:
	var door := session.level.find_child(LOCKED_DOOR, true, false) as Door
	assert_not_null(door, "дверь %s есть в мире" % LOCKED_DOOR)
	if door == null:
		return
	assert_false(door.is_open(), "дверь закрыта со сборки")
	var link := door.get_node(^"Link") as NavigationLink3D
	_agent(MechanicsRig.guard(session, KEY_GUARD)).link_reached.emit({"owner": link})
	assert_false(door.is_open(), "решает ядро: до такта дверь закрыта")
	await wait_physics_frames(MechanicsRig.CORE_APPLY_FRAMES)
	assert_true(door.is_open(), "охранник с ключом на связи двери открыл её командой")


func _agent(guard: Guard) -> NavigationAgent3D:
	return guard.get_node(^"%Agent") as NavigationAgent3D


## Середина верха уличного блока `id` из данных полигона.
func _block_top_center(id: String) -> Vector3:
	var data := LevelData.load(LEVEL_DIR, GameConfig.load_from(TUNING_DIR)).to_dictionary()
	for block: Dictionary in (data["outdoor"] as Dictionary)["blocks"]:
		if block["id"] == id:
			var lo := LevelDataMath.point(block["min"])
			var hi := LevelDataMath.point(block["max"])
			return Vector3((lo.x + hi.x) * 0.5, hi.y, (lo.z + hi.z) * 0.5)
	fail_test("нет блока %s в данных полигона" % id)
	return Vector3.ZERO


func _navmesh_tolerance() -> float:
	var data := LevelData.load(LEVEL_DIR, GameConfig.load_from(TUNING_DIR)).to_dictionary()
	return float(((data["metrics"] as Dictionary)["checks"] as Dictionary)["navmesh_distance"])
