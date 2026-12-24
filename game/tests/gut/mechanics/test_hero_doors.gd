extends GutTest
## Двери героя и клавиши устранения на полигоне: F на двери в фокусе
## открывает и закрывает её, шум — по походке; запертая — отказ с подсказкой «Заперто» и звуком
## ручки, без шума; F никогда не устраняет — убить ЛКМ, оглушить V. Охрана проходит двери как
## раньше — это `test_doors.gd`.

## Дверь киоска: без замка, к ней не подходит ни патруль, ни пост.
const KIOSK_DOOR := "test_kiosk.d1"
## Запертая ключом k_parlor дверь зала в гостиную (ключа у героя нет).
const LOCKED_DOOR := "test_house.d2"
## Пост во дворе (стоит на месте): жертва проверки клавиш устранения.
const POST_GUARD := "yard_post"
const OPEN_TIME_PATH := "world.doors.open_time"
## Герой перед дверью, м от середины проёма по лицевой оси: дверь в фокусе, створка уходит от него.
const IN_FRONT := 1.5
## Охранник между героем и дверью, м от проёма: спиной к герою, в досягаемости устранения.
const GUARD_IN_FRONT := 0.6
## Кадров «нажатие → команда → такт → событие → створка».
const APPLY_FRAMES := MechanicsRig.CORE_APPLY_FRAMES
## Кадров ожидания после нажатия клавиши устранения: подход и падение.
const TAKEDOWN_FRAMES := 10
const RAY_HEIGHT := 1.0
const RAY_REACH := 0.6

var session: MissionSession
var _noises: Array[Vector2] = []


func before_each() -> void:
	session = await MechanicsRig.boot(get_tree())
	_noises.clear()
	session.context.events.noise.connect(func(event: int, _at: Vector3, radius: float) -> void:
		_noises.append(Vector2(event, radius)))


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())


## F на двери в фокусе: подсказка «Открыть», дверь открывается (шум хода), подсказка «Закрыть»,
## повторное F закрывает; створка снова перекрывает луч, когда дошла до проёма (`open_time`).
func test_f_opens_and_closes_door() -> void:
	var door := _door(KIOSK_DOOR)
	await _face_door(door, IN_FRONT)
	assert_eq(session.context.interaction.focused, door.interactable(), "дверь в фокусе")
	assert_eq(session.context.interaction.prompt_key(), &"HUD_PROMPT_DOOR_OPEN")
	await _press(func(input: PlayerInput) -> void: input.interact_pressed = true)
	assert_true(door.is_open(), "F открыл дверь")
	assert_eq(session.context.world.door_status(KIOSK_DOOR), WorldHost.DOOR_OPEN)
	assert_eq(_door_noises(), [Vector2(WorldHost.NOISE_DOOR_OPEN, 3.0)], "шум хода 3 м")
	assert_eq(session.context.interaction.prompt_key(), &"HUD_PROMPT_DOOR_CLOSE")
	await _press(func(input: PlayerInput) -> void: input.interact_pressed = true)
	assert_false(door.is_open(), "повторное F закрыло")
	var open_time := MechanicsRig.tuning(session, OPEN_TIME_PATH)
	await MechanicsRig.wait_world_until(get_tree(), session, func() -> bool: return false, open_time + 0.2)
	assert_true(_ray_blocked(door), "створка дошла и перекрывает луч")


## в приседе — тихий шум 1 м вместо 3 м.
func test_crouched_door_is_quiet() -> void:
	var door := _door(KIOSK_DOOR)
	await _face_door(door, IN_FRONT)
	MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.crouch = true)
	await SceneHelpers.frames(get_tree(), MechanicsRig.SETTLE_FRAMES)
	await _press(func(input: PlayerInput) -> void:
		input.crouch = true
		input.interact_pressed = true)
	assert_true(door.is_open(), "открыл в приседе")
	assert_eq(_door_noises(), [Vector2(WorldHost.NOISE_DOOR_OPEN_QUIET, 1.0)], "тихий шум 1 м")


