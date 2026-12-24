class_name StealthProbe
extends RefCounted
## Проба эталонных тестов стелса (М1): единственное место, которое знает API восприятия.
##
## Сценарии говорят только словарём пробы (осведомлённость, «услышал», крик, шум по смыслу). При
## переносе восприятия в ядро (М15) меняется проба, а сценарии и числа эталона остаются.
##
## Стенд — `stealth_stand.tscn`, грузится через `SceneFlow.start_scene`. Время меряется в физических
## кадрах и переводится в секунды по `physics_ticks_per_second`: шаг физики фиксирован, замер не
## зависит от скорости машины.

## Осведомлённость охранника на языке сценариев.
enum Awareness { CALM, SUSPICIOUS, ALERTED, SEARCHING }
## Шум по смыслу. Перевод в вид шума игры — внутри пробы (`_NOISE_KINDS`).
enum NoiseKind {
	FOOTSTEP,  ## шаг игрока, минорный
	LANDING,  ## приземление, минорный
	TAKEDOWN,  ## устранение, мажорный
}

const STAND_SCENE := "res://tests/support/stealth_stand.tscn"
const SETTLE_FRAMES := 10
## Переменная окружения: сдвиг стартовых кадров (фаза круга обновления датчиков).
const PHASE_ENV := "STEALTH_PHASE_OFFSET"
## Архетип охранников стенда.
const GUARD_ARCHETYPE := &"guard"

# --- Геометрия сценариев ---------------------------------------------------------------------------
## Стоянка игрока: вне зрения и слуха обоих охранников стенда.
const PARK := Vector3(-25.0, 0.0, 25.0)
## Откуда игрок идёт при замере шагов: дальше дальности шагов и зрения от обоих охранников.
const STEP_TRACK_START := Vector3(-25.0, 0.0, -25.0)
## Сколько идти при замере шагов, с: скорость успевает выйти на постоянную.
const STEP_TRACK_SECONDS := 2.5
## Насколько за пределом дальнего конуса стоит игрок, м.
const BEYOND_FAR := 1.0
## На сколько градусов за краем ближнего конуса стоит игрок «сбоку, вне углов», °.
const BEYOND_NEAR_ANGLE_DEG := 10.0
## Доли радиуса шума: внутри и снаружи.
const INSIDE_RADIUS := 0.8
const OUTSIDE_RADIUS := 1.2
## Высота шума шага — грудь стоящего игрока (игрок шумит из груди), м.
const STEP_NOISE_HEIGHT := 0.9
## Дуга живой ходьбы за спиной: от и до, градусы от взгляда охранника (вне ближнего конуса).
const ARC_FROM_DEG := 130.0
const ARC_TO_DEG := 230.0
## Насколько сильно ходьба по дуге выправляет отход от окружности.
const ARC_RADIAL_GAIN := 1.5
## Крик принадлежит охраннику, если прозвучал не дальше этого от его уха, м.
const SHOUT_MATCH_DISTANCE := 0.5

const _NOISE_KINDS := {
	NoiseKind.FOOTSTEP: WorldHost.NOISE_FOOTSTEP,
	NoiseKind.LANDING: WorldHost.NOISE_LANDING,
	NoiseKind.TAKEDOWN: WorldHost.NOISE_TAKEDOWN,
}

## Дальности и углы зрения охранника, м и °.
class VisionCones:
	var near_range: float
	var near_half_angle_deg: float
	var far_range: float
	var far_half_angle_deg: float


var tree: SceneTree
var session: MissionSession
## Физических кадров с загрузки стенда.
var frame: int = 0

var _hz: float = 60.0
## Все шумы мира (сигнал `EventRouter.noise`): {frame, position, radius, kind, shouter}.
var _noises: Array[Dictionary] = []
## Удерживаемые охранники: Guard → Transform3D.
var _held: Dictionary = {}
## Путь, пройденный игроком под управлением пробы, м.
var _walked: float = 0.0


## Загружает стенд и ждёт, пока он устоится. `phase_offset` — лишние стартовые кадры (сдвиг фазы
## датчиков); −1 — взять из переменной окружения PHASE_ENV (по умолчанию 0). Игрок стоит на
## стоянке без ввода.
static func boot(p_tree: SceneTree, phase_offset: int = -1) -> StealthProbe:
	if phase_offset < 0:
		phase_offset = int(OS.get_environment(PHASE_ENV)) if OS.has_environment(PHASE_ENV) else 0
	var probe := StealthProbe.new()
	probe.tree = p_tree
	probe._hz = float(Engine.physics_ticks_per_second)
	p_tree.physics_frame.connect(probe._on_physics_frame)
	probe.session = await SceneHelpers.boot_scene(p_tree, STAND_SCENE, SETTLE_FRAMES + phase_offset)
	probe.session.context.events.noise.connect(probe._on_noise)
	probe.idle()
	return probe


