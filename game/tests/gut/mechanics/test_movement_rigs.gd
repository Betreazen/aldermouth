extends GutTest
## Перемещение на стендах в пустом месте за границами полигона (перенос `run_tests.gd`):
## лестница и бордюр, подкат, скорости режимов, штраф направления, прыжок.

const SLOW_WALK_SPEED_PATH := "player.locomotion.slow_walk_speed"
const WALK_SPEED_PATH := "player.locomotion.walk_speed"
const RUN_SPEED_PATH := "player.locomotion.run_speed"
const JUMP_VELOCITY_PATH := "player.locomotion.jump_velocity"
const GRAVITY_PATH := "player.locomotion.gravity"
## Лестница из спецификации: 6 ступеней по 0,25 м, глубина 0,3 м; бордюр 0,3.
const STAIR_COUNT := 6
const STAIR_RISE := 0.25
const STAIR_DEPTH := 0.3
const CURB_HEIGHT := 0.3
## Низкий потолок подката: стоя (1,8 м) не пройти, в приседе (1,2 м) — можно.
const LOW_CEILING_HEIGHT := 1.4
## Разгон бегом перед подкатом: 1 с.
const RUN_UP_FRAMES := 60
const SPEED_TOLERANCE := 0.05
const APEX_TOLERANCE := 0.12
## Кадров на установление скорости режима (1,5 с) и на разгон до 98 % (не дольше 0,25 с).
const SETTLE_SPEED_FRAMES := 90
const TIME_TO_SPEED_LIMIT := 0.25

var session: MissionSession


func before_each() -> void:
	session = await MechanicsRig.boot(get_tree())


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())


func test_stairs_are_climbed_and_descended_smoothly() -> void:
	var player := session.context.player
	var origin := MechanicsRig.TEST_RIG_ORIGIN
	MechanicsRig.build_stairs(session, origin, STAIR_COUNT, STAIR_RISE, STAIR_DEPTH)
	var start := origin + Vector3(0.0, 0.0, 1.5)
	player.place_at(start)
	player.rotation.y = 0.0
	await SceneHelpers.frames(get_tree(), 2)
	MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.move = Vector2(0.0, -1.0))
	var slow_streak := 0
	var worst_streak := 0
	var first_step_z := origin.z - STAIR_DEPTH
	var walk := 0.0
	for i in 180:
		await get_tree().physics_frame
		var flat_speed := Vector2(player.velocity.x, player.velocity.z).length()
		if player.global_position.z > origin.z:
			walk = maxf(walk, flat_speed)
		if player.global_position.z < first_step_z and player.global_position.y < STAIR_RISE * STAIR_COUNT - 0.01:
			slow_streak = slow_streak + 1 if flat_speed < walk * 0.5 else 0
			worst_streak = maxi(worst_streak, slow_streak)
	var risen := player.global_position.y - start.y
	assert_gte(risen, 1.4, "поднялся по лестнице: %.2f м" % risen)
	assert_lte(worst_streak, 2, "на ступенях не застревает: %d кадров подряд медленнее половины ходьбы" % worst_streak)
	player.rotation.y = PI
	var on_floor_frames := 0
	var max_fall := 0.0
	var frames := 240
	for i in frames:
		await get_tree().physics_frame
		on_floor_frames += int(player.is_on_floor())
		max_fall = maxf(max_fall, -player.velocity.y)
	MechanicsRig.drive(session, Callable())
	assert_lt(player.global_position.y, 0.05, "спустился вниз")
	assert_gte(float(on_floor_frames) / frames, 0.95, "на спуске на полу %d из %d кадров" % [on_floor_frames, frames])
	assert_lt(max_fall, 3.0, "на спуске нет «полёта»: %.2f м/с вниз" % max_fall)


func test_curb_is_stepped_onto_without_jumping() -> void:
	var player := session.context.player
	var origin := MechanicsRig.TEST_RIG_ORIGIN + Vector3(12.0, 0.0, 0.0)
	MechanicsRig.build_stairs(session, origin, 1, CURB_HEIGHT, 3.0)
	player.place_at(origin + Vector3(0.0, 0.0, 0.6))
	player.rotation.y = 0.0
	await SceneHelpers.frames(get_tree(), 2)
	MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.move = Vector2(0.0, -1.0))
	var on_curb := await SceneHelpers.wait_for(get_tree(),
		func() -> bool: return player.global_position.y > CURB_HEIGHT - 0.02 and player.is_on_floor(), 30)
	MechanicsRig.drive(session, Callable())
	assert_true(on_curb, "на бордюре %.2f м за 0,5 с: высота %.2f" % [CURB_HEIGHT, player.global_position.y])


