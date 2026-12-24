extends GutTest
## Выбор объекта в фокусе (`InteractionService`) на полигоне: дверь за стеной не
## выбирается; из двух соседних — ближайшая, при равенстве первая; чужая зона слоя `triggers` на
## луче пропускается; «Мешает», когда сам герой в ходе створки; после F9 сервис новый; хлопок
## `door_slam` на рывке слышен на 8 м.

const KIOSK_DOOR := "test_kiosk.d1"
const DOOR_SCENE := preload("res://features/world/door.tscn")
const IN_FRONT := 1.5
## Стена между героем и дверью: в 0,7 м от проёма, шире двери и выше глаз.
const WALL_AT := 0.7
const WALL_SIZE := Vector3(3.0, 3.0, 0.1)
## Две двери площадки: ширина, зазор между ними, глубина проёма, герой перед ними.
const PAIR_WIDTH := 1.0
const PAIR_GAP := 0.2
const PAIR_HEIGHT := 3.0
const PAIR_FRAME := 0.2
const PAIR_FRONT := 1.6
## Разбег к двери площадки для хлопка, м.
const SLAM_RUN_FROM := 5.0
## Нажать F на бегу, когда до проёма меньше этого, м (дверь уже в фокусе).
const SLAM_PRESS_WITHIN := 1.8
const RUN_FRAMES := 120

var session: MissionSession


func before_each() -> void:
	session = await MechanicsRig.boot(get_tree())


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())


## Дверь за стеной в досягаемости и в конусе не выбирается: луч от глаз упирается в стену.
func test_door_behind_wall_is_not_focused() -> void:
	var door := _door(KIOSK_DOOR)
	await _face(door.opening_center(), door.global_basis.z, IN_FRONT)
	assert_eq(session.context.interaction.focused, door.interactable(), "без стены — в фокусе (контроль)")
	MechanicsRig.add_block(session, door.opening_center() + door.global_basis.z * WALL_AT, WALL_SIZE)
	await _face(door.opening_center(), door.global_basis.z, IN_FRONT)
	assert_null(session.context.interaction.focused, "за стеной — не в фокусе")


## Две соседние двери: взгляд в зазор — ближайшая по конусу; при равных расстояниях — первая
## зарегистрированная.
func test_neighbour_doors_choice_is_deterministic() -> void:
	MechanicsRig.build_move_rig(session)
	var origin := MechanicsRig.MOVE_RIG_ORIGIN
	var first := _rig_door("focus.first", origin)
	var second := _rig_door("focus.second", origin + Vector3.RIGHT * (PAIR_WIDTH + PAIR_GAP))
	var gap_x := origin.x + PAIR_WIDTH + PAIR_GAP * 0.5
	await _face(Vector3(gap_x, origin.y, origin.z), Vector3.BACK, PAIR_FRONT)
	assert_eq(session.context.interaction.focused, first.interactable(), "поровну — первая")
	await _face(Vector3(gap_x + PAIR_GAP * 0.4, origin.y, origin.z), Vector3.BACK, PAIR_FRONT)
	assert_eq(session.context.interaction.focused, second.interactable(), "ближе вторая — вторая")


## Чужая зона слоя `triggers` (вода, эвакуация) между глазами и дверью луч не останавливает.
func test_foreign_trigger_zone_on_ray_is_skipped() -> void:
	var door := _door(KIOSK_DOOR)
	var zone := Area3D.new()
	zone.collision_layer = PhysicsLayers.TRIGGERS
	zone.collision_mask = 0
	var shape := CollisionShape3D.new()
	var box := BoxShape3D.new()
	box.size = Vector3(3.0, 3.0, 0.2)
	shape.shape = box
	zone.add_child(shape)
	session.level.add_child(zone)
	zone.global_position = door.opening_center() + door.global_basis.z * 0.8 + Vector3.UP * 1.0
	await _face(door.opening_center(), door.global_basis.z, IN_FRONT)
	var player := session.context.player
	var space := player.get_world_3d().direct_space_state
	var picked: Interactable = session.context.interaction._on_ray(space, player.camera.eye_position(),
		player.camera.aim_direction(), player.exclusions())
	assert_eq(picked, door.interactable(), "лучом — дверь за чужой зоной")