## Отключается от дерева и убирает стенд.
func shutdown() -> void:
	if tree.physics_frame.is_connected(_on_physics_frame):
		tree.physics_frame.disconnect(_on_physics_frame)
	_held.clear()
	await SceneHelpers.teardown(tree)


# --- Стенд и время ---------------------------------------------------------------------------------

func watcher() -> Guard:
	return SceneHelpers.guard(session, "Watcher")


func buddy() -> Guard:
	return SceneHelpers.guard(session, "Buddy")


## Охранников на уровне.
func guard_count() -> int:
	return session.context.guards.size()


## Охранников, чьё восприятие работает.
func perceiving_count() -> int:
	return session.context.world.sensor_count()


func position_of(guard: Guard) -> Vector3:
	return guard.global_position


func vision() -> VisionCones:
	var view := GuardTuningPaths.vision(session.context.config, GUARD_ARCHETYPE)
	var cones := VisionCones.new()
	cones.near_range = view["near_range"]
	cones.near_half_angle_deg = view["near_half_angle_deg"]
	cones.far_range = view["far_range"]
	cones.far_half_angle_deg = view["far_half_angle_deg"]
	return cones


func seconds_since(start_frame: int) -> float:
	return float(frame - start_frame) / _hz


func wait_seconds(seconds: float) -> void:
	await SceneHelpers.frames(tree, roundi(seconds * _hz))


# --- Осведомлённость -------------------------------------------------------------------------------

func awareness(guard: Guard) -> Awareness:
	match guard.awareness_code():
		WorldHost.AWARENESS_SUSPICIOUS:
			return Awareness.SUSPICIOUS
		WorldHost.AWARENESS_ALERTED:
			return Awareness.ALERTED
		WorldHost.AWARENESS_SEARCHING:
			return Awareness.SEARCHING
		_:
			return Awareness.CALM


func is_calm(guard: Guard) -> bool:
	return awareness(guard) == Awareness.CALM


## Охранник что-то услышал или увидел: вышел из спокойствия.
func heard(guard: Guard) -> bool:
	return not is_calm(guard)


## Ждёт, пока `condition` не станет истинным, не дольше `max_seconds`. Время от `start_frame`, с,
## или −1, если не дождался.
func wait_until(condition: Callable, max_seconds: float, start_frame: int = -1) -> float:
	var start := frame if start_frame < 0 else start_frame
	var limit := frame + ceili(max_seconds * _hz)
	while not condition.call():
		if frame >= limit:
			return -1.0
		await tree.physics_frame
	return seconds_since(start)


func time_to(guard: Guard, state: Awareness, max_seconds: float, start_frame: int = -1) -> float:
	return await wait_until(func() -> bool: return awareness(guard) == state, max_seconds, start_frame)


func time_to_heard(guard: Guard, max_seconds: float, start_frame: int = -1) -> float:
	return await wait_until(func() -> bool: return heard(guard), max_seconds, start_frame)


## Остаётся ли охранник в состоянии `state` все `seconds` с.
func stays(guard: Guard, state: Awareness, seconds: float) -> bool:
	var limit := frame + roundi(seconds * _hz)
	var held := true
	while frame < limit:
		held = held and awareness(guard) == state
		await tree.physics_frame
	return held and awareness(guard) == state


func stays_calm(guard: Guard, seconds: float) -> bool:
	return await stays(guard, Awareness.CALM, seconds)


# --- Игрок -----------------------------------------------------------------------------------------

func player() -> Player:
	return session.context.player


## Без ввода: стоит.
func idle() -> void:
	player().input_source = PlayerInput.idle


## Зажатый присед без движения.
func crouch() -> void:
	player().input_source = func() -> PlayerInput:
		var input := PlayerInput.new()
		input.crouch = true
		return input


func is_player_crouching() -> bool:
	return player().is_crouching()


## Заметность игрока сейчас (множитель скорости, с которой его замечают).
func player_exposure() -> float:
	return player().perception_exposure


## Точка на полу в `distance` м от ступней охранника по горизонтали, под углом `angle_deg` от его
## взгляда (положительный — влево, 180 — за спиной).
func point_from(guard: Guard, distance: float, angle_deg: float) -> Vector3:
	var direction := _forward(guard).rotated(Vector3.UP, deg_to_rad(angle_deg))
	var point := guard.global_position + direction * distance
	point.y = 0.0
	return point


## Ставит игрока в точку `point_from(...)` лицом к охраннику.
func place_near(guard: Guard, distance: float, angle_deg: float) -> void:
	place(point_from(guard, distance, angle_deg), guard.global_position)