## Бег → присед: подкат уходит дальше приседа за то же время; под низким потолком игрок не встаёт.
func test_slide_outruns_sneak_and_stays_under_low_ceiling() -> void:
	var tree := get_tree()
	var player := session.context.player
	var origin := MechanicsRig.SLIDE_RIG_ORIGIN
	MechanicsRig.add_block(session, origin + Vector3(0.0, -1.0, -10.0), Vector3(10.0, 1.0, 40.0))
	var tunnel_start := origin.z - 14.0
	MechanicsRig.add_block(session, origin + Vector3(0.0, LOW_CEILING_HEIGHT, tunnel_start - 4.0), Vector3(3.0, 0.3, 8.0))
	var start := origin + Vector3(0.0, 0.0, 8.0)
	await MechanicsRig.settle_at(tree, session, start)
	MechanicsRig.drive(session, MechanicsRig.run_input.bind(false))
	await SceneHelpers.frames(tree, RUN_UP_FRAMES)
	MechanicsRig.drive(session, MechanicsRig.run_input.bind(true))
	await tree.physics_frame
	assert_true(player.is_sliding(), "присед на бегу начинает подкат")
	var slide_from := player.global_position
	var slide_frames := 1
	while player.is_sliding() and slide_frames < 180:
		await tree.physics_frame
		slide_frames += 1
	assert_false(player.is_sliding(), "подкат кончается сам: %d кадров" % slide_frames)
	var slide_distance := MechanicsRig.flat_distance(slide_from, player.global_position)
	await MechanicsRig.settle_at(tree, session, start)
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.move = Vector2(0.0, -1.0)
		input.crouch = true
	)
	var sneak_from := player.global_position
	await SceneHelpers.frames(tree, slide_frames)
	var sneak_distance := MechanicsRig.flat_distance(sneak_from, player.global_position)
	assert_gt(slide_distance, sneak_distance * 1.5, "подкат %.2f м против приседа %.2f м" % [slide_distance, sneak_distance])
	await MechanicsRig.settle_at(tree, session, Vector3(origin.x, 0.0, tunnel_start + 8.0))
	MechanicsRig.drive(session, MechanicsRig.run_input.bind(false))
	assert_true(await SceneHelpers.wait_for(tree, func() -> bool: return player.global_position.z <= tunnel_start + 2.0, 120), "добежал до низкого потолка")
	MechanicsRig.drive(session, MechanicsRig.run_input.bind(true))
	assert_true(await SceneHelpers.wait_for(tree, func() -> bool: return player.global_position.z <= tunnel_start - 1.0, 60), "въехал подкатом под низкий потолок")
	MechanicsRig.drive(session, MechanicsRig.run_input.bind(false))
	var stood_up := 0
	for i in 60:
		await tree.physics_frame
		if player.global_position.z < tunnel_start - 0.5 and not player.is_crouching():
			stood_up += 1
	MechanicsRig.drive(session, Callable())
	assert_eq(stood_up, 0, "под потолком не встаёт")
	assert_false(player.is_sliding(), "отпущенный присед кончает подкат")
	assert_lt(absf(player.global_position.y), 0.05, "тело на полу, а не в потолке")


## Медленный шаг 2, ход 4, бег 6,6 м/с; разгон до хода — не дольше 0,25 с.
func test_speed_modes_and_time_to_speed() -> void:
	var player := session.context.player
	MechanicsRig.build_move_rig(session)
	var modes := [
		[false, true, MechanicsRig.tuning(session, SLOW_WALK_SPEED_PATH), "медленный шаг"],
		[false, false, MechanicsRig.tuning(session, WALK_SPEED_PATH), "ход"],
		[true, false, MechanicsRig.tuning(session, RUN_SPEED_PATH), "бег"],
	]
	for mode: Array in modes:
		await MechanicsRig.settle_at(get_tree(), session, MechanicsRig.MOVE_RIG_ORIGIN)
		var run: bool = mode[0]
		var slow: bool = mode[1]
		var expected: float = mode[2]
		MechanicsRig.drive(session, func(input: PlayerInput) -> void:
			input.move = Vector2(0.0, -1.0)
			input.run = run
			input.slow = slow
		)
		var reached_at := -1
		for frame in SETTLE_SPEED_FRAMES:
			await get_tree().physics_frame
			if reached_at < 0 and MechanicsRig.horizontal_speed(player) >= expected * 0.98:
				reached_at = frame + 1
		var speed := MechanicsRig.horizontal_speed(player)
		assert_almost_eq(speed, expected, SPEED_TOLERANCE, "%s: скорость" % mode[3])
		var time := reached_at / float(Engine.physics_ticks_per_second)
		assert_true(reached_at > 0 and time <= TIME_TO_SPEED_LIMIT, "%s: 98 %% скорости за %.2f с" % [mode[3], time])
	MechanicsRig.drive(session, Callable())


