extends GutTest
## Двери в мире ядра на полигоне: двери уровня
## зарегистрированы в мире, открывает дверь команда охранника, закрывает ядро через
## `world.toml [doors] auto_close_after` после конца удержания; запертую без ключа команда не
## открывает; охранник с ключом сам проходит запертую дверь по навигации. Створка закрытой двери
## перекрывает лучи зрения и слуха охраны — то же правило, что у уха игрока; открытая — нет.

const AUTO_CLOSE_PATH := "world.doors.auto_close_after"
const HOLD_RADIUS_PATH := "world.doors.hold_radius"
## Дверь киоска: без замка; к ней не подходит ни патруль (площадь, z = 2), ни пост, ни цель на
## террасе, игрок появляется в 50 м от неё.
const KIOSK_DOOR := "test_kiosk.d1"
## Запертая ключом k_parlor дверь зала в гостиную.
const LOCKED_DOOR := "test_house.d2"
## Пост во дворе: стоит на месте, без ключа — им открываем дверь киоска издалека.
const POST_GUARD := "yard_post"
## Патруль площади, без ключа.
const PLAIN_GUARD := "street_patrol"
## Патруль дома с ключом k_parlor.
const KEY_GUARD := "house_patrol"
## Порог «прошёл дверь» d2 по X: дверь стоит в плоскости x = 12, гостиная — восточнее.
const PAST_DOOR_X := 12.5
## Насколько близко к точке маршрута в гостиной охранник должен подойти, м: дистанция «точка
## достигнута» профиля (`arrive_distance` 0,5) с запасом.
const ROUTE_REACH := 1.0
## Предел похода охранника по маршруту в гостиную, с времени мира: зал (ждёт 2 с) → лестница s1 →
## площадка этажа 2 (ждёт 2 с) → вниз → дверь d2 → гостиная, ≈ 50 м на 1,5 м/с — около 40 с.
const WALK_WORLD_SECONDS := 60.0
## Запас ко времени ядра и предел ожидания закрытия (реальное время) в долях auto_close_after.
const CLOSE_MARGIN := 1.0
const CLOSE_TIMEOUT_FACTOR := 4.0
## Игрок у открытой двери: в 2 м перед проёмом (ближе 4 м держит).
const PLAYER_NEAR := 2.0
## Допуск к раннему закрытию по времени мира: кадр физики при 60 Гц, с.
const TICK_SLACK := 1.0 / 60.0
## Луч сквозь проём: от и до, м перед и за створкой, на высоте над полом.
const RAY_REACH := 0.6
const RAY_HEIGHT := 1.0

var session: MissionSession


func before_each() -> void:
	session = await MechanicsRig.boot(get_tree())


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())


func test_level_doors_are_registered_closed_or_locked() -> void:
	var doors := session.level.doors()
	assert_gt(doors.size(), 0, "на полигоне есть двери")
	for door in doors:
		var expected := WorldHost.DOOR_LOCKED if not door.key.is_empty() else WorldHost.DOOR_CLOSED
		assert_eq(session.context.world.door_status(door.content_id), expected, door.content_id)
		assert_false(door.is_open(), "%s закрыта со сборки" % door.content_id)


## Дверь, которую никто не держит, закрывается через auto_close_after по времени мира ядра.
func test_guard_command_opens_door_and_core_closes_it() -> void:
	var door := _door(KIOSK_DOOR)
	_assert_nobody_near(door)
	var started := session.context.world.world_time()
	_open_by(POST_GUARD, door)
	await wait_physics_frames(MechanicsRig.CORE_APPLY_FRAMES)
	assert_true(door.is_open(), "команда охранника открыла дверь")
	assert_eq(session.context.world.door_status(KIOSK_DOOR), WorldHost.DOOR_OPEN)
	await wait_until(func() -> bool: return not door.is_open(), _close_timeout())
	assert_false(door.is_open(), "ядро закрыло дверь")
	assert_gte(session.context.world.world_time() - started, _auto_close() - TICK_SLACK,
		"не раньше auto_close_after по времени мира")
	assert_eq(session.context.world.door_status(KIOSK_DOOR), WorldHost.DOOR_CLOSED)


## игрок в 2 м держит открытую дверь сколько угодно; отошёл — дверь закрылась через
## auto_close_after после ухода.
func test_player_near_holds_door_until_he_leaves() -> void:
	var door := _door(KIOSK_DOOR)
	var front := door.global_basis.z
	await MechanicsRig.settle_at(get_tree(), session, door.opening_center() + front * PLAYER_NEAR)
	_open_by(POST_GUARD, door)
	await _wait_world_seconds(_auto_close() + CLOSE_MARGIN)
	assert_true(door.is_open(), "игрок рядом — дверь открыта дольше auto_close_after")
	# Время ухода — до переноса игрока: нижняя граница, закрытие заведомо не раньше left + срок.
	var left := session.context.world.world_time()
	await MechanicsRig.settle_at(get_tree(), session, session.level.player_spawn.global_position)
	await wait_until(func() -> bool: return not door.is_open(), _close_timeout())
	assert_false(door.is_open(), "игрок ушёл — дверь закрылась")
	assert_gte(session.context.world.world_time() - left, _auto_close() - TICK_SLACK,
		"закрылась не раньше auto_close_after после ухода")


func test_locked_door_does_not_open_for_guard_without_key() -> void:
	var door := _door(LOCKED_DOOR)
	_open_by(PLAIN_GUARD, door)
	await wait_physics_frames(MechanicsRig.CORE_APPLY_FRAMES)
	assert_engine_error("без ключа")
	assert_false(door.is_open(), "запертая дверь закрыта")
	assert_eq(session.context.world.door_status(LOCKED_DOOR), WorldHost.DOOR_LOCKED)


