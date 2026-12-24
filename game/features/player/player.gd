class_name Player
extends CharacterBody3D
## Игрок: тело, камера и показ. Решения кадра принимает мир ядра («Такт»): до движения
## тела `WorldHost.player_step` (режим, шаг модели передвижения, прибытие рывка), после —
## `WorldHost.report_player_pose` (шумы тела, телепорт, тихое убийство, заметность). Здесь только
## исполнение: `move_and_slide`, ступени, форма тела, поворот, камера, сигналы. Способности —
## дочерние узлы с `ability_id`: игрок передаёт им итог кадра и не знает их поимённо.
##
## Числа берутся из настроек через GameContext; в сцене — только структура и размеры-заглушки,
## которые перезаписываются настройками при bind_context().

## Несмертельное падение (с `fall_damage.min_height`): `severity` в (0, 1). Здоровья пока нет (K44) —
## сигнал ждёт его.
signal fall_hurt(severity: float)
## Смертельное падение (с `fall_damage.lethal_height`). Пока это провал миссии; по правилу — откат к
## последнему сохранению, когда появятся сохранения.
signal fell_to_death

## Пути настроек, которые читает игрок (проверяет test_config_paths.gd).
const BODY_RADIUS_PATH := "player.body.radius"
const STAND_HEIGHT_PATH := "player.body.stand_height"
const CROUCH_HEIGHT_PATH := "player.body.crouch_height"
const STAND_EYE_HEIGHT_PATH := "player.body.stand_eye_height"
const CROUCH_EYE_HEIGHT_PATH := "player.body.crouch_eye_height"
const LEAN_DISTANCE_PATH := "player.camera.lean_distance"
const SNAP_DOWN_PATH := "player.steps.snap_down"
const FLOOR_MIN_NORMAL_Y_PATH := "abilities.ledge.floor_min_normal_y"
const HINT_SEEN_SECONDS_PATH := "player.hints.seen_seconds"
## Заметность цели восприятия игрока до его первого кадра.
const INITIAL_EXPOSURE := 1.0
## Подсказка в висе на краю уступа.
const HANG_PROMPT := &"HUD_PROMPT_CLIMB"
## Надпись обучения: при первом приседе у края, с которого можно спуститься в вис.
const LOWER_HINT := &"HUD_HINT_LOWER_TO_HANG"

## Какая клавиша устранения нажата в событии (`takedown_press_of`).
enum TakedownPress { NONE, ATTACK, KNOCKOUT }

@onready var camera: FirstPersonCamera = %Head
@onready var perception_target: PerceptionPoints = %Target
@onready var _collision: CollisionShape3D = %Collision
@onready var _sample_head: Node3D = $Target/Head
@onready var _sample_chest: Node3D = $Target/Chest
@onready var _sample_feet: Node3D = $Target/Feet

var context: GameContext
## Ощущения камеры (Rust): покачивание, проседание, поле зрения, крен, высота глаз.
var view_feel: ViewFeel
## Источник ввода: по умолчанию живой ввод, в тестах и повторах — подменённый.
var input_source: Callable = PlayerInput.sample
## Заметность занятия на этом кадре (ядро): уходит в цель восприятия игрока. До первого кадра —
## `INITIAL_EXPOSURE`.
var perception_exposure: float = INITIAL_EXPOSURE
## Итог последнего шага игрока (отладка, тесты: походка, радиусы шумов шага).
var last_step: PlayerStepView

