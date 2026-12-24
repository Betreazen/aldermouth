class_name StealthDebugView
extends MeshInstance3D
## Отладочная отрисовка стелса: конусы зрения охранников (цвет — состояние) и кольца шумов.
## Включается действием toggle_debug. В релизной сборке не нужна, но и не мешает: по умолчанию скрыта.

@export var calm_color: Color = Color.WHITE
@export var suspicious_color: Color = Color.WHITE
@export var alerted_color: Color = Color.WHITE
@export var searching_color: Color = Color.WHITE
@export var noise_color: Color = Color.WHITE
## Прозрачность дальнего конуса и периферии относительно ближнего конуса.
@export_range(0.0, 1.0) var secondary_alpha: float = 1.0
## Сколько секунд кольцо шума остаётся на экране.
@export var noise_lifetime: float = 1.0
## Сегментов на окружность и дугу конуса.
@export var segments: int = 32

var _context: GameContext
var _mesh: ImmediateMesh = ImmediateMesh.new()
var _noises: Array[Dictionary] = []
## Зрение по архетипу: берётся из настроек при показе и после reload, а не каждый кадр.
var _vision_by_archetype: Dictionary[StringName, Dictionary] = {}


func _ready() -> void:
	mesh = _mesh
	top_level = true
	visible = false


func bind(ctx: GameContext) -> void:
	_context = ctx
	ctx.events.noise.connect(_on_noise)
	ctx.config.reloaded.connect(_cache_vision)


func toggle() -> void:
	visible = not visible
	if visible:
		_cache_vision()


func _cache_vision() -> void:
	_vision_by_archetype.clear()
	if _context == null:
		return
	for guard in _context.guards:
		if not _vision_by_archetype.has(guard.archetype):
			_vision_by_archetype[guard.archetype] = GuardTuningPaths.vision(_context.config, guard.archetype)


func _process(delta: float) -> void:
	_age_noises(delta)
	_mesh.clear_surfaces()
	if not visible or _context == null:
		return
	var watchers := _context.guards.filter(_has_vision)
	# Поверхность без вершин движок не создаёт и пишет ошибку: пустой кадр не рисуется вовсе.
	if watchers.is_empty() and _noises.is_empty():
		return
	_mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	for guard: Guard in watchers:
		_draw_vision(guard)
	for noise in _noises:
		var fade := 1.0 - float(noise["age"]) / noise_lifetime
		_draw_circle(noise["position"] as Vector3, float(noise["radius"]), Color(noise_color, fade))
	_mesh.surface_end()


func _on_noise(_event: int, position: Vector3, radius: float) -> void:
	if radius > 0.0:
		_noises.append({"position": position, "radius": radius, "age": 0.0})


func _age_noises(delta: float) -> void:
	for noise in _noises:
		noise["age"] = float(noise["age"]) + delta
	_noises = _noises.filter(func(n: Dictionary) -> bool: return float(n["age"]) < noise_lifetime)


## Охранник, чей конус рисуется: в сознании и с известным зрением своего архетипа.
func _has_vision(guard: Guard) -> bool:
	var vision: Dictionary = _vision_by_archetype.get(guard.archetype, {})
	return not guard.is_incapacitated() and not vision.is_empty()


func _draw_vision(guard: Guard) -> void:
	var vision: Dictionary = _vision_by_archetype[guard.archetype]
	var near_range: float = vision["near_range"]
	var near_half_angle: float = vision["near_half_angle_deg"]
	var far_range: float = vision["far_range"]
	var far_half_angle: float = vision["far_half_angle_deg"]
	var peripheral_range: float = vision["peripheral_range"]
	var eye := guard.eyes_position()
	var forward := guard.eyes_forward()
	var color := _color_for(guard.awareness_code())
	var secondary := Color(color, color.a * secondary_alpha)
	_draw_cone(eye, forward, near_range, near_half_angle, color)
	_draw_cone(eye, forward, far_range, far_half_angle, secondary)
	_draw_circle(eye, peripheral_range, secondary)


func _draw_cone(origin: Vector3, forward: Vector3, reach: float, half_angle_deg: float, color: Color) -> void:
	var half := deg_to_rad(half_angle_deg)
	var previous := origin + forward.rotated(Vector3.UP, -half) * reach
	_line(origin, previous, color)
	for i in range(1, segments + 1):
		var angle := lerpf(-half, half, float(i) / segments)
		var point := origin + forward.rotated(Vector3.UP, angle) * reach
		_line(previous, point, color)
		previous = point
	_line(previous, origin, color)


func _draw_circle(center: Vector3, radius: float, color: Color) -> void:
	var previous := center + Vector3(radius, 0.0, 0.0)
	for i in range(1, segments + 1):
		var angle := TAU * float(i) / segments
		var point := center + Vector3(cos(angle), 0.0, sin(angle)) * radius
		_line(previous, point, color)
		previous = point


func _line(a: Vector3, b: Vector3, color: Color) -> void:
	_mesh.surface_set_color(color)
	_mesh.surface_add_vertex(a)
	_mesh.surface_set_color(color)
	_mesh.surface_add_vertex(b)


func _color_for(state: int) -> Color:
	match state:
		WorldHost.AWARENESS_SUSPICIOUS:
			return suspicious_color
		WorldHost.AWARENESS_ALERTED:
			return alerted_color
		WorldHost.AWARENESS_SEARCHING:
			return searching_color
		_:
			return calm_color