func test_key_holder_opens_locked_door() -> void:
	var door := _door(LOCKED_DOOR)
	_open_by(KEY_GUARD, door)
	await wait_physics_frames(MechanicsRig.CORE_APPLY_FRAMES)
	assert_true(door.is_open(), "охранник с ключом открыл запертую дверь")
	assert_true(door.is_locked(), "замок остаётся закрытым: закрывшись, дверь снова заперта")


## Живой охранник с ключом идёт своим маршрутом: из зала по лестнице s1 на этаж 2, обратно и в
## гостиную. Путь по навигации проходит запертую дверь d2, на связи двери он просит ядро открыть её
## и доходит до точки маршрута за ней, не застревая ни у лестницы, ни у створки.
func test_key_holder_walks_through_locked_door() -> void:
	var door := _door(LOCKED_DOOR)
	var guard := MechanicsRig.guard(session, KEY_GUARD)
	var goal := _route_point_past_door(guard)
	assert_lt(guard.global_position.x, PAST_DOOR_X, "охранник начинает в зале, перед дверью")
	var seen := {"opened": false}
	await MechanicsRig.wait_world_until(get_tree(), session,
		func() -> bool: return guard.global_position.distance_to(goal) <= ROUTE_REACH, WALK_WORLD_SECONDS,
		func() -> void: seen["opened"] = bool(seen["opened"]) or door.is_open())
	var opened: bool = seen["opened"]
	assert_true(opened, "дверь открывалась перед охранником")
	assert_gt(guard.global_position.x, PAST_DOOR_X, "охранник прошёл дверь")
	assert_lte(guard.global_position.distance_to(goal), ROUTE_REACH,
		"дошёл до точки маршрута в гостиной (сейчас %s)" % guard.global_position)


## Створка закрытой двери — на слоях зрения и слуха охраны, вышедшей из проёма — луч проходит.
## `PhysicsLayers.VISION` и `HEARING` — один и тот же бит `WORLD`, поэтому проверка слуха повторяет
## проверку зрения намеренно: если маски когда-нибудь разойдутся, тест покажет, какая из них
## перестала видеть створку.
func test_closed_door_blocks_vision_and_hearing_rays() -> void:
	var door := _door(KIOSK_DOOR)
	assert_ne(door.collision_layer & PhysicsLayers.VISION, 0, "створка на слое зрения")
	assert_ne(door.collision_layer & PhysicsLayers.HEARING, 0, "створка на слое слуха")
	assert_true(_ray_blocked(door, PhysicsLayers.VISION), "закрытая дверь перекрывает зрение")
	assert_true(_ray_blocked(door, PhysicsLayers.HEARING), "закрытая дверь глушит слух")
	_open_by(POST_GUARD, door)
	# коллизия следует за углом створки — ждём, пока створка выйдет из проёма.
	await wait_until(func() -> bool: return not door.leaf_blocks(), _close_timeout())
	await wait_physics_frames(2)
	assert_false(_ray_blocked(door, PhysicsLayers.VISION), "сквозь открытую дверь видно")
	assert_false(_ray_blocked(door, PhysicsLayers.HEARING), "сквозь открытую дверь слышно")


func _door(id: String) -> Door:
	for door in session.level.doors():
		if door.content_id == id:
			return door
	fail_test("двери %s нет на полигоне" % id)
	return null


func _open_by(guard_id: String, door: Door) -> void:
	var guard := MechanicsRig.guard(session, guard_id)
	assert_true(session.context.world.push(WorldCommands.open_door(guard.agent_index(), door.content_id)),
		"команда принята")


func _auto_close() -> float:
	return float(session.context.config.value(AUTO_CLOSE_PATH))


## Предел реального ожидания закрытия: под нагрузкой время мира идёт медленнее реального.
func _close_timeout() -> float:
	return _auto_close() * CLOSE_TIMEOUT_FACTOR


## Ждёт `seconds` времени мира ядра (не реального).
func _wait_world_seconds(seconds: float) -> void:
	await MechanicsRig.wait_world_until(get_tree(), session, func() -> bool: return false, seconds)


func _ray_blocked(door: Door, mask: int) -> bool:
	var center := door.opening_center() + Vector3.UP * RAY_HEIGHT
	var facing := door.global_basis.z
	var query := PhysicsRayQueryParameters3D.create(center - facing * RAY_REACH, center + facing * RAY_REACH, mask)
	return not door.get_world_3d().direct_space_state.intersect_ray(query).is_empty()


## Ни охранник, ни игрок не держат дверь открытой: иначе ядро её не закроет.
func _assert_nobody_near(door: Door) -> void:
	var radius := float(session.context.config.value(HOLD_RADIUS_PATH))
	var center := door.opening_center()
	assert_gt(session.context.player.global_position.distance_to(center), radius, "игрок далеко от двери")
	for guard in session.context.guards:
		assert_gt(guard.global_position.distance_to(center), radius, "%s далеко от двери" % guard.content_key())


## Точка маршрута охранника за дверью d2 — в гостиной, восточнее плоскости двери (placement.toml).
func _route_point_past_door(guard: Guard) -> Vector3:
	if guard.patrol_route == null:
		fail_test("у охранника %s нет маршрута" % guard.content_key())
		return guard.global_position
	for point in guard.patrol_route.points():
		if point.global_position.x > PAST_DOOR_X:
			return point.global_position
	fail_test("у маршрута %s нет точки за дверью %s" % [guard.content_key(), LOCKED_DOOR])
	return guard.global_position