## Способности по `ability_id` (`WorldHost.ABILITY_*`): дочерние узлы сцены игрока.
var _abilities: Dictionary = {}
## Режим игрока после последнего кадра (`WorldHost.PLAYER_*`).
var _mode: int = WorldHost.PLAYER_GROUND
## Тело — цилиндр: плоское дно стоит на кромке ступени как на полу (капсула скатывается с кромок).
var _shape: CylinderShape3D
## Размеры тела и выглядывание из настроек, закэшированные до следующего reload.
var _body_radius: float = 0.0
var _stand_height: float = 0.0
var _crouch_height: float = 0.0
var _stand_eye_height: float = 0.0
var _crouch_eye_height: float = 0.0
var _lean_distance: float = 0.0
var _crouched: bool = false
var _controls_enabled: bool = true
var _prompt: StringName = &""
var _prompt_dimmed: bool = false
## Нажатия устранения из событий с прошлого кадра (`_unhandled_input`).
var _pending_attack: bool = false
var _pending_knockout: bool = false
## Первый кадр после снятия паузы: нажатия устранения в нём не считаются.
var _just_unpaused: bool = false
## Надпись спуска в вис была на экране в прошлом кадре: держится, пока герой в приседе у края.
var _lower_hint_on: bool = false
## Сколько секунд надпись спуска на экране подряд; увиденной считается с `_hint_seen_seconds`.
var _lower_hint_time: float = 0.0
var _hint_seen_seconds: float = 0.0
var _lean_query: PhysicsRayQueryParameters3D = PhysicsRayQueryParameters3D.new()
## Плавный поворот тела (к уступу, к жертве): откуда, куда, сколько прошло и сколько длится.
var _turn_from: float = 0.0
var _turn_to: float = 0.0
var _turn_elapsed: float = 0.0
var _turn_duration: float = 0.0
## На сколько поворот сдвинул рысканье в последнем физическом кадре (для сглаживания камерой).
var _turn_step: float = 0.0
## Скачок по высоте от ступени или прилипания к полу за этот кадр (камера сглаживает его).
var _vertical_snap: float = 0.0
## Событие слоя ощущений камеры этого кадра.
var _feel_event: int = ViewFeel.EVENT_NONE
var _feel_event_value: float = 0.0


## `p_input_source` — функция без аргументов, возвращающая PlayerInput; пустая — живой ввод.
func bind_context(ctx: GameContext, p_input_source: Callable = Callable()) -> void:
	context = ctx
	if p_input_source.is_valid():
		input_source = p_input_source
	view_feel = ViewFeel.create(ctx.config)

	_shape = _collision.shape as CylinderShape3D
	ctx.config.reloaded.connect(_apply_tuning)
	_apply_tuning()

	ctx.world.bind_player(self, ctx.traversal.geometry_mask, ctx.traversal.body_mask, exclusions())
	_collect_abilities()
	_lean_query.exclude = exclusions()
	camera.snap_to_body()
	Input.mouse_mode = Input.MOUSE_MODE_CAPTURED


func _apply_tuning() -> void:
	var config := context.config
	_body_radius = config.value(BODY_RADIUS_PATH)
	_stand_height = config.value(STAND_HEIGHT_PATH)
	_crouch_height = config.value(CROUCH_HEIGHT_PATH)
	_stand_eye_height = config.value(STAND_EYE_HEIGHT_PATH)
	_crouch_eye_height = config.value(CROUCH_EYE_HEIGHT_PATH)
	_lean_distance = config.value(LEAN_DISTANCE_PATH)
	_hint_seen_seconds = config.value(HINT_SEEN_SECONDS_PATH)
	camera.configure(config, self, view_feel)
	_shape.radius = _body_radius
	# Одна правда о том, что такое пол, — для движка и для ядра. Прилипание к полу держит тело на
	# ступенях при спуске.
	var floor_min_normal_y: float = config.value(FLOOR_MIN_NORMAL_Y_PATH)
	floor_max_angle = acos(floor_min_normal_y)
	floor_snap_length = config.value(SNAP_DOWN_PATH)
	floor_constant_speed = true
	apply_stance(_crouched, true)


## Дочерние узлы-способности (`PlayerAbility`) по `ability_id`.
func _collect_abilities() -> void:
	_abilities.clear()
	for child in get_children():
		var node := child as PlayerAbility
		if node != null:
			_abilities[node.ability_id()] = node
			node.bind(self)