## Ставит игрока ступнями в `feet` лицом к `look_at`.
func place(feet: Vector3, look_at: Vector3) -> void:
	var p := player()
	p.place_at(feet)
	var to := look_at - feet
	if Vector2(to.x, to.z).length_squared() > 0.0:
		p.rotation.y = atan2(-to.x, -to.z)


func park() -> void:
	place(PARK, PARK + Vector3.FORWARD)


## Путь, пройденный игроком с начала последнего движения под управлением пробы, м.
func walked_distance() -> float:
	return _walked


## Игрок в приседе ходит туда-сюда поперёк, по `leg_seconds` с в каждую сторону (первый отрезок —
## половина, чтобы качаться вокруг точки старта).
func start_crouch_sweep(leg_seconds: float) -> void:
	var leg_frames := leg_seconds * _hz
	var start := frame
	_start_walk(func(input: PlayerInput) -> void:
		input.crouch = true
		var leg := floori((frame - start) / leg_frames + 0.5)
		input.move = Vector2(1.0 if leg % 2 == 0 else -1.0, 0.0)
	)


## Живой игрок ходит обычным ходом по дуге за спиной охранника туда-сюда (ARC_FROM_DEG..ARC_TO_DEG),
## держа грудь на `ear_distance` м от уха охранника. Начинает с середины дуги.
func start_arc_walk(guard: Guard, ear_distance: float) -> void:
	var center := guard.global_position
	var forward := _forward(guard)
	var radius := _flat_distance_for(guard, ear_distance, STEP_NOISE_HEIGHT)
	var p := player()
	p.place_at(point_from(guard, radius, (ARC_FROM_DEG + ARC_TO_DEG) * 0.5))
	var sense: Array[float] = [1.0]
	_start_walk(func(input: PlayerInput) -> void:
		var offset := p.global_position - center
		offset.y = 0.0
		var angle := rad_to_deg(forward.signed_angle_to(offset.normalized(), Vector3.UP))
		angle = fposmod(angle, 360.0)
		if angle >= ARC_TO_DEG:
			sense[0] = -1.0
		elif angle <= ARC_FROM_DEG:
			sense[0] = 1.0
		var radial := offset.normalized()
		var tangent := Vector3.UP.cross(radial) * sense[0]
		var direction := (tangent + radial * (radius - offset.length()) * ARC_RADIAL_GAIN).normalized()
		p.rotation.y = atan2(-direction.x, -direction.z)
		input.move = Vector2(0.0, -1.0)
	)


## Шаги игрока: проходит `STEP_TRACK_SECONDS` вдоль +X ходом или рывком и возвращает радиус шума
## шага и промежуток между шагами на установившейся скорости: {radius, interval}.
## После замера игрок стоит на стоянке без ввода.
func measure_footsteps(run: bool) -> Dictionary:
	idle()
	place(STEP_TRACK_START, STEP_TRACK_START + Vector3.RIGHT)
	await SceneHelpers.frames(tree, 2)
	var mark := noise_mark()
	_start_walk(func(input: PlayerInput) -> void:
		input.move = Vector2(0.0, -1.0)
		input.run = run
	)
	await wait_seconds(STEP_TRACK_SECONDS)
	idle()
	var steps := _footsteps_since(mark)
	park()
	await SceneHelpers.frames(tree, 2)
	if steps.size() < 2:
		return {radius = 0.0, interval = 0.0}
	var last: Dictionary = steps[-1]
	var previous: Dictionary = steps[-2]
	return {
		radius = float(last["radius"]),
		interval = float(int(last["frame"]) - int(previous["frame"])) / _hz,
	}


# --- Мир -------------------------------------------------------------------------------------------

## Стена-блок с центром нижней грани в `bottom_center`. Ждёт кадры, чтобы физика её увидела.
func add_wall(bottom_center: Vector3, size: Vector3) -> void:
	var block := Block.new()
	block.size = size
	session.level.add_child(block)
	block.global_position = bottom_center
	await SceneHelpers.frames(tree, 2)


## Выводит охранника из строя сценарием стенда (`Incapacitate`): ядро применяет команду в такте этого
## же кадра, до восприятия; тело падает и становится целью восприятия, шумит только падение тела —
## как прежде `receive_takedown`.
func take_down(guard: Guard) -> void:
	release(guard)
	session.context.world.push(WorldCommands.incapacitate(guard.agent_index()))


## Поворачивает охранника лицом к точке (по горизонтали).
func face(guard: Guard, point: Vector3) -> void:
	var to := point - guard.global_position
	guard.global_rotation.y = atan2(-to.x, -to.z)


