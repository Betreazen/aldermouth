class_name Guard
extends CharacterBody3D
## Охранник — агент мира ядра («Такт»). Решает ядро: восприятие и мозг считаются в такте
## `WorldHost`. Охранник только исполняет команду агента (`WorldHost.agent_command`): путь по
## навигационной сетке (со ступенями — `_step_up`), поворот, значок тревоги, падение тела. В начале
## кадра он отдаёт миру позу, глаза, «дошёл до цели» и точку тела (`report_pose`, пакет поз).
##
## Появляется через `AgentSpawned`: `Main` просит мир создать агента (`request_spawn`), событие
## связывает узел с ним (`bind_agent`). Падает по `AgentDown` (`receive_takedown`).

## Охранник схватил нарушителя.
signal caught_intruder(guard: Guard)
## Охранник устранён.
signal incapacitated(guard: Guard)

## Ключ профиля поведения (`guards.behaviours.<профиль>`): дистанция «точка маршрута достигнута».
## Профиль архетипа находит GuardTuningPaths; полные пути проверяет test_config_paths.gd.
const ARRIVE_DISTANCE_KEY := "arrive_distance"
## Радиус и рост агента навигации — числа, с которыми запечён навмеш уровня (`guards.toml
## [navigation]`). Путь агента задаёт навмеш, а не эти поля: они влияют на запекание, агенту их
## дают, чтобы избегание и отладка видели того же охранника. В `guard.tscn` их нет.
const AGENT_RADIUS_PATH := "guards.navigation.agent_radius"
const AGENT_HEIGHT_PATH := "guards.navigation.agent_height"
## Заметность тела для восприятия.
const BODY_EXPOSURE := 1.0

## Архетип из guards.toml: профиль восприятия и поведения.
@export var archetype: StringName = &"guard"
@export var patrol_route: PatrolRoute
## Материал одежды: его цвет перекрашивает костюм и отличает архетипы на глаз. Пусто — мундир архетипа.
@export var coat: Material
## Устранение этого персонажа — цель миссии.
@export var is_mission_target: bool = false
## Id охранника из данных уровня (`placement.toml`); пусто у охраны, расставленной в сцене (тогда
## в мире охранник известен по имени узла).
@export var content_id: String = ""
## Ключ на поясе (`[[keys]]`); пусто — без ключа.
@export var key: String = ""
## Слои навигации сверх общего: бит ключа — путь через запертую им дверь.
@export_flags_3d_navigation var extra_navigation_layers: int = 0

@onready var _eyes: Node3D = %Eyes
@onready var _nav: NavigationAgent3D = %Agent
@onready var _body_points: PerceptionPoints = %BodyTarget
@onready var _visual: GuardVisual = %Visual
@onready var _collision: CollisionShape3D = %Collision
@onready var _indicator: AwarenessIndicator = %Indicator
## Капсула тела: её радиус и рост — тело для проверки ступени (`_step_up`).
@onready var _body_shape := _collision.shape as CapsuleShape3D

var _context: GameContext
## Индекс агента в мире ядра; −1 — ещё не связан.
var _agent: int = -1
## Команда агента этого кадра (`WorldHost.agent_command`).
var _command: Dictionary = {}
## Дистанция «точка маршрута достигнута» из профиля поведения архетипа; обновляется после reload.
var _arrive_distance: float = 0.0
var _incapacitated: bool = false
var _has_nav_target: bool = false
var _nav_target: Vector3 = Vector3.ZERO
## Тела, которые не мешают подъёму на ступень: сам охранник.
var _step_exclude: Array[RID] = []


func _ready() -> void:
	# без мундира в узле — мундир архетипа `res://materials/<архетип>_coat.tres`, если он есть.
	# Так одинаково одеты и охрана спавнера, и охрана, расставленная в сценах.
	if coat == null:
		var archetype_coat := "res://materials/%s_coat.tres" % archetype
		if ResourceLoader.exists(archetype_coat):
			coat = load(archetype_coat)
	if coat != null:
		_visual.apply_coat(coat)
	if _body_shape == null:
		push_error("Охранник %s: форма тела не капсула — подъёма на ступени не будет" % get_path())
	_step_exclude = [get_rid()]
	set_physics_process(false)  # До связи с агентом исполнять нечего.


