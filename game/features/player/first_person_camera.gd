class_name FirstPersonCamera
extends Node3D
## Голова игрока: геймплейные глаза и камера для показа.
##
## Узлы `Head` (этот) и `Lean` — геймплей: точка глаз без покачивания, тангаж прицела, выглядывание.
## Телепорт и тихое убийство берут глаза и прицел отсюда, поэтому решения не дрожат в такт шагам.
##
## `Camera` — только показ: `top_level`, встроенная интерполяция выключена. Каждый кадр в `_process`
## камера собирается из интерполированной позиции тела, текущего поворота мыши (без задержки на тик
## физики) и двух последних физических поз ощущений (`ViewFeel`), смешанных по
## `Engine.get_physics_interpolation_fraction()`. Так движение плавное на мониторах 120/144 Гц.

## Пути настроек камеры (проверяет test_config_paths.gd).
const FOV_PATH := "player.camera.fov_deg"
const MOUSE_SENSITIVITY_PATH := "player.camera.mouse_sensitivity"
const PITCH_LIMIT_PATH := "player.camera.pitch_limit_deg"
const LEAN_DISTANCE_PATH := "player.camera.lean_distance"
const LEAN_ROLL_PATH := "player.camera.lean_roll_deg"

## Доступность: множитель покачивания, проседания и крена (0 — выключено). Настройка игрока, не баланс.
@export_range(0.0, 1.0) var head_bob_scale: float = 1.0
## Доступность: эффекты поля зрения (бег, присед, рывок телепорта).
@export var fov_effects: bool = true

@onready var _lean: Node3D = %Lean
@onready var _camera: Camera3D = %Camera

## Настройки камеры, закэшированные до следующего `configure` (после reload его зовёт игрок).
var _configured: bool = false
var _fov_deg: float = 0.0
var _mouse_sensitivity: float = 0.0
var _pitch_limit_deg: float = 0.0
var _lean_distance: float = 0.0
var _lean_roll_deg: float = 0.0
var _body: Node3D
## Ощущения камеры (Rust): пружина выглядывания живёт в ядре.
var _feel: ViewFeel
var _pitch: float = 0.0
var _fov_kick_deg: float = 0.0
var _fov_tween: Tween
## Сдвиг рысканья плавным поворотом тела в последнем физическом кадре (мышь сюда не входит).
var _turn_step: float = 0.0
## Две последние физические позы показа.
var _previous := ViewSample.new()
var _current := ViewSample.new()


## Поза камеры в осях тела за один физический кадр.
class ViewSample:
	## Точка камеры относительно ступней в осях тела (высота глаз, выглядывание, ощущения).
	var local: Vector3 = Vector3.ZERO
	var pitch: float = 0.0
	var roll: float = 0.0
	var fov: float = 0.0

	func copy_from(other: ViewSample) -> void:
		local = other.local
		pitch = other.pitch
		roll = other.roll
		fov = other.fov


## `body` — тело игрока: его поворот по горизонтали — это рысканье взгляда. `feel` — ощущения камеры
## (пружина выглядывания).
func configure(config: GameConfig, body: Node3D, feel: ViewFeel) -> void:
	_fov_deg = config.value(FOV_PATH)
	_mouse_sensitivity = config.value(MOUSE_SENSITIVITY_PATH)
	_pitch_limit_deg = config.value(PITCH_LIMIT_PATH)
	_lean_distance = config.value(LEAN_DISTANCE_PATH)
	_lean_roll_deg = config.value(LEAN_ROLL_PATH)
	_configured = true
	_body = body
	_feel = feel
	if _current.fov <= 0.0:
		_current.fov = _fov_deg
		_previous.fov = _fov_deg


## Поворот взгляда мышью: рысканье — телу `body`, тангаж — голове.
func apply_look(relative: Vector2, body: Node3D) -> void:
	if not _configured:
		return
	var sensitivity := _mouse_sensitivity
	body.rotate_y(-relative.x * sensitivity)
	var limit := deg_to_rad(_pitch_limit_deg)
	_pitch = clampf(_pitch - relative.y * sensitivity, -limit, limit)
	rotation.x = _pitch


