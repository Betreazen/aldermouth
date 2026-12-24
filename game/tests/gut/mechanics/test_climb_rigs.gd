extends GutTest
## Забирание, хват в падении, перезарядка телепорта, урон от падения и окно с нишей на стендах за
## границами полигона (перенос `run_tests.gd`).

const TUNING_DIR := "res://data/tuning"
const BODY_RADIUS_PATH := "player.body.radius"
const CROUCH_HEIGHT_PATH := "player.body.crouch_height"
const FALL_DAMAGE_MIN_HEIGHT_PATH := "player.fall_damage.min_height"
const FALL_DAMAGE_LETHAL_HEIGHT_PATH := "player.fall_damage.lethal_height"
const BLINK_COOLDOWN_PATH := "abilities.blink.cooldown"
const MANTLE_CLEARANCE_PATH := "abilities.mantle.clearance"
const MANTLE_OPENING_WIDTH_MARGIN_PATH := "abilities.mantle.opening_width_margin"
const GRAB_FALL_SPEED_HIGH_PATH := "abilities.mantle.grab_fall_speed_high"
const GRAB_FALL_SPEED_MAX_PATH := "abilities.mantle.grab_fall_speed_max"
## Окно-вход по правилу дальше: стена не тоньше 0,5 м, проём 0,9 × 1,3 м.
const WINDOW_NICHE_DEPTH := 0.5
const WINDOW_OPENING := Vector2(0.9, 1.3)

var session: MissionSession


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())


## Тип подъёма по высоте края; в низкий проём (наименьший — из тела) — забирание кончается в приседе.
func test_mantle_type_by_height_and_low_opening_ends_crouched() -> void:
	session = await MechanicsRig.boot(get_tree())
	var player := session.context.player
	var traversal := session.context.traversal
	MechanicsRig.build_move_rig(session)
	var cases := [[0.9, TraversalSolver.MANTLE_LOW], [1.4, TraversalSolver.MANTLE_MID], [1.9, TraversalSolver.MANTLE_HIGH]]
	for i in cases.size():
		var height: float = cases[i][0]
		var feet := MechanicsRig.MOVE_RIG_ORIGIN + Vector3(-12.0 + 4.0 * i, 0.0, 12.0)
		MechanicsRig.add_block(session, feet + Vector3(0.0, 0.0, -1.6), Vector3(2.0, height, 2.0))
		await SceneHelpers.frames(get_tree(), 2)
		var ledge := traversal.find_mantle(player, feet, Vector3.FORWARD, 0.0, player.exclusions())
		assert_not_null(ledge, "край %.1f м: забраться можно" % height)
		if ledge != null:
			assert_eq(ledge.kind, cases[i][1], "край %.1f м: тип" % height)
			assert_false(ledge.crouch_only, "край %.1f м: встаёт во весь рост" % height)
	var opening_h := MechanicsRig.tuning(session, CROUCH_HEIGHT_PATH) + MechanicsRig.tuning(session, MANTLE_CLEARANCE_PATH) + 0.04
	var opening_w := 2.0 * MechanicsRig.tuning(session, BODY_RADIUS_PATH) + MechanicsRig.tuning(session, MANTLE_OPENING_WIDTH_MARGIN_PATH) + 0.04
	var sill := 0.9
	var feet := MechanicsRig.MOVE_RIG_ORIGIN + Vector3(8.0, 0.0, 12.0)
	MechanicsRig.build_low_opening(session, feet, sill, opening_h, opening_w)
	await MechanicsRig.settle_at(get_tree(), session, feet)
	var opening := traversal.find_mantle(player, feet, Vector3.FORWARD, 0.0, player.exclusions())
	assert_true(opening != null and opening.crouch_only, "в проём %.2f × %.2f м — только в приседе" % [opening_h, opening_w])
	if opening == null:
		return
	var presses: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.jump_pressed = presses[0] == 0
		presses[0] += 1
	)
	await SceneHelpers.frames(get_tree(), ceili(opening.duration * Engine.physics_ticks_per_second) + 10)
	MechanicsRig.drive(session, Callable())
	assert_almost_eq(player.global_position.y, sill, 0.05, "забрался на подоконник")
	assert_true(player.is_crouching(), "в проёме — в приседе")
	assert_false(player.can_stand(), "встать в проёме негде")