## Узел способности по `ability_id` (`WorldHost.ABILITY_*`); null — такой способности нет.
func ability(id: int) -> PlayerAbility:
	return _abilities.get(id)


## Нажатие устранения из события, дошедшего до игры: ЛКМ (`attack`) — убить, V
## (`knockout`) — оглушить, только при захваченной мыши. Клик, возвращающий захват, и нажатия при
## свободной мыши (меню, отладка) — `NONE`. Клики по интерфейсу сюда не доходят: их съедает GUI.
static func takedown_press_of(event: InputEvent, captured: bool) -> TakedownPress:
	if not captured or event.is_echo():
		return TakedownPress.NONE
	if event.is_action_pressed(InputActions.ATTACK):
		return TakedownPress.ATTACK
	if event.is_action_pressed(InputActions.KNOCKOUT):
		return TakedownPress.KNOCKOUT
	return TakedownPress.NONE


func _unhandled_input(event: InputEvent) -> void:
	var captured := Input.mouse_mode == Input.MOUSE_MODE_CAPTURED
	var press := takedown_press_of(event, captured)
	_pending_attack = _pending_attack or press == TakedownPress.ATTACK
	_pending_knockout = _pending_knockout or press == TakedownPress.KNOCKOUT
	if event is InputEventMouseMotion and captured and _controls_enabled:
		camera.apply_look((event as InputEventMouseMotion).screen_relative, self)
	elif event is InputEventMouseButton and (event as InputEventMouseButton).pressed and not captured:
		# Клик возвращает захват мыши и больше ничего не делает: устранением он не считается.
		Input.mouse_mode = Input.MOUSE_MODE_CAPTURED
	elif event.is_action_pressed(InputActions.RELEASE_MOUSE):
		Input.mouse_mode = Input.MOUSE_MODE_VISIBLE


## Снятие паузы (кнопка «Продолжить» или Esc): в ближайшем кадре устранения нет, даже если мышь уже
## захвачена.
func _notification(what: int) -> void:
	if what == NOTIFICATION_UNPAUSED:
		_just_unpaused = true


## Нажатия устранения этого кадра: из ввода (стенд, запись) и из событий игры; в кадре снятия паузы и
## без управления — никаких.
func _gate_takedown(input: PlayerInput) -> void:
	var allowed := _controls_enabled and not _just_unpaused
	input.attack_pressed = allowed and (input.attack_pressed or _pending_attack)
	input.knockout_pressed = allowed and (input.knockout_pressed or _pending_knockout)
	_pending_attack = false
	_pending_knockout = false
	_just_unpaused = false


## Кадр игрока — до такта мира (`process_physics_priority` −3, `WorldHost` — −2).
func _physics_process(delta: float) -> void:
	if context == null:
		return
	var input: PlayerInput = input_source.call() if _controls_enabled else PlayerInput.idle()
	_gate_takedown(input)
	_advance_turn(delta)
	var step := context.world.player_step(_step_input(input), delta)
	last_step = step
	_execute(step, delta)

	var report := context.world.report_player_pose(global_position, camera.eye_position(), camera.aim_direction(), delta)
	_apply_cues(report.has_velocity, report.velocity, report.has_turn, report.turn_direction,
		report.turn_duration, report.reset_lean)
	if report.has_fov_kick:
		camera.kick_fov(report.fov_kick_deg, report.fov_kick_time)
	_mode = report.mode
	for node: PlayerAbility in _abilities.values():
		node.show_report(report)

	_update_view(delta, input, step)
	perception_exposure = report.exposure
	perception_target.report(context.world, WorldHost.PLAYER_TARGET, perception_exposure)
	_interact(input)
	_update_prompt(delta)


## Объект в фокусе и F: после отчёта тела — по глазам и взгляду этого кадра. F
## только взаимодействует, устранение — на ЛКМ и V. Команда уходит в такт этого же кадра.
func _interact(input: PlayerInput) -> void:
	var interaction := context.interaction
	if interaction == null:
		return
	var space := get_world_3d().direct_space_state
	interaction.update(space, camera.eye_position(), camera.aim_direction(), exclusions())
	if input.interact_pressed:
		interaction.interact()


