extends GutTest
## Телепорт, забирание и пути по стендам полигона (перенос `run_tests.gd`). Стенды — из данных
## `test_polygon`: сарай с крышей 6,0 (`test_shed`) и ящик 1,2 у него, ящики трёх типов подъёма,
## низкий потолок 1,3.

const LEVEL_DIR := "res://data/levels/test_polygon"
const TUNING_DIR := "res://data/tuning"
const STAND_EYE_HEIGHT_PATH := "player.body.stand_eye_height"
const BLINK_MAX_RISE_PATH := "abilities.blink.max_rise"
const BLINK_MAX_RANGE_PATH := "abilities.blink.max_range"
const LEDGE_INSET_PATH := "abilities.ledge.inset"
## Крыша сарая 6,0; восточная грань x = −6, северная z = −32.
const SHED_ROOF := 6.0
const SHED_EAST_AIM := Vector3(-6.0, 5.3, -29.0)
## Уступ 2,2 (не выше max_rise): северная грань z = 22; x = −21 — восточнее бордюр-стенда.
const HANG_LEDGE_EDGE := Vector3(-21.0, 2.2, 22.0)
## Ящик 1,2 у сарая: верх.
const SHED_CRATE_TOP := Vector3(-4.75, 1.2, -29.0)
## Под низким потолком (1,3) — только присед.
const UNDER_LOW_CEILING := Vector3(-10.5, 0.0, 23.0)
## Перед ящиками 1,2 / 1,6 / 2,0, лицом на север.
const CRATE_FEET: Array[Vector3] = [Vector3(-35.25, 0.0, 24.5), Vector3(-31.25, 0.0, 24.5), Vector3(-27.25, 0.0, 24.5)]
const CRATE_HEIGHTS: Array[float] = [1.2, 1.6, 2.0]
## Цепочка подъёма на террасу: ступни перед ящиком 1,2, на нём, на ящике 2,4; высоты верхов.
const CLIMB_FEET: Array[Vector3] = [Vector3(33.4, 0.0, 2.75), Vector3(34.45, 1.2, 2.75), Vector3(35.45, 2.4, 2.75)]
const CLIMB_HEIGHTS: Array[float] = [1.2, 2.4, 3.0]
## Патрули с маршрутом: у них есть навигация.
const PATROLS: Array[String] = ["street_patrol", "house_patrol"]

var session: MissionSession


func before_each() -> void:
	session = await MechanicsRig.boot(get_tree())


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())


## телепорт поднимает ступни не выше `blink.max_rise` (5 м) над стартом. На крышу 6 м с земли —
## вис на краю; с ящика 1,2 та же крыша в пределе — встаёт.
func test_blink_lands_on_low_roof() -> void:
	var max_rise := MechanicsRig.tuning(session, BLINK_MAX_RISE_PATH)
	var from_ground := MechanicsRig.plan_blink(session, Vector3(-2.0, 0.0, -29.0), SHED_EAST_AIM)
	assert_not_null(from_ground, "с земли к крыше 6 м телепорт возможен")
	if from_ground != null:
		assert_eq(from_ground.outcome, TraversalSolver.OUTCOME_HANG, "с земли — вис")
		assert_true(from_ground.feet.y <= max_rise + 1e-3, "ступни не выше %.1f м: %.2f" % [max_rise, from_ground.feet.y])
		assert_true(from_ground.ledge != null and absf(from_ground.ledge.edge.y - SHED_ROOF) < 0.05, "край на высоте крыши")
	var from_crate := MechanicsRig.plan_blink(session, SHED_CRATE_TOP, SHED_EAST_AIM)
	assert_not_null(from_crate, "с ящика 1,2 м телепорт на крышу возможен")
	if from_crate != null:
		assert_eq(from_crate.outcome, TraversalSolver.OUTCOME_STAND, "встаёт на крышу")
		assert_almost_eq(from_crate.feet.y, SHED_ROOF, 0.05, "ступни на высоте крыши")


