class_name MechanicsRig
extends RefCounted
## Помощники тестов механик на полигоне (перенос `run_tests.gd`): ввод игрока, постановка,
## стенды из блоков в пустом месте за границами полигона. Логика — как в прежнем раннере.

## Уровень тестов механик (данные `data/levels/test_polygon/`), грузится через `SceneFlow`.
const LEVEL_ID := "test_polygon"
const SETTLE_FRAMES := 5
const STAND_EYE_HEIGHT_PATH := "player.body.stand_eye_height"
## Пустое место за границами полигона: тестовые лестницы и бордюры строятся здесь.
const TEST_RIG_ORIGIN := Vector3(200.0, 0.0, 0.0)
## Подкат: отдельная площадка и низкий потолок.
const SLIDE_RIG_ORIGIN := Vector3(224.0, 0.0, 0.0)
## Площадка для проверок перемещения: ровный пол 40 × 40 м.
const MOVE_RIG_ORIGIN := Vector3(280.0, 0.0, 0.0)
const MOVE_RIG_SIZE := 40.0
## Подход к охраннику сзади-сбоку: в секторе «со спины».
const BEHIND_SIDE_DEG := 40.0
## Кадров на «команда в мир → такт → событие → исполнение в узле» (выключение коллизии створки
## отложено на кадр): с запасом.
const CORE_APPLY_FRAMES := 4
## Страховка ожиданий по времени мира: реального времени — не больше заданного времени мира во
## столько раз (под нагрузкой физика и время мира отстают от реального).
const REAL_TIME_CAP_FACTOR := 4.0
const MSEC_PER_SECOND := 1000.0


## Ждёт, пока `condition` вернёт true, не дольше `world_seconds` времени мира ядра
## (`WorldHost.world_time`): под параллельной нагрузкой физика отстаёт от реального времени, а
## время мира идёт вместе с ней, поэтому предел от нагрузки не зависит. Страховка от зависания —
## `world_seconds × REAL_TIME_CAP_FACTOR` реального времени. `each_frame` (необязательно)
## вызывается в каждом физическом кадре ожидания. Возвращает итог ожидания.
static func wait_world_until(tree: SceneTree, session: MissionSession, condition: Callable, world_seconds: float,
		each_frame: Callable = Callable()) -> bool:
	var world := session.context.world
	var until := world.world_time() + world_seconds
	var real_until := Time.get_ticks_msec() + int(world_seconds * REAL_TIME_CAP_FACTOR * MSEC_PER_SECOND)
	while not condition.call():
		if world.world_time() >= until or Time.get_ticks_msec() >= real_until:
			return false
		if each_frame.is_valid():
			each_frame.call()
		await tree.physics_frame
	return true


static func boot(tree: SceneTree) -> MissionSession:
	return await SceneHelpers.boot_level(tree, LEVEL_ID, SETTLE_FRAMES)


## Охранник по id из данных уровня.
static func guard(session: MissionSession, id: String) -> Guard:
	return SceneHelpers.guard(session, id)


## Число из настроек по пути.
static func tuning(session: MissionSession, path: String) -> float:
	return session.context.config.value(path)


## Подменяет ввод игрока: `modifier` получает пустой ввод кадра и заполняет его. Пустой — без ввода.
static func drive(session: MissionSession, modifier: Callable) -> void:
	if not modifier.is_valid():
		session.context.player.input_source = PlayerInput.idle
		return
	session.context.player.input_source = func() -> PlayerInput:
		var input := PlayerInput.new()
		modifier.call(input)
		return input


## Ставит игрока за спиной охранника на `distance` м лицом к нему, со смещением на `side_deg`.
static func stand_behind(session: MissionSession, guard_node: Guard, distance: float, side_deg: float = BEHIND_SIDE_DEG) -> void:
	var back := guard_node.global_basis.z
	back.y = 0.0
	back = back.normalized().rotated(Vector3.UP, deg_to_rad(side_deg))
	var player := session.context.player
	player.place_at(guard_node.global_position + back * distance)
	player.rotation.y = atan2(back.x, back.z)


## Ставит игрока в `feet` лицом к −Z и даёт телу постоять без ввода.
static func settle_at(tree: SceneTree, session: MissionSession, feet: Vector3) -> void:
	drive(session, Callable())
	session.context.player.place_at(feet)
	session.context.player.rotation.y = 0.0
	await SceneHelpers.frames(tree, 3)