## Режим игрока (`WorldHost.PLAYER_*`).
func mode() -> int:
	return context.world.player_mode()


func is_crouching() -> bool:
	return context.world.player_crouching()


func is_sliding() -> bool:
	return context.world.player_sliding()


## Переносит игрока в точку без интерполяции (спавн, тесты, отладка).
func place_at(feet: Vector3) -> void:
	global_position = feet
	velocity = Vector3.ZERO
	context.world.reset_player_motion(true)
	reset_physics_interpolation()
	camera.snap_to_body()


## Направление движения в мире по вводу (без вертикали, длина ≤ 1).
func wish_direction(move: Vector2) -> Vector3:
	var direction := global_basis * Vector3(move.x, 0.0, move.y)
	direction.y = 0.0
	return direction.limit_length(1.0)


func exclusions() -> Array[RID]:
	return [get_rid()]


func can_stand() -> bool:
	return context.traversal.body_fits(self, global_position, false, exclusions())


func chest_position() -> Vector3:
	return _sample_chest.global_position


## Плавно поворачивает тело по горизонтали к направлению `direction` за `duration` секунд.
## Поворот идёт в физическом кадре; камера сглаживает его между кадрами по `_turn_step`.
func turn_towards(direction: Vector3, duration: float) -> void:
	var flat := Vector3(direction.x, 0.0, direction.z)
	if flat.length_squared() <= 0.0:
		return
	var target_yaw := atan2(-flat.x, -flat.z)
	_turn_from = rotation.y
	_turn_to = rotation.y + wrapf(target_yaw - rotation.y, -PI, PI)
	_turn_elapsed = 0.0
	_turn_duration = duration


func _advance_turn(delta: float) -> void:
	_turn_step = 0.0
	if _turn_duration <= 0.0:
		return
	_turn_elapsed = minf(_turn_elapsed + delta, _turn_duration)
	var yaw := lerpf(_turn_from, _turn_to, smoothstep(0.0, _turn_duration, _turn_elapsed))
	_turn_step = yaw - rotation.y
	rotation.y = yaw
	if _turn_elapsed >= _turn_duration:
		_turn_duration = 0.0


## Меняет форму тела и точки видимости под стойку. `force` — применить даже без смены стойки.
func apply_stance(crouched: bool, force: bool = false) -> void:
	if crouched == _crouched and not force:
		return
	_crouched = crouched
	var height := _crouch_height if crouched else _stand_height
	_shape.height = height
	_collision.position.y = height * 0.5
	_sample_head.position.y = _crouch_eye_height if crouched else _stand_eye_height
	_sample_chest.position.y = height * 0.5
	_sample_feet.position.y = _body_radius


## Тихое убийство по сценарию (тесты, отладка): игрок подтягивается в позу `pose` и поворачивается к
## `face`, жертву ядро выводит из строя в ближайшем такте (`AgentDown`) и шумит падением тела и
## устранением. Своё устранение игрок решает в ядре по нажатию.
func start_takedown(guard: Guard, pose: Vector3, face: Vector3) -> void:
	if guard.agent_index() < 0:
		push_error("Устранение: охранник %s не связан с агентом мира" % guard.get_path())
		return
	context.world.player_start_takedown(guard.agent_index(), global_position, pose, face)


## Отключает управление насовсем (миссия окончена).
func disable_controls() -> void:
	_controls_enabled = false
	context.world.lock_player()


