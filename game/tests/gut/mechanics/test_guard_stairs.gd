extends GutTest
## Охранник поднимается по ступеням и лестницам полигона: тело шагает на любой
## перепад, который связывает навмеш охраны (`TraversalSolver.plan_agent_step_up`). Без этого путь
## навмеша заходил на пандус лестницы test_house.s1 сбоку у его низа, капсула упиралась в боковую
## грань (0,2–0,5 м) и патруль дома стоял у подножия; на ступени террасы (0,25) охрана не поднималась.
##
## Ожидания — по времени мира ядра (`MechanicsRig.wait_world_until`), а не по реальному: под
## параллельной нагрузкой физика отстаёт.

## Патруль дома: из зала (этаж 1, отметка 0) по лестнице s1 на площадку этажа 2 (4,5).
const HOUSE_GUARD := "house_patrol"
## Выше этой отметки охранник — на этаже 2 (пол на 4,5, пандус s1 кончается на нём).
const FLOOR_2_Y := 4.4
## Предел подъёма патруля на этаж 2, с времени мира: ожидание 2 с в зале и ≈ 10 м пути на
## скорости патруля 1,5 м/с — около 9 с; запас вдвое с лишним.
const CLIMB_WORLD_SECONDS := 25.0

## Патруль площади, без ключа: его ведём шумом на террасу.
const STEPS_GUARD := "street_patrol"
## Ступени террасы `terrace_steps` (outdoor.toml): низ (41; 0; 9,6), верх (41; 3,0; 6,0), ширина 2,
## 12 ступеней по 0,25. Другого пути охраны на террасу нет: подъём с запада — цепочка ящиков
## 1,2 → 2,4 → 3,0, её навмеш не связывает (перепады больше `max_linked_rise`), лестниц руками
## охрана не берёт.
const STEPS_MIN := Vector2(40.0, 6.0)
const STEPS_MAX := Vector2(42.0, 9.6)
## Охранник ставится в 1 м перед нижней ступенью, на площадь (отметка 0).
const STEPS_FOOT := Vector3(41.0, 0.0, 10.6)
## Терраса на 3,0: выше этой отметки охранник наверху.
const STEPS_TOP_Y := 2.9
## Допуск «стоит на отметке» и «точка на навмеше», м (навмеш лежит над полом на высоте ячейки).
const FOOT_TOLERANCE := 0.05
const NAVMESH_TOLERANCE := 0.6
## Шум на террасе над ступенями — приманка; повтор раз в LURE_INTERVAL с времени мира, пока
## охранник не поднимется.
const LURE := Vector3(41.0, 3.0, 4.5)
const LURE_RADIUS := 30.0
const LURE_INTERVAL := 0.5
## Предел подъёма по ступеням, с времени мира: реакция на шум и ≈ 6 м пути.
const STEPS_WORLD_SECONDS := 20.0
## Игрок дальше этого от террасы — вне зрения охраны (шум уводит к себе, а не к игроку).
const PLAYER_FAR := 40.0

var session: MissionSession


func before_each() -> void:
	session = await MechanicsRig.boot(get_tree())


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())


## Патруль дома по своему маршруту доходит по лестнице s1 до этажа 2 и не стоит у её подножия.
func test_house_patrol_climbs_stair_s1_on_its_route() -> void:
	var guard := MechanicsRig.guard(session, HOUSE_GUARD)
	assert_lt(guard.global_position.y, 1.0, "охранник начинает в зале, на этаже 1")
	await MechanicsRig.wait_world_until(get_tree(), session,
		func() -> bool: return guard.global_position.y > FLOOR_2_Y, CLIMB_WORLD_SECONDS)
	assert_gt(guard.global_position.y, FLOOR_2_Y,
		"патруль поднялся на этаж 2, а не стоит у лестницы (сейчас %s)" % guard.global_position)


## Охранник поднимается на шум по ступеням террасы (подступёнок 0,25 — `agent_max_climb` навмеша):
## побывал на ступенях на промежуточной высоте и не ловил игрока по дороге.
func test_guard_climbs_outdoor_steps() -> void:
	assert_gt(session.context.player.global_position.distance_to(LURE), PLAYER_FAR, "игрок далеко от террасы")
	var caught := {"any": false}
	for g in session.context.guards:
		g.caught_intruder.connect(func(_by: Guard) -> void: caught["any"] = true)
	var guard := MechanicsRig.guard(session, STEPS_GUARD)
	# Перенос тела без сброса маршрута: мир узнаёт позу из пакета поз следующего кадра, цель даёт шум.
	guard.global_position = STEPS_FOOT
	await SceneHelpers.frames(get_tree(), MechanicsRig.CORE_APPLY_FRAMES)
	_assert_on_ground_and_navmesh(guard)
	var seen := {"on_steps": false, "next_lure": 0.0}
	var lure := func() -> void:
		var now := session.context.world.world_time()
		if now >= float(seen["next_lure"]):
			session.context.world.push(WorldCommands.sized_noise(WorldHost.NOISE_TAKEDOWN, LURE, LURE_RADIUS))
			seen["next_lure"] = now + LURE_INTERVAL
		seen["on_steps"] = bool(seen["on_steps"]) or _on_steps_midway(guard.global_position)
	await MechanicsRig.wait_world_until(get_tree(), session,
		func() -> bool: return guard.global_position.y > STEPS_TOP_Y, STEPS_WORLD_SECONDS, lure)
	assert_gt(guard.global_position.y, STEPS_TOP_Y,
		"охранник поднялся по ступеням террасы (сейчас %s)" % guard.global_position)
	assert_true(seen["on_steps"], "подъём шёл по ступеням terrace_steps, на промежуточной высоте")
	assert_false(caught["any"], "по дороге никто не ловил игрока")


func _assert_on_ground_and_navmesh(guard: Guard) -> void:
	assert_almost_eq(guard.global_position.y, STEPS_FOOT.y, FOOT_TOLERANCE, "охранник стоит на площади")
	var map := session.level.get_world_3d().navigation_map
	var closest := NavigationServer3D.map_get_closest_point(map, guard.global_position)
	assert_lt(closest.distance_to(guard.global_position), NAVMESH_TOLERANCE, "точка у ступеней на навмеше")


## Охранник в следе ступеней террасы выше площади и ниже террасы.
func _on_steps_midway(p: Vector3) -> bool:
	var inside := p.x >= STEPS_MIN.x and p.x <= STEPS_MAX.x and p.z >= STEPS_MIN.y and p.z <= STEPS_MAX.y
	return inside and p.y > FOOT_TOLERANCE and p.y < STEPS_TOP_Y