func bind_context(ctx: GameContext) -> void:
	_context = ctx
	_refresh_tuning()
	_nav.radius = ctx.config.value(AGENT_RADIUS_PATH)
	_nav.height = ctx.config.value(AGENT_HEIGHT_PATH)
	_nav.navigation_layers |= extra_navigation_layers
	_nav.link_reached.connect(_on_link_reached)
	ctx.config.reloaded.connect(_refresh_tuning)
	ctx.events.agent_down.connect(_on_agent_down)


## Имя охранника в мире: id из данных уровня или имя узла (охрана, расставленная в сцене).
func content_key() -> String:
	return content_id if not content_id.is_empty() else String(name)


## Просит мир создать агента в позе узла с маршрутом `patrol_route`. Узел связывается с агентом по
## событию `AgentSpawned` (`bind_agent`). `false` — мир отказал (ошибка уже в логе).
func request_spawn(world: WorldHost) -> bool:
	var points := PackedVector3Array()
	var waits := PackedFloat32Array()
	var facings := PackedVector2Array()
	if patrol_route != null:
		for point in patrol_route.points():
			points.append(point.global_position)
			waits.append(point.wait_seconds)
			facings.append(point.facing)
	var agent := world.spawn_agent(content_key(), archetype, global_position, -global_basis.z, points, waits, facings)
	if agent < 0:
		push_error("Охранник %s: мир не создал агента, проверьте архетип «%s» и id" % [get_path(), archetype])
		return false
	# Ключ на поясе — в мире: запертую дверь ядро открывает только охраннику с её ключом. Отказ —
	# мир негоден (агент уже создан, но без ключа): `Main` не запускает уровень.
	if not key.is_empty() and not world.give_key(agent, key):
		push_error("Охранник %s: мир не принял ключ «%s»" % [get_path(), key])
		return false
	return true


## Связь с агентом мира (по событию `AgentSpawned`).
func bind_agent(agent: int) -> void:
	_agent = agent
	set_physics_process(not _incapacitated)


## Индекс агента в мире ядра; −1 — не связан.
func agent_index() -> int:
	return _agent


## Пакет поз (`WorldPoses`, до такта мира): поза, глаза, «навигация дошла до цели прошлой команды»
## и точка тела. Точку тела охранник отдаёт всегда: целью восприятия она становится, когда ядро
## выведет агента из строя, — в том же такте, до того как узел узнает об этом.
func report_pose(world: WorldHost) -> void:
	if _agent < 0:
		return
	if not _incapacitated:
		var reached := _has_nav_target and _nav.is_navigation_finished()
		world.report_agent_pose(_agent, global_position, -global_basis.z, chest_position(),
			_eyes.global_position, -_eyes.global_basis.z, reached)
	_body_points.report(world, _agent, BODY_EXPOSURE)


func _physics_process(delta: float) -> void:
	if _incapacitated:
		return
	_command = _context.world.agent_command(_agent)
	if _command["catch"]:
		caught_intruder.emit(self)

	var speed: float = _command["speed"]
	var direction := _steer(_command["move_to"])
	velocity.x = direction.x * speed
	velocity.z = direction.z * speed
	if is_on_floor():
		_step_up(delta)
	else:
		velocity += get_gravity() * delta
	move_and_slide()
	_turn(delta, direction, _command["look_at"], _command["turn_speed"])
	_indicator.show_awareness(awareness_code(), _command["suspicion"])


## Ступень по ходу: ядро решает, на сколько поднять тело перед `move_and_slide()` (как у игрока).
## Охранник шагает на любой перепад, который связывает навмеш охраны: сам
## `move_and_slide()` на подступёнок не шагает, и путь навмеша упирался бы в ступень или в боковую
## грань пандуса у его низа.
## Вниз тело сходит падением под гравитацией: спуска со ступени, как у игрока, охране не нужно.
func _step_up(delta: float) -> void:
	var motion := Vector3(velocity.x, 0.0, velocity.z) * delta
	if motion.is_zero_approx() or _body_shape == null:
		return
	var lift := _context.traversal.plan_agent_step_up(self, global_position, motion,
		_body_shape.radius, _body_shape.height, _step_exclude)
	if lift > 0.0:
		global_position.y += lift