## В падении быстрее 10 м/с ловятся только края от 1,5 м, быстрее 20 м/с — никакие.
func test_in_fall_grab_depends_on_fall_speed() -> void:
	session = await MechanicsRig.boot(get_tree())
	var player := session.context.player
	var traversal := session.context.traversal
	var grab_high := MechanicsRig.tuning(session, GRAB_FALL_SPEED_HIGH_PATH)
	var grab_max := MechanicsRig.tuning(session, GRAB_FALL_SPEED_MAX_PATH)
	MechanicsRig.build_move_rig(session)
	var low_feet := MechanicsRig.MOVE_RIG_ORIGIN + Vector3(-12.0, 0.0, -10.0)
	var high_feet := MechanicsRig.MOVE_RIG_ORIGIN + Vector3(-6.0, 0.0, -10.0)
	MechanicsRig.add_block(session, low_feet + Vector3(0.0, 0.0, -1.6), Vector3(2.0, 1.0, 2.0))
	MechanicsRig.add_block(session, high_feet + Vector3(0.0, 0.0, -1.6), Vector3(2.0, 1.9, 2.0))
	await SceneHelpers.frames(get_tree(), 2)
	var skip := player.exclusions()
	var slow := grab_high - 2.0
	var fast := (grab_high + grab_max) * 0.5
	var too_fast := grab_max + 2.0
	assert_not_null(traversal.find_mantle(player, low_feet, Vector3.FORWARD, slow, skip), "медленно — низкий край ловится")
	assert_null(traversal.find_mantle(player, low_feet, Vector3.FORWARD, fast, skip), "быстро — низкий не ловится")
	assert_not_null(traversal.find_mantle(player, high_feet, Vector3.FORWARD, fast, skip), "быстро — высокий ловится")
	assert_null(traversal.find_mantle(player, high_feet, Vector3.FORWARD, too_fast, skip), "очень быстро — никакой")


## Перезарядка телепорта 1 с: второй рывок через 0,5 с не начинается, через 1,2 с — начинается.
func test_blink_cooldown_is_one_second() -> void:
	session = await MechanicsRig.boot(get_tree())
	var player := session.context.player
	assert_almost_eq(MechanicsRig.tuning(session, BLINK_COOLDOWN_PATH), 1.0, 1e-6, "перезарядка 1 с")
	MechanicsRig.build_move_rig(session)
	await MechanicsRig.settle_at(get_tree(), session, MechanicsRig.MOVE_RIG_ORIGIN + Vector3(0.0, 0.0, 15.0))
	player.camera.apply_look(Vector2(0.0, 200.0), player)
	var tick := Engine.physics_ticks_per_second
	var presses: Array[int] = [0, ceili(0.5 * tick), ceili(1.2 * tick)]
	var frame: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.blink_held = frame[0] in presses
		frame[0] += 1
	)
	var started: Array[bool] = [false, false, false]
	for i: int in presses[2] + 6:
		await get_tree().physics_frame
		if player.mode() == WorldHost.PLAYER_TRAVERSE:
			for p in presses.size():
				if frame[0] - 1 >= presses[p] and frame[0] - 1 <= presses[p] + 4:
					started[p] = true
	MechanicsRig.drive(session, Callable())
	player.camera.apply_look(Vector2(0.0, -200.0), player)
	assert_true(started[0], "первый рывок начался")
	assert_false(started[1], "через 0,5 с рывка нет (перезарядка)")
	assert_true(started[2], "через 1,2 с рывок снова доступен")


## Исход рывка — событие ядра: сигнал роутера `blink_finished` приходит один раз, с исходом
## «встал» и ступнями, где игрок оказался.
func test_blink_outcome_reaches_router() -> void:
	session = await MechanicsRig.boot(get_tree())
	var player := session.context.player
	MechanicsRig.build_move_rig(session)
	await MechanicsRig.settle_at(get_tree(), session, MechanicsRig.MOVE_RIG_ORIGIN + Vector3(0.0, 0.0, 15.0))
	player.camera.apply_look(Vector2(0.0, 200.0), player)
	var finished: Array[Dictionary] = []
	session.context.events.blink_finished.connect(func(outcome: int, feet: Vector3) -> void:
		finished.append({"outcome": outcome, "feet": feet, "player": player.global_position})
	)
	var frame: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.blink_held = frame[0] == 0
		frame[0] += 1
	)
	await SceneHelpers.frames(get_tree(), Engine.physics_ticks_per_second)
	MechanicsRig.drive(session, Callable())
	player.camera.apply_look(Vector2(0.0, -200.0), player)
	assert_eq(finished.size(), 1, "один рывок — одно событие исхода")
	if finished.is_empty():
		return
	assert_eq(finished[0]["outcome"], TraversalSolver.OUTCOME_STAND, "на ровном полу — встал")
	# Сигнал — в том же кадре, что прибытие: игрок стоит ровно в ступнях исхода.
	var feet: Vector3 = finished[0]["feet"]
	assert_lt(feet.distance_to(finished[0]["player"]), 0.001, "ступни исхода — там, где игрок")

