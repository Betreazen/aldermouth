extends GutTest
## Створка двери без уровня: ход за `open_time` с постоянной скоростью,
## разворот из текущего угла, коллизия по углу — створка в проёме (ближе `blocking_angle` к закрытой)
## перекрывает луч, на середине хода — нет.

const DOOR_SCENE := preload("res://features/world/door.tscn")
const OPEN_TIME := 0.5
const BLOCKING_DEG := 20.0
## Тактов физики закрытия перед разворотом и допуск по времени хода, такты.
const CLOSE_TICKS := 9
const TICK_SLACK := 2.0
## Луч сквозь проём на высоте 1 м, по 0,6 м по обе стороны плоскости двери.
const RAY_HEIGHT := 1.0
const RAY_REACH := 0.6

var door: Door


func before_each() -> void:
	door = DOOR_SCENE.instantiate() as Door
	add_child_autofree(door)
	door.global_position = Vector3(500.0, 0.0, 500.0)
	door.size = Vector2(1.0, 2.0)
	door.open_time = OPEN_TIME
	door.blocking_angle = deg_to_rad(BLOCKING_DEG)
	await wait_physics_frames(2)


## На середине хода створка не в проёме: коллизии нет; у закрытой и в начале открытия — есть.
func test_leaf_collision_follows_angle() -> void:
	assert_true(door.leaf_blocks(), "закрытая в проёме")
	assert_true(_ray_blocked(), "закрытая перекрывает луч")
	door.swing_to(true, WorldHost.SWING_FRONT)
	await wait_physics_frames(1)
	assert_true(door.leaf_blocks(), "в начале открытия створка ещё в проёме")
	await _wait_angle_beyond(deg_to_rad(45.0))
	await wait_physics_frames(2)
	assert_false(door.leaf_blocks(), "на середине хода — не в проёме")
	assert_false(_ray_blocked(), "на середине хода луч проходит")
	await _wait_still()
	door.swing_to(false, WorldHost.SWING_FRONT)
	await _wait_still()
	await wait_physics_frames(2)
	assert_almost_eq(door.leaf_angle(), 0.0, 1e-4, "закрылась")
	assert_true(door.leaf_blocks() and _ray_blocked(), "закрытая снова перекрывает луч")


## повторное F разворачивает створку из текущего угла; обратный ход занимает столько, сколько
## створка прошла (скорость постоянна), а не полное `open_time`.
func test_reverse_takes_time_in_proportion_to_angle() -> void:
	door.swing_to(true, WorldHost.SWING_BACK)
	await _wait_still()
	var full := absf(door.leaf_angle())
	door.swing_to(false, WorldHost.SWING_BACK)
	for i in CLOSE_TICKS:
		await get_tree().physics_frame
	var travelled := full - absf(door.leaf_angle())
	assert_gt(travelled, 0.0, "створка пошла закрываться")
	door.swing_to(true, WorldHost.SWING_BACK)
	var ticks := await _wait_still()
	var full_ticks := OPEN_TIME * Engine.physics_ticks_per_second
	assert_almost_eq(float(ticks), full_ticks * travelled / full, TICK_SLACK, "разворот — за пройденную долю хода")
	assert_lt(float(ticks), full_ticks * 0.5, "не полное open_time")
	assert_gt(door.leaf_angle(), 0.0, "назад — положительный угол")


## Ждёт, пока створка отойдёт от закрытой дальше `angle`.
func _wait_angle_beyond(angle: float) -> void:
	for i in 240:
		if absf(door.leaf_angle()) > angle:
			return
		await get_tree().physics_frame
	fail_test("створка не дошла до %.1f°" % rad_to_deg(angle))


## Ждёт конца хода; возвращает число тактов физики, за которые створка двигалась.
func _wait_still() -> int:
	var last := door.leaf_angle()
	for i in 240:
		await get_tree().physics_frame
		var now := door.leaf_angle()
		if is_equal_approx(now, last):
			return i
		last = now
	fail_test("створка не остановилась")
	return -1


func _ray_blocked() -> bool:
	var center := door.opening_center() + Vector3.UP * RAY_HEIGHT
	var facing := door.global_basis.z
	var query := PhysicsRayQueryParameters3D.create(center - facing * RAY_REACH, center + facing * RAY_REACH, PhysicsLayers.VISION)
	return not door.get_world_3d().direct_space_state.intersect_ray(query).is_empty()