## Можно ли устранить этого охранника из точки `attacker` — одна проверка тихого убийства, то же
## правило, что у выбора жертвы игроком (ядро, `takedown::check`): досягаемость, луч «грудь —
## грудь», тревога, «со спины», место для позы.
func can_be_taken_down_from(attacker: Vector3) -> bool:
	if _incapacitated or _context == null or _context.player == null:
		return false
	var takedown := _context.player.ability(WorldHost.ABILITY_TAKEDOWN) as TakedownAbility
	return takedown != null and takedown.can_take_down(self, attacker)


func is_incapacitated() -> bool:
	return _incapacitated


## Грудь охранника: от неё игрок проверяет, что между ними нет стены.
func chest_position() -> Vector3:
	return _collision.global_position


## Глаза: откуда охранник видит, слышит и кричит.
func eyes_position() -> Vector3:
	return _eyes.global_position


func eyes_forward() -> Vector3:
	return -_eyes.global_basis.z


## Состояние тревоги из команды кадра (`WorldHost.AWARENESS_*`).
func awareness_code() -> int:
	return int(_command.get("awareness", WorldHost.AWARENESS_UNAWARE))


## Падение тела: исполнение `AgentDown`. Решение принимает ядро; прямой вызов — только показ (тесты
## анимации), мир о нём не знает.
func receive_takedown() -> void:
	if _incapacitated:
		return
	_incapacitated = true
	velocity = Vector3.ZERO
	_collision.set_deferred(&"disabled", true)
	_indicator.hide()
	_collapse()
	incapacitated.emit(self)


func _on_agent_down(agent: int, _kind: int, _cause: int, _by: int) -> void:
	if agent == _agent:
		receive_takedown()


## Настройки архетипа: дистанция прихода и вид. Капюшон из данных главнее `show_hood` сцены:
## так правило архетипа действует и на охрану, расставленную в сценах.
func _refresh_tuning() -> void:
	var behaviour := GuardTuningPaths.behaviour(_context.config, archetype)
	if behaviour.is_empty():
		return  # Нет архетипа: об ошибке скажет мир при создании агента (`request_spawn`).
	_arrive_distance = behaviour[ARRIVE_DISTANCE_KEY]
	_visual.set_hood(GuardTuningPaths.hood(_context.config, archetype))


## Направление шага по навигационной сетке к цели команды (без вертикали) или ноль.
func _steer(move_to: Variant) -> Vector3:
	if move_to == null:
		_has_nav_target = false
		return Vector3.ZERO
	var target: Vector3 = move_to
	if not _has_nav_target or _nav_target.distance_to(target) > _arrive_distance:
		_nav_target = target
		_nav.target_position = target
		_has_nav_target = true
	if _nav.is_navigation_finished():
		return Vector3.ZERO
	var offset := _nav.get_next_path_position() - global_position
	offset.y = 0.0
	return offset.normalized() if offset.length_squared() > 0.0 else Vector3.ZERO


## Дошёл до связи навигации двери: просит ядро открыть её. Решает и закрывает ядро
## (`World.doors`); открытой двери команда продлевает таймер.
func _on_link_reached(details: Dictionary) -> void:
	var link := details.get("owner") as Node
	var door := link.get_parent() as Door if link != null else null
	if door == null or _agent < 0:
		return
	if not _context.world.push(WorldCommands.open_door(_agent, door.content_id)):
		# Мир уже написал причину в журнал (один раз на вид ошибки); здесь — кто и у какой двери.
		push_error("Охранник %s: мир не принял команду открыть дверь «%s»" % [get_path(), door.content_id])


func _turn(delta: float, move_direction: Vector3, look_at: Variant, turn_speed: float) -> void:
	var look := move_direction
	if look_at != null:
		look = (look_at as Vector3) - global_position
	look.y = 0.0
	if look.length_squared() <= 0.0:
		return
	var target_yaw := atan2(-look.x, -look.z)
	# Угол считается в мировых координатах, поэтому и поворот — в мировых (родитель может быть повёрнут).
	global_rotation.y = rotate_toward(global_rotation.y, target_yaw, deg_to_rad(turn_speed) * delta)


## Тело падает анимацией смерти; точка тела для восприятия следует за костью (см. GuardVisual).
func _collapse() -> void:
	_visual.play_death()
	set_physics_process(false)