## Вход шага: ввод этого кадра и тело на его начало. Новый объект на кадр — поля прошлого кадра не
## переживают его.
func _step_input(input: PlayerInput) -> PlayerStepInput:
	var frame := PlayerStepInput.new()
	frame.wish_dir = wish_direction(input.move)
	frame.move_input = input.move
	frame.facing = -global_basis.z
	frame.run = input.run
	frame.slow = input.slow
	frame.crouch = input.crouch
	frame.jump_pressed = input.jump_pressed
	frame.jump_held = input.jump_held
	frame.forward_pressed = input.forward_pressed
	frame.blink_held = input.blink_held
	frame.attack_pressed = input.attack_pressed
	frame.knockout_pressed = input.knockout_pressed
	var on_floor := is_on_floor()
	frame.feet = global_position
	frame.velocity = velocity
	frame.on_floor = on_floor
	frame.floor_normal = get_floor_normal() if on_floor else Vector3.UP
	return frame


## Исполняет итог шага: движение тела, перемены входа в режим и прибытия, форма тела, ощущения,
## последствия приземления.
func _execute(step: PlayerStepView, delta: float) -> void:
	match step.motion:
		WorldHost.MOTION_WALK:
			_walk(step, delta)
		WorldHost.MOTION_PLACE:
			# Путь уже проверен ядром: тело переносится напрямую, без скольжения по коллизиям.
			global_position = step.feet
		WorldHost.MOTION_DRIFT:
			velocity = step.motion_velocity
			move_and_slide()
	_apply_cues(step.has_velocity, step.velocity, step.has_turn, step.turn_direction,
		step.turn_duration, step.reset_lean)
	apply_stance(step.crouching)
	if step.feel_event != ViewFeel.EVENT_NONE:
		_feel_event = step.feel_event
		_feel_event_value = step.feel_value
	_report_landing(step.fall_damage, step.fall_severity)


## Шаг модели передвижения: скорость в тело, ступень перед `move_and_slide()` и спуск со ступени
## после — правила ступеней считает ядро (`TraversalSolver.plan_step_up` / `plan_step_down`).
func _walk(step: PlayerStepView, delta: float) -> void:
	velocity = step.motion_velocity
	var was_on_floor := step.was_on_floor
	var start_y := global_position.y
	if was_on_floor and velocity.y <= 0.0:
		_step_up(delta, step.crouching)
	move_and_slide()
	if was_on_floor and not is_on_floor() and velocity.y <= 0.0:
		_step_down(delta, step.crouching)
	apply_stance(step.crouching)
	# Скачок по высоте, которого нет в скорости: ступень вверх или спуск со ступени вниз.
	if was_on_floor and is_on_floor():
		_vertical_snap = (global_position.y - start_y) - velocity.y * delta


## Ступень впереди по ходу движения: ядро решает, на сколько поднять тело перед move_and_slide().
func _step_up(delta: float, crouching: bool) -> void:
	var motion := Vector3(velocity.x, 0.0, velocity.z) * delta
	if motion.is_zero_approx():
		return
	var lift := context.traversal.plan_step_up(self, global_position, motion, crouching, exclusions())
	if lift > 0.0:
		global_position.y += lift


## Тело сошло с кромки ступени: ядро решает, ступень ли это (опуститься) или обрыв (падать).
func _step_down(delta: float, crouching: bool) -> void:
	var motion := Vector3(velocity.x, 0.0, velocity.z) * delta
	var drop := context.traversal.plan_step_down(self, global_position, motion, crouching, exclusions())
	if drop <= 0.0:
		return
	global_position.y -= drop
	velocity.y = 0.0
	apply_floor_snap()


## Перемены тела и камеры от входа в режим, прибытия и начала устранения (решение ядра).
func _apply_cues(has_velocity: bool, new_velocity: Vector3, has_turn: bool, turn_direction: Vector3,
		turn_duration: float, reset_lean: bool) -> void:
	if has_velocity:
		velocity = new_velocity
	if has_turn:
		turn_towards(turn_direction, turn_duration)
	if reset_lean:
		camera.reset_lean()


## Последствия приземления по решению ядра (`WorldHost.FALL_*`). Высота падения считается от
## вершины свободного падения: телепорт, подъём и вис её обнуляют, поэтому рывок вниз — не падение.
func _report_landing(fall_damage: int, severity: float) -> void:
	if fall_damage == WorldHost.FALL_HURT:
		fall_hurt.emit(severity)
	elif fall_damage == WorldHost.FALL_LETHAL:
		# Отложенно: обработчик (провал миссии) меняет состояние игрока, а сейчас идёт его кадр.
		fell_to_death.emit.call_deferred()