## Держит охранника на месте и с тем же поворотом: каждый физический кадр до обработки узлов
## возвращает его позу. Нужен, чтобы погоня и обыск не уводили взгляд от тела.
func hold(guard: Guard) -> void:
	_held[guard] = guard.global_transform


func release(guard: Guard) -> void:
	_held.erase(guard)


# --- Шумы и крики ----------------------------------------------------------------------------------

## Точка на высоте `height` под углом `angle_deg` от взгляда охранника, до уха которой по прямой
## ровно `ear_distance` м.
func point_at_ear_distance(guard: Guard, ear_distance: float, height: float, angle_deg: float) -> Vector3:
	var point := point_from(guard, _flat_distance_for(guard, ear_distance, height), angle_deg)
	point.y = height
	return point


## Точка на высоте уха охранника.
func point_at_ear_level(guard: Guard, ear_distance: float, angle_deg: float) -> Vector3:
	return point_at_ear_distance(guard, ear_distance, _ear(guard).y, angle_deg)


func emit_noise(kind: NoiseKind, position: Vector3, radius: float) -> void:
	session.context.world.push(WorldCommands.sized_noise(_NOISE_KINDS[kind], position, radius))


## Испускает шум каждые `interval` с (первый — сразу), пока `condition` не станет истинным, но не
## дольше `max_seconds`. Возвращает время до условия, с, или −1, если не дождался.
func emit_until(kind: NoiseKind, position: Vector3, radius: float, interval: float,
		condition: Callable, max_seconds: float) -> float:
	var start := frame
	var next_emit := 0.0
	while seconds_since(start) <= max_seconds:
		if condition.call():
			return seconds_since(start)
		if seconds_since(start) >= next_emit - 0.0001:
			emit_noise(kind, position, radius)
			next_emit += interval
		await tree.physics_frame
	return -1.0


## Охранник кричит тревогу, указывая на `intruder_at` (как при обнаружении): крик порождает ядро
## по команде стенда в такте этого же кадра.
func shout(guard: Guard, intruder_at: Vector3) -> void:
	session.context.world.push(WorldCommands.raise_alarm(guard.agent_index(), intruder_at))


## Кадры, на которых охранник кричал тревогу, с кадра `since_frame`.
func guard_shouted_at(guard: Guard, since_frame: int = 0) -> Array[int]:
	var result: Array[int] = []
	for n in _noises:
		if n["kind"] == WorldHost.NOISE_SHOUT and int(n["frame"]) >= since_frame and n["shouter"] == guard.name:
			result.append(int(n["frame"]))
	return result


## Метка в журнале шумов: от неё считают `footstep_noises_since`.
func noise_mark() -> int:
	return _noises.size()


## Сколько шагов игрок нашумел с метки.
func footstep_noises_since(mark: int) -> int:
	return _footsteps_since(mark).size()


# --- Внутреннее ------------------------------------------------------------------------------------

func _start_walk(fill: Callable) -> void:
	var p := player()
	_walked = 0.0
	var last: Array[Vector3] = [p.global_position]
	p.input_source = func() -> PlayerInput:
		_walked += p.global_position.distance_to(last[0])
		last[0] = p.global_position
		var input := PlayerInput.new()
		fill.call(input)
		return input


func _footsteps_since(mark: int) -> Array:
	return _noises.slice(mark).filter(
		func(n: Dictionary) -> bool: return n["kind"] == _NOISE_KINDS[NoiseKind.FOOTSTEP]
	)


func _forward(guard: Guard) -> Vector3:
	var forward := -guard.global_basis.z
	forward.y = 0.0
	return forward.normalized()


func _ear(guard: Guard) -> Vector3:
	return guard.eyes_position()


## Расстояние по горизонтали от ступней охранника, при котором точка на высоте `height` в
## `ear_distance` м от уха.
func _flat_distance_for(guard: Guard, ear_distance: float, height: float) -> float:
	var dy := _ear(guard).y - height
	return sqrt(maxf(ear_distance * ear_distance - dy * dy, 0.0))


func _on_physics_frame() -> void:
	frame += 1
	for key: Variant in _held:
		if not is_instance_valid(key):
			continue
		var guard := key as Guard
		guard.global_transform = _held[key]
		guard.velocity = Vector3.ZERO


## Крик и шумы приходят в кадре такта мира, который их породил или применил: крик охраны — в кадре,
## где мозг решил крикнуть, как прежде. Крик относим к охраннику, чьи глаза там.
func _on_noise(kind: int, position: Vector3, radius: float) -> void:
	var shouter := &""
	if kind == WorldHost.NOISE_SHOUT:
		for guard in session.context.guards:
			if _ear(guard).distance_to(position) <= SHOUT_MATCH_DISTANCE:
				shouter = guard.name
	_noises.append({frame = frame, position = position, radius = radius, kind = kind, shouter = shouter})