## Ставит тангаж головы в градусах (в пределах `pitch_limit_deg`): неподвижные камеры замера кадра.
func set_pitch_deg(degrees: float) -> void:
	var limit := deg_to_rad(_pitch_limit_deg)
	_pitch = clampf(deg_to_rad(degrees), -limit, limit)
	rotation.x = _pitch


## Физический кадр: высота глаз, выглядывание и новая поза показа. `lean_limits` — сколько места
## слева и справа (м), `feel` — ощущения камеры, уже посчитанные на этом кадре, `turn_step` — на
## сколько плавный поворот тела сдвинул рысканье в этом кадре.
func update_view(delta: float, lean_input: float, lean_limits: Vector2, feel: ViewFeel, turn_step: float) -> void:
	if not _configured:
		return
	position.y = feel.eye_height()

	# Пружина в ядре: быстрый наклон с лёгким перелётом (`lean_stiffness`, `lean_damping`).
	var lean_amount := feel.step_lean(lean_input, delta)
	var offset := lean_amount * _lean_distance
	_lean.position.x = clampf(offset, -lean_limits.x, lean_limits.y)
	_lean.rotation.z = -lean_amount * deg_to_rad(_lean_roll_deg)

	_previous.copy_from(_current)
	_current.local = Vector3(_lean.position.x, position.y, 0.0) + feel.offset() * head_bob_scale
	_current.pitch = feel.pitch() * head_bob_scale
	_current.roll = _lean.rotation.z + feel.roll() * head_bob_scale
	_current.fov = _fov_deg + (feel.fov_add() + _fov_kick_deg if fov_effects else 0.0)
	_turn_step = turn_step


## Сбрасывает интерполяцию позы (спавн, перенос игрока).
func snap_to_body() -> void:
	if _current.local == Vector3.ZERO:
		# Ещё не было физического кадра: камера сразу на высоте глаз, а не у ступней.
		_current.local = Vector3(0.0, position.y, 0.0)
	_previous.copy_from(_current)


func _process(_delta: float) -> void:
	if _body == null:
		return
	var fraction := Engine.get_physics_interpolation_fraction()
	# Мышь поворачивает тело сразу (без задержки на тик), а плавный поворот тела идёт в физическом
	# кадре: его последний шаг растягивается на время между кадрами.
	var yaw := _body.global_rotation.y - _turn_step * (1.0 - fraction)
	var local := _previous.local.lerp(_current.local, fraction)
	var origin := _body.get_global_transform_interpolated().origin + Basis(Vector3.UP, yaw) * local
	var pitch := _pitch + lerpf(_previous.pitch, _current.pitch, fraction)
	var roll := lerpf(_previous.roll, _current.roll, fraction)
	_camera.global_transform = Transform3D(Basis.from_euler(Vector3(pitch, yaw, roll)), origin)
	_camera.fov = lerpf(_previous.fov, _current.fov, fraction)


## Кратко расширяет поле зрения (ощущение скорости при телепорте). Твин идёт в физическом кадре.
func kick_fov(degrees: float, duration: float) -> void:
	if _fov_tween != null:
		_fov_tween.kill()
	_fov_kick_deg = degrees
	_fov_tween = create_tween().set_process_mode(Tween.TWEEN_PROCESS_PHYSICS)
	_fov_tween.tween_property(self, ^"_fov_kick_deg", 0.0, duration).set_ease(Tween.EASE_OUT)


## Сбрасывает выглядывание (вис, забирание, тихое убийство).
func reset_lean() -> void:
	if _feel != null:
		_feel.reset_lean()
	_lean.position.x = 0.0
	_lean.rotation.z = 0.0


## Глаза для геймплея: без покачивания и интерполяции.
func eye_position() -> Vector3:
	return _lean.global_position


## Прицел для геймплея: рысканье тела и тангаж головы, без ощущений камеры.
func aim_direction() -> Vector3:
	return -global_basis.z


## Камера показа (для тестов и отладки).
func view_camera() -> Camera3D:
	return _camera