## запертая — подсказка «Заперто» (пояснение), F — звук ручки, дверь заперта, шума нет.
func test_locked_door_refuses_with_prompt() -> void:
	var door := _door(LOCKED_DOOR)
	await _face_door(door, IN_FRONT)
	var interaction := session.context.interaction
	assert_eq(interaction.focused, door.interactable(), "запертая дверь в фокусе")
	assert_eq(interaction.prompt_key(), &"HUD_PROMPT_DOOR_LOCKED")
	assert_true(interaction.prompt_dimmed(), "отказ — пояснение")
	watch_signals(door)
	await _press(func(input: PlayerInput) -> void: input.interact_pressed = true)
	assert_signal_emitted(door, "handle_rattled", "звук ручки")
	assert_false(door.is_open(), "заперта")
	assert_eq(session.context.world.door_status(LOCKED_DOOR), WorldHost.DOOR_LOCKED)
	assert_eq(_door_noises(), [], "отказ не шумит")


## охранник намечен для устранения, взгляд на дверь — F двигает дверь, устранения нет.
func test_f_never_triggers_takedown() -> void:
	var door := _door(KIOSK_DOOR)
	var guard := MechanicsRig.guard(session, POST_GUARD)
	var facing := door.global_basis.z
	await _face_door(door, IN_FRONT, func() -> void:
		guard.global_position = door.opening_center() + facing * GUARD_IN_FRONT
		guard.rotation.y = atan2(facing.x, facing.z))
	var takedown := session.context.player.ability(WorldHost.ABILITY_TAKEDOWN) as TakedownAbility
	assert_eq(takedown.candidate, guard, "охранник намечен")
	assert_eq(session.context.interaction.focused, door.interactable(), "и дверь в фокусе")
	await _press(func(input: PlayerInput) -> void: input.interact_pressed = true)
	await SceneHelpers.frames(get_tree(), TAKEDOWN_FRAMES)
	assert_true(door.is_open(), "F открыл дверь")
	assert_false(guard.is_incapacitated(), "F не устраняет")


## при подсказке устранения F ничего не делает, V оглушает.
func test_takedown_keys_follow_r66() -> void:
	var downs := _watch_downs()
	var post := MechanicsRig.guard(session, POST_GUARD)
	await _behind_and_press(post, func(input: PlayerInput) -> void: input.interact_pressed = true)
	assert_false(post.is_incapacitated(), "F не устраняет")
	await _behind_and_press(post, func(input: PlayerInput) -> void: input.knockout_pressed = true)
	assert_eq(downs, [Vector2i(post.agent_index(), WorldHost.DOWN_KNOCK_OUT)], "V оглушает")


## при подсказке устранения ЛКМ убивает.
func test_attack_kills_at_takedown_prompt() -> void:
	var downs := _watch_downs()
	var post := MechanicsRig.guard(session, POST_GUARD)
	await _behind_and_press(post, func(input: PlayerInput) -> void: input.attack_pressed = true)
	assert_eq(downs, [Vector2i(post.agent_index(), WorldHost.DOWN_KILL)], "ЛКМ убивает")


## клик, который возвращает захват мыши, устранением не считается — и любая клавиша
## устранения при свободной мыши (меню, отладка).
func test_mouse_capture_click_does_not_take_down() -> void:
	var click := InputEventMouseButton.new()
	click.button_index = MOUSE_BUTTON_LEFT
	click.pressed = true
	assert_eq(Player.takedown_press_of(click, true), Player.TakedownPress.ATTACK, "ЛКМ при захвате — убить")
	assert_eq(Player.takedown_press_of(click, false), Player.TakedownPress.NONE, "при свободной мыши — нет")
	var post := MechanicsRig.guard(session, POST_GUARD)
	for i in MechanicsRig.SETTLE_FRAMES:
		MechanicsRig.stand_behind(session, post, 1.2)
		await get_tree().physics_frame
	var takedown := session.context.player.ability(WorldHost.ABILITY_TAKEDOWN) as TakedownAbility
	assert_eq(takedown.candidate, post, "подсказка устранения горит")
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
	session.context.player._unhandled_input(click)
	for i in TAKEDOWN_FRAMES:
		MechanicsRig.stand_behind(session, post, 1.2)
		await get_tree().physics_frame
	assert_false(post.is_incapacitated(), "клик возврата мыши не устраняет")
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE


## в кадре снятия паузы нажатие устранения не считается, даже при захваченной мыши; в
## следующем — считается.
func test_unpause_frame_ignores_takedown() -> void:
	var post := MechanicsRig.guard(session, POST_GUARD)
	for i in MechanicsRig.SETTLE_FRAMES:
		MechanicsRig.stand_behind(session, post, 1.2)
		await get_tree().physics_frame
	get_tree().paused = true
	await get_tree().process_frame
	await get_tree().process_frame
	var calls: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.attack_pressed = calls[0] == 0
		calls[0] += 1)
	get_tree().paused = false
	for i in TAKEDOWN_FRAMES:
		MechanicsRig.stand_behind(session, post, 1.2)
		await get_tree().physics_frame
	MechanicsRig.drive(session, Callable())
	assert_eq(calls[0] > 0, true, "кадры после паузы шли")
	assert_false(post.is_incapacitated(), "ЛКМ в кадре снятия паузы не устраняет")
	await _behind_and_press(post, func(input: PlayerInput) -> void: input.attack_pressed = true)
	assert_true(post.is_incapacitated(), "а в обычном кадре — устраняет")


## Выведенные из строя с начала: (агент, вид `WorldHost.DOWN_*`).
func _watch_downs() -> Array[Vector2i]:
	var downs: Array[Vector2i] = []
	session.context.events.agent_down.connect(func(agent: int, kind: int, _cause: int, _by: int) -> void:
		downs.append(Vector2i(agent, kind)))
	return downs


func _door(id: String) -> Door:
	for door in session.level.doors():
		if door.content_id == id:
			return door
	fail_test("двери %s нет на полигоне" % id)
	return null


## Ставит героя перед дверью на `distance` м лицом к ней и даёт постоять; `each_frame` — сцена кадра.
func _face_door(door: Door, distance: float, each_frame: Callable = Callable()) -> void:
	MechanicsRig.drive(session, Callable())
	var facing := door.global_basis.z
	facing.y = 0.0
	var player := session.context.player
	for i in MechanicsRig.SETTLE_FRAMES:
		player.place_at(door.opening_center() + facing.normalized() * distance)
		player.rotation.y = atan2(facing.x, facing.z)
		if each_frame.is_valid():
			each_frame.call()
		await get_tree().physics_frame
	await get_tree().physics_frame


## Одно нажатие (`press` заполняет ввод кадра), затем кадры исполнения без ввода.
func _press(press: Callable) -> void:
	var calls: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		if calls[0] == 0:
			press.call(input)
		calls[0] += 1)
	await SceneHelpers.frames(get_tree(), APPLY_FRAMES)
	MechanicsRig.drive(session, Callable())


## Герой за спиной `guard` при подсказке устранения, одно нажатие `press`, кадры подхода.
func _behind_and_press(guard: Guard, press: Callable) -> void:
	MechanicsRig.drive(session, Callable())
	for i in MechanicsRig.SETTLE_FRAMES:
		MechanicsRig.stand_behind(session, guard, 1.2)
		await get_tree().physics_frame
	var takedown := session.context.player.ability(WorldHost.ABILITY_TAKEDOWN) as TakedownAbility
	assert_eq(takedown.candidate, guard, "%s намечен" % guard.content_key())
	var calls: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		if calls[0] == 0:
			press.call(input)
		calls[0] += 1)
	for i in TAKEDOWN_FRAMES:
		if calls[0] == 0:
			MechanicsRig.stand_behind(session, guard, 1.2)
		await get_tree().physics_frame
	MechanicsRig.drive(session, Callable())


## Шумы двери героя с начала теста: (вид, радиус).
func _door_noises() -> Array[Vector2]:
	var kinds := [WorldHost.NOISE_DOOR_OPEN, WorldHost.NOISE_DOOR_OPEN_QUIET, WorldHost.NOISE_DOOR_SLAM]
	return _noises.filter(func(n: Vector2) -> bool: return kinds.has(int(n.x)))


func _ray_blocked(door: Door) -> bool:
	var center := door.opening_center() + Vector3.UP * RAY_HEIGHT
	var facing := door.global_basis.z
	var query := PhysicsRayQueryParameters3D.create(center - facing * RAY_REACH, center + facing * RAY_REACH, PhysicsLayers.VISION)
	return not door.get_world_3d().direct_space_state.intersect_ray(query).is_empty()