## Урон от падения: 5 м — ничего, 10 м — ранен, 20 м — смерть и провал миссии.
func test_fall_damage_thresholds() -> void:
	var config := GameConfig.load_from(TUNING_DIR)
	var min_height: float = config.value(FALL_DAMAGE_MIN_HEIGHT_PATH)
	var lethal_height: float = config.value(FALL_DAMAGE_LETHAL_HEIGHT_PATH)
	assert_true(absf(min_height - 8.0) < 1e-6 and absf(lethal_height - 17.0) < 1e-6, "пороги 8 / 17 м")
	for case: Array in [[5.0, 0, false], [10.0, 1, false], [20.0, 0, true]]:
		session = await MechanicsRig.boot(get_tree())
		var player := session.context.player
		var mission: MissionDirector = session.mission()
		MechanicsRig.build_move_rig(session)
		var hurts: Array[float] = []
		var fail_keys: Array[StringName] = []
		player.fall_hurt.connect(func(severity: float) -> void: hurts.append(severity))
		mission.failed.connect(func(key: StringName) -> void: fail_keys.append(key))
		MechanicsRig.drive(session, Callable())
		player.place_at(MechanicsRig.MOVE_RIG_ORIGIN + Vector3(0.0, float(case[0]), 0.0))
		await SceneHelpers.wait_for(get_tree(), func() -> bool: return not player.is_on_floor(), 10)
		await SceneHelpers.wait_for(get_tree(), func() -> bool: return player.is_on_floor(), 180)
		await SceneHelpers.frames(get_tree(), 2)
		var height: float = case[0]
		assert_true(player.is_on_floor(), "%.0f м: приземлился" % height)
		assert_eq(hurts.size(), int(case[1]), "%.0f м: ранений" % height)
		var lethal: bool = case[2]
		assert_eq(mission.is_finished(), lethal, "%.0f м: миссия %s" % [height, "провалена" if lethal else "идёт"])
		if lethal:
			assert_eq(fail_keys, [&"HUD_MISSION_FAILED_FALL"], "%.0f м: причина — падение" % height)
		await SceneHelpers.teardown(get_tree())


## Окно-вход: стена 0,5 м, проём 0,9 × 1,3 м, комната ниже подоконника на 0,6 и 1,5 м. Игрок
## забирается в нишу (в приседе), затем шагает в комнату и встаёт, не застревая.
func test_window_niche_climb_in_and_step_down() -> void:
	session = await MechanicsRig.boot(get_tree())
	var player := session.context.player
	MechanicsRig.build_move_rig(session)
	var sill := 1.6
	var drops := [0.6, 1.5]
	for i in drops.size():
		var drop: float = drops[i]
		var feet := MechanicsRig.MOVE_RIG_ORIGIN + Vector3(-12.0 + 8.0 * i, 0.0, -2.0)
		MechanicsRig.build_window_niche(session, feet, sill, WINDOW_NICHE_DEPTH, drop, WINDOW_OPENING)
		await MechanicsRig.settle_at(get_tree(), session, feet)
		var ledge := session.context.traversal.find_mantle(player, feet, Vector3.FORWARD, 0.0, player.exclusions())
		assert_true(ledge != null and ledge.crouch_only, "комната ниже на %.1f м: в нишу — в приседе" % drop)
		if ledge == null:
			continue
		var presses: Array[int] = [0]
		MechanicsRig.drive(session, func(input: PlayerInput) -> void:
			input.jump_pressed = presses[0] == 0
			presses[0] += 1
		)
		await SceneHelpers.frames(get_tree(), ceili(ledge.duration * Engine.physics_ticks_per_second) + 10)
		assert_true(player.is_crouching(), "%.1f м: в нише присел" % drop)
		MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.move = Vector2(0.0, -1.0))
		var room_y := sill - drop
		var landed := await SceneHelpers.wait_for(get_tree(),
			func() -> bool: return player.is_on_floor() and absf(player.global_position.y - room_y) < 0.05, 120)
		await SceneHelpers.frames(get_tree(), 30)
		MechanicsRig.drive(session, Callable())
		assert_true(landed, "%.1f м: спустился в комнату (высота %.2f)" % [drop, player.global_position.y])
		assert_false(player.is_crouching(), "%.1f м: в комнате встал" % drop)
		assert_false(session.mission().is_finished(), "%.1f м: без урона и провала" % drop)