## Край уступа (не выше max_rise) в пределах дальности, а место на нём — за ней: от глаз до края
## `max_range − inset / 2`, встать нужно ещё на `inset` дальше. Дальности не хватает — вис.
func test_blink_hangs_on_far_ledge() -> void:
	var max_range := MechanicsRig.tuning(session, BLINK_MAX_RANGE_PATH)
	var inset := MechanicsRig.tuning(session, LEDGE_INSET_PATH)
	var eye_height := MechanicsRig.tuning(session, STAND_EYE_HEIGHT_PATH)
	assert_lte(HANG_LEDGE_EDGE.y, MechanicsRig.tuning(session, BLINK_MAX_RISE_PATH), "край не выше предела подъёма")
	var reach := max_range - inset * 0.5
	var flat := sqrt(reach * reach - pow(HANG_LEDGE_EDGE.y - eye_height, 2.0))
	var feet := Vector3(HANG_LEDGE_EDGE.x, 0.0, HANG_LEDGE_EDGE.z - flat)
	var plan := MechanicsRig.plan_blink(session, feet, HANG_LEDGE_EDGE)
	assert_not_null(plan, "телепорт к дальнему уступу возможен")
	if plan != null:
		assert_eq(plan.outcome, TraversalSolver.OUTCOME_HANG, "дальности не хватает — вис")
		assert_true(plan.ledge != null and absf(plan.ledge.edge.y - HANG_LEDGE_EDGE.y) < 0.05, "край уступа на его высоте")


func test_mantle_onto_crate() -> void:
	var player := session.context.player
	var ledge := session.context.traversal.find_mantle(player, CRATE_FEET[0], Vector3.FORWARD, 0.0, player.exclusions())
	assert_not_null(ledge, "на ящик можно забраться")
	if ledge != null:
		assert_almost_eq(ledge.top_feet.y, CRATE_HEIGHTS[0], 0.05, "встаёт на верх ящика")


func test_camera_is_interpolated_and_decoupled() -> void:
	assert_eq(ProjectSettings.get_setting("physics/common/physics_interpolation"), true, "интерполяция физики включена")
	var camera := session.context.player.camera.view_camera()
	assert_true(camera.top_level, "камера показа — top_level")
	assert_eq(camera.physics_interpolation_mode, Node.PHYSICS_INTERPOLATION_MODE_OFF, "у камеры показа своя интерполяция")
	var player := session.context.player
	var eye := player.camera.eye_position()
	var flat_offset := Vector2(eye.x - player.global_position.x, eye.z - player.global_position.z)
	assert_true(flat_offset.length() < 1e-3, "глаза для геймплея над ступнями (без покачивания)")


func test_blink_into_sky_does_not_launch() -> void:
	var spawn := session.level.player_spawn.global_position
	var player := session.context.player
	var eye := spawn + Vector3(0.0, MechanicsRig.tuning(session, STAND_EYE_HEIGHT_PATH), 0.0)
	for aim: Vector3 in [Vector3.UP, Vector3(0.0, 0.7, -0.7).normalized()]:
		var plan := session.context.traversal.plan_blink(player, spawn, eye, aim, player.exclusions())
		var ok := plan == null or plan.feet.y <= spawn.y + 1.0 + 1e-3
		assert_true(ok, "прицел %s не уносит в небо: %s" % [aim, "нет плана" if plan == null else str(plan.feet)])


func test_level_routes_are_traversable() -> void:
	var traversal := session.context.traversal
	var player := session.context.player
	var skip := player.exclusions()
	assert_true(traversal.body_fits(player, UNDER_LOW_CEILING, true, skip), "под низкий потолок можно пролезть в приседе")
	assert_false(traversal.body_fits(player, UNDER_LOW_CEILING, false, skip), "в полный рост не пройти")
	# Цепочка на террасу: каждый следующий край — с приподнятой точки (ступни на предыдущем ящике).
	for i in CLIMB_FEET.size():
		var ledge := traversal.find_mantle(player, CLIMB_FEET[i], Vector3.RIGHT, 0.0, skip)
		assert_true(ledge != null and absf(ledge.top_feet.y - CLIMB_HEIGHTS[i]) < 0.05, "ступень %d к террасе проходима" % i)
	var checks: Dictionary = (LevelData.load(LEVEL_DIR, GameConfig.load_from(TUNING_DIR)).to_dictionary()["metrics"] as Dictionary)["checks"]
	var tolerance := float(checks["navmesh_distance"])
	for id in PATROLS:
		var guard := MechanicsRig.guard(session, id)
		var route := guard.patrol_route.points()
		var map := guard.get_world_3d().navigation_map
		var path := NavigationServer3D.map_get_path(map, route[0].global_position, route[1].global_position, true)
		var end := path[path.size() - 1] if not path.is_empty() else Vector3.INF
		assert_lte(end.distance_to(route[1].global_position), tolerance, "у %s путь доходит до второй точки маршрута" % id)