func _update_view(delta: float, input: PlayerInput, step: PlayerStepView) -> void:
	# Ощущения от скорости — только когда тело двигала модель передвижения (не рывок и не подъём).
	var local_velocity := global_basis.inverse() * velocity if step.motor_stepped else Vector3.ZERO
	view_feel.step(step, is_on_floor(), local_velocity, _vertical_snap, _feel_event, _feel_event_value, delta)
	var lean := input.lean if _mode == WorldHost.PLAYER_GROUND else 0.0
	camera.update_view(delta, lean, _lean_limits(), view_feel, _turn_step)
	_vertical_snap = 0.0
	_feel_event = ViewFeel.EVENT_NONE
	_feel_event_value = 0.0


## Сколько места для выглядывания влево (x) и вправо (y), чтобы камера не ушла в стену.
func _lean_limits() -> Vector2:
	var space := get_world_3d().direct_space_state
	var origin := camera.global_position
	var reach := _lean_distance + _body_radius
	_lean_query.collision_mask = context.traversal.geometry_mask
	return Vector2(
		_free_distance(space, origin, -global_basis.x, reach),
		_free_distance(space, origin, global_basis.x, reach),
	)


func _free_distance(space: PhysicsDirectSpaceState3D, origin: Vector3, direction: Vector3, reach: float) -> float:
	_lean_query.from = origin
	_lean_query.to = origin + direction * reach
	var hit := space.intersect_ray(_lean_query)
	if hit.is_empty():
		return reach
	return maxf(0.0, origin.distance_to(hit["position"] as Vector3) - _body_radius)


## Подсказка: вис — «подняться», способности — своя подсказка (действие важнее пояснения), ниже —
## надпись обучения, затем объект в фокусе (дверь: «Открыть», «Закрыть», «Заперто»). Готовое
## устранение важнее двери: у них разные клавиши, а строка подсказки до М19 одна. Надпись
## яркая: это обучение, а не пояснение отказа, поэтому тусклое пояснение способности её не
## вытесняет. Увиденной она считается, пробыв на экране `player.hints.seen_seconds`.
func _update_prompt(delta: float) -> void:
	var key := HANG_PROMPT if _mode == WorldHost.PLAYER_HANG else _lower_hint_key()
	var dimmed := false
	if key.is_empty() and context.interaction != null:
		key = context.interaction.prompt_key()
		dimmed = context.interaction.prompt_dimmed()
	for node: PlayerAbility in _abilities.values():
		var own := node.prompt_key()
		if own.is_empty():
			continue
		if not node.prompt_dimmed():
			key = own
			dimmed = false
		elif key.is_empty():
			key = own
			dimmed = true
	_lower_hint_on = key == LOWER_HINT
	_lower_hint_time = _lower_hint_time + delta if _lower_hint_on else 0.0
	if _lower_hint_time >= _hint_seen_seconds:
		context.shown_hints[LOWER_HINT] = true
	if key != _prompt or dimmed != _prompt_dimmed:
		_prompt = key
		_prompt_dimmed = dimmed
		context.show_prompt(key, dimmed)


## Надпись спуска в вис: один раз за миссию, пока герой на полу в приседе у края, с которого
## можно спуститься (край ищет ядро: за спиной или впереди). Надпись на экране держится, пока
## условие не ушло; увиденной она считается в `_update_prompt`.
func _lower_hint_key() -> StringName:
	var near: bool = (_lower_hint_on or not context.shown_hints.has(LOWER_HINT)) \
		and _mode == WorldHost.PLAYER_GROUND and is_on_floor() and is_crouching() \
		and context.traversal.can_lower_to_hang(self, global_position, -global_basis.z, exclusions())
	return LOWER_HINT if near else &""