## герой сам стоит в ходе створки — подсказка «Мешает», F дверь не закрывает.
func test_hero_in_swing_sees_blocked_prompt() -> void:
	var door := _door(KIOSK_DOOR)
	var facing := door.global_basis.z
	await _face(door.opening_center(), facing, IN_FRONT)
	await _press_f()
	assert_true(door.is_open(), "открыл спереди — створка ушла внутрь")
	# Внутри, в ходе створки, лицом наружу.
	await _face(door.opening_center(), -facing, 0.5)
	assert_eq(session.context.interaction.prompt_key(), &"HUD_PROMPT_DOOR_BLOCKED")
	await _press_f()
	assert_true(door.is_open(), "в ходе створки дверь не закрылась")


## После F9 (перезапуск миссии) сервис новый, двери прежней миссии в нём не выбираются.
func test_restart_gives_new_service() -> void:
	var old_service := session.context.interaction
	var old_item := _door(KIOSK_DOOR).interactable()
	var app := session.get_parent()
	while app != null and not app is App:
		app = app.get_parent()
	(app as App).flow.restart()
	session = await SceneHelpers._settle(get_tree(), app as App, MechanicsRig.SETTLE_FRAMES)
	var service := session.context.interaction
	assert_ne(service, old_service, "сервис новый")
	var door := _door(KIOSK_DOOR)
	await _face(door.opening_center(), door.global_basis.z, IN_FRONT)
	assert_false(is_instance_valid(old_item), "прежняя дверь освобождена")
	assert_eq(service.focused, door.interactable(), "в фокусе дверь новой миссии")


## F на рывке — хлопок `door_slam`, слышен на 8 м, из середины проёма.
func test_sprint_slam_is_heard_at_eight_metres() -> void:
	MechanicsRig.build_move_rig(session)
	var door := _rig_door("focus.slam", MechanicsRig.MOVE_RIG_ORIGIN)
	var facing := door.global_basis.z
	var slams: Array[Vector4] = []
	session.context.events.noise.connect(func(event: int, at: Vector3, radius: float) -> void:
		if event == WorldHost.NOISE_DOOR_SLAM:
			slams.append(Vector4(at.x, at.y, at.z, radius)))
	await _face(door.opening_center(), facing, SLAM_RUN_FROM)
	var pressed: Array[bool] = [false]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		MechanicsRig.run_input(input, false)
		var near := session.context.player.global_position.distance_to(door.opening_center()) < SLAM_PRESS_WITHIN
		input.interact_pressed = near and not pressed[0]
		pressed[0] = pressed[0] or input.interact_pressed)
	for i in RUN_FRAMES:
		await get_tree().physics_frame
		if not slams.is_empty():
			break
	await wait_physics_frames(2)
	MechanicsRig.drive(session, Callable())
	assert_eq(slams.size(), 1, "один хлопок")
	if slams.size() == 1:
		assert_eq(slams[0].w, 8.0, "хлопок слышен на 8 м")
		var at := Vector3(slams[0].x, slams[0].y, slams[0].z)
		var center := door.opening_center()
		assert_almost_eq(Vector2(at.x, at.z), Vector2(center.x, center.z), Vector2(0.01, 0.01), "из середины проёма")


func _door(id: String) -> Door:
	for door in session.level.doors():
		if door.content_id == id:
			return door
	fail_test("двери %s нет на полигоне" % id)
	return null


## Дверь площадки: петля в `hinge`, лицом к +Z, зарегистрирована в мире и в выборе фокуса.
func _rig_door(id: String, hinge: Vector3) -> Door:
	var door := DOOR_SCENE.instantiate() as Door
	door.content_id = id
	session.level.add_child(door)
	door.global_position = hinge
	door.frame_depth = PAIR_FRAME
	door.size = Vector2(PAIR_WIDTH, PAIR_HEIGHT)
	assert_true(door.bind_context(session.context), "мир принял %s" % id)
	return door


## Герой в `distance` м от `center` по `facing`, лицом к `center`, стоит несколько кадров.
func _face(center: Vector3, facing: Vector3, distance: float) -> void:
	MechanicsRig.drive(session, Callable())
	var flat := Vector3(facing.x, 0.0, facing.z).normalized()
	var player := session.context.player
	for i in MechanicsRig.SETTLE_FRAMES:
		player.place_at(center + flat * distance)
		player.rotation.y = atan2(flat.x, flat.z)
		await get_tree().physics_frame
	await get_tree().physics_frame


func _press_f() -> void:
	var calls: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.interact_pressed = calls[0] == 0
		calls[0] += 1)
	await SceneHelpers.frames(get_tree(), MechanicsRig.CORE_APPLY_FRAMES)
	MechanicsRig.drive(session, Callable())
