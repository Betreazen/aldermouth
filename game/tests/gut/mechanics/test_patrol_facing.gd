extends GutTest
## `facing` точки маршрута на полигоне: охранник подходит лицом по ходу, после остановки
## (`arrive_distance`) поворачивается к `facing` и стоит так на стоянке. Без `facing` — как прежде.

## Патруль крыши и его точка у западной кромки: `facing = [-1, 0]`, стоянка 3 с.
const ROOF_PATROL := "t39_roof_patrol"
const EDGE_POINT := Vector3(49.75, 6.0, -23.0)
const EDGE_FACING := Vector3.LEFT
## Патруль площади: точки без `facing`, стоянки по 2 с, между ними 20 м.
const STREET_PATROL := "street_patrol"
## Потолок ожидания перехода патруля площади к следующей точке, кадров: 20 м и стоянка 2 с.
const STREET_LEG_FRAMES := 60 * 25
const ARRIVE_PATH := "guards.behaviours.guard.arrive_distance"
## Допуск взгляда на стоянке, °.
const FACING_TOLERANCE_DEG := 5.0
## Потолок ожидания подхода к точке, кадров: петля 13 м шагом патруля — меньше 15 с.
const APPROACH_FRAMES := 60 * 20
## Сколько ждать после остановки: поворот на 90° при 300°/с — 0,3 с; запас внутри стоянки 3 с.
const TURN_FRAMES := 45
## Сколько смотреть на стоянку без `facing` с её начала, кадров: вдвое меньше её 2 с.
const STILL_FRAMES := 60
## Запас к `arrive_distance` на шаг кадра, м.
const ARRIVE_SLACK := 0.05

var session: MissionSession


func after_each() -> void:
	session = null
	await SceneHelpers.teardown(get_tree())


func test_roof_patrol_faces_edge_while_waiting() -> void:
	session = await MechanicsRig.boot(get_tree())
	var guard := MechanicsRig.guard(session, ROOF_PATROL)
	var world := session.context.world
	var near := MechanicsRig.tuning(session, ARRIVE_PATH) + ARRIVE_SLACK
	var looks_on_approach: Array[int] = [0]
	var stopped := await SceneHelpers.wait_for(get_tree(), func() -> bool:
		var command := world.agent_command(guard.agent_index())
		var at_point := _flat(guard.global_position - EDGE_POINT).length() <= near
		if command["move_to"] != null and command["look_at"] != null:
			looks_on_approach[0] += 1
		return at_point and command["move_to"] == null, APPROACH_FRAMES)
	assert_true(stopped, "патруль крыши встал у точки у кромки")
	assert_eq(looks_on_approach[0], 0, "на подходе — лицом по ходу")
	await SceneHelpers.frames(get_tree(), TURN_FRAMES)
	var command := world.agent_command(guard.agent_index())
	assert_eq(command["awareness"], WorldHost.AWARENESS_UNAWARE, "охранник спокоен — это патруль")
	assert_eq(command["move_to"], null, "ещё на стоянке")
	var off := rad_to_deg(_flat(-guard.global_basis.z).angle_to(_flat(EDGE_FACING)))
	assert_between(off, -FACING_TOLERANCE_DEG, FACING_TOLERANCE_DEG, "на стоянке лицом на −X: отклонение %.1f°" % off)
	gut.p(": стоит в %s, %.2f м от точки" % [guard.global_position, _flat(guard.global_position - EDGE_POINT).length()])


func test_patrol_without_facing_waits_as_before() -> void:
	session = await MechanicsRig.boot(get_tree())
	var guard := MechanicsRig.guard(session, STREET_PATROL)
	var world := session.context.world
	var agent := guard.agent_index()
	# Окно — с начала новой стоянки: сколько осталось от первой после загрузки, неизвестно.
	var walking := await SceneHelpers.wait_for(get_tree(),
		func() -> bool: return world.agent_command(agent)["move_to"] != null, STREET_LEG_FRAMES)
	assert_true(walking, "патруль пошёл к следующей точке")
	var stopped := await SceneHelpers.wait_for(get_tree(),
		func() -> bool: return world.agent_command(agent)["move_to"] == null, STREET_LEG_FRAMES)
	assert_true(stopped, "патруль встал в следующей точке")
	var yaw := guard.global_rotation.y
	var checked := 0
	for i in STILL_FRAMES:
		var command := world.agent_command(agent)
		if command["move_to"] != null:
			break
		assert_eq(command["look_at"], null, "кадр %d: без facing мозг взгляда не задаёт" % i)
		checked += 1
		await get_tree().physics_frame
	assert_eq(checked, STILL_FRAMES, "всё время проверки — на стоянке")
	assert_almost_eq(guard.global_rotation.y, yaw, 0.0001, "стоит лицом туда, куда смотрел")


static func _flat(v: Vector3) -> Vector2:
	return Vector2(v.x, v.z)