## Бег вперёд; `crouch` — с зажатым приседом (на бегу это подкат).
static func run_input(input: PlayerInput, crouch: bool) -> void:
	input.move = Vector2(0.0, -1.0)
	input.run = true
	input.crouch = crouch


static func horizontal_speed(player: Player) -> float:
	return Vector2(player.velocity.x, player.velocity.z).length()


static func flat_distance(a: Vector3, b: Vector3) -> float:
	return Vector2(a.x - b.x, a.z - b.z).length()


static func add_block(session: MissionSession, bottom_center: Vector3, size: Vector3) -> void:
	var block := Block.new()
	block.size = size
	session.level.add_child(block)
	block.global_position = bottom_center


## Ровный пол площадки перемещения.
static func build_move_rig(session: MissionSession) -> void:
	add_block(session, MOVE_RIG_ORIGIN + Vector3(0.0, -1.0, 0.0), Vector3(MOVE_RIG_SIZE, 1.0, MOVE_RIG_SIZE))


## Пол, лестница из `count` ступеней (подъём `rise`, глубина `depth`) вдоль −Z и площадка наверху.
static func build_stairs(session: MissionSession, origin: Vector3, count: int, rise: float, depth: float) -> void:
	add_block(session, origin + Vector3(0.0, -1.0, 4.0), Vector3(10.0, 1.0, 30.0))
	for i in count:
		add_block(session, origin + Vector3(0.0, 0.0, -(i + 0.5) * depth), Vector3(3.0, rise * (i + 1), depth))
	var top_length := 12.0
	add_block(session, origin + Vector3(0.0, 0.0, -(count * depth + top_length * 0.5)), Vector3(3.0, rise * count, top_length))


## Толстая стена с проёмом перед `feet` (по −Z): подоконник `sill`, проём `height` × `width`, за
## проёмом — пол на высоте подоконника.
static func build_low_opening(session: MissionSession, feet: Vector3, sill: float, height: float, width: float) -> void:
	var face := feet.z - 0.6
	var depth := 1.4
	var wall_center := Vector3(feet.x, 0.0, face - depth * 0.5)
	add_block(session, Vector3(feet.x, 0.0, face - 3.0), Vector3(6.0, sill, 6.0))
	add_block(session, wall_center + Vector3(0.0, sill + height, 0.0), Vector3(6.0, 1.0, depth))
	var jamb := (6.0 - width) * 0.5
	for side: float in [-1.0, 1.0]:
		var x := side * (width * 0.5 + jamb * 0.5)
		add_block(session, wall_center + Vector3(x, sill, 0.0), Vector3(jamb, height, depth))


## Окно-вход перед `feet` (по −Z): стена толщиной `depth` с проёмом `opening` над подоконником
## `sill`, за стеной — комната с полом на `drop` ниже подоконника.
static func build_window_niche(session: MissionSession, feet: Vector3, sill: float, depth: float, drop: float, opening: Vector2) -> void:
	var face := feet.z - 0.6
	var wall := Vector3(feet.x, 0.0, face - depth * 0.5)
	add_block(session, Vector3(feet.x, sill - drop - 1.0, face - depth - 3.0), Vector3(6.0, 1.0, 6.0))
	add_block(session, wall, Vector3(6.0, sill, depth))
	add_block(session, wall + Vector3(0.0, sill + opening.y, 0.0), Vector3(6.0, 1.0, depth))
	var jamb := (6.0 - opening.x) * 0.5
	for side: float in [-1.0, 1.0]:
		add_block(session, wall + Vector3(side * (opening.x * 0.5 + jamb * 0.5), sill, 0.0), Vector3(jamb, opening.y, depth))


## План телепорта из `feet` в сторону `aim_at` (глаза — на высоте глаз стоя).
static func plan_blink(session: MissionSession, feet: Vector3, aim_at: Vector3) -> BlinkPlanView:
	var player := session.context.player
	var eye := feet + Vector3(0.0, tuning(session, STAND_EYE_HEIGHT_PATH), 0.0)
	return session.context.traversal.plan_blink(player, feet, eye, (aim_at - eye).normalized(), player.exclusions())