## Вбок ×0,7, назад ×0,8 от хода.
func test_direction_penalty_slows_strafe_and_backpedal() -> void:
	var player := session.context.player
	var walk := MechanicsRig.tuning(session, WALK_SPEED_PATH)
	MechanicsRig.build_move_rig(session)
	for case: Array in [[Vector2(1.0, 0.0), 0.7, "вбок"], [Vector2(0.0, 1.0), 0.8, "назад"]]:
		await MechanicsRig.settle_at(get_tree(), session, MechanicsRig.MOVE_RIG_ORIGIN)
		var move: Vector2 = case[0]
		MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.move = move)
		await SceneHelpers.frames(get_tree(), SETTLE_SPEED_FRAMES)
		assert_almost_eq(MechanicsRig.horizontal_speed(player), walk * float(case[1]), SPEED_TOLERANCE, "%s: скорость" % case[2])
	MechanicsRig.drive(session, Callable())


## Прыжок ≈ 2 м при своей гравитации игрока; приземление на тот же уровень бесшумно.
func test_jump_reaches_two_meters_and_lands_silently() -> void:
	var player := session.context.player
	MechanicsRig.build_move_rig(session)
	await MechanicsRig.settle_at(get_tree(), session, MechanicsRig.MOVE_RIG_ORIGIN)
	var start_y := player.global_position.y
	var frames: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.jump_pressed = frames[0] == 0
		frames[0] += 1
	)
	var apex := start_y
	var landing_noise := 0.0
	var left_floor := false
	for i in 120:
		await get_tree().physics_frame
		apex = maxf(apex, player.global_position.y)
		left_floor = left_floor or not player.is_on_floor()
		landing_noise = maxf(landing_noise, player.last_step.landing_radius)
		if left_floor and player.is_on_floor():
			break
	MechanicsRig.drive(session, Callable())
	var jump_velocity := MechanicsRig.tuning(session, JUMP_VELOCITY_PATH)
	var expected := jump_velocity * jump_velocity / (2.0 * MechanicsRig.tuning(session, GRAVITY_PATH))
	assert_almost_eq(expected, 2.0, 0.1, "вершина прыжка по настройкам ≈ 2 м")
	assert_almost_eq(apex - start_y, expected, APEX_TOLERANCE, "высота прыжка")
	assert_true(left_floor and player.is_on_floor(), "приземлился")
	assert_eq(landing_noise, 0.0, "обычный прыжок бесшумен")


## Шум шага игрока порождает ядро в шаге игрока: подписчик `EventRouter.noise` получает его в
## том же физическом кадре, что шаг, с радиусом модели передвижения.
func test_footstep_reaches_subscribers_in_the_frame_of_the_step() -> void:
	var player := session.context.player
	MechanicsRig.build_move_rig(session)
	await MechanicsRig.settle_at(get_tree(), session, MechanicsRig.MOVE_RIG_ORIGIN)
	var frame: Array[int] = [0]
	## Шаги, которые услышал подписчик: (кадр, радиус).
	var heard: Array[Vector2] = []
	var count_frame := func() -> void: frame[0] += 1
	get_tree().physics_frame.connect(count_frame)
	session.context.events.noise.connect(func(event: int, _position: Vector3, radius: float) -> void:
		if event == WorldHost.NOISE_FOOTSTEP:
			heard.append(Vector2(frame[0], radius))
	)
	MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.move = Vector2(0.0, -1.0))
	var steps := 0
	for i in 120:
		await get_tree().physics_frame
		var radius := player.last_step.footstep_radius
		if radius <= 0.0:
			continue
		steps += 1
		# Кадр шага — прошлый: проверка идёт в начале следующего кадра.
		var step_frame := frame[0] - 1
		var same_frame := heard.any(func(h: Vector2) -> bool:
			return int(h.x) == step_frame and is_equal_approx(h.y, radius))
		assert_true(same_frame, "шаг кадра %d услышан в том же кадре: %s" % [step_frame, heard])
	get_tree().physics_frame.disconnect(count_frame)
	MechanicsRig.drive(session, Callable())
	assert_gt(steps, 1, "за 2 с ходьбы шагов несколько")
