extends GutTest
## Граница кадра игрока с миром ядра: вход шага одной структурой (`PlayerStepInput`), шаг
## модели через `WorldHost.player_step`, явный отказ без тела игрока.

const TUNING_DIRECTORY := "res://data/tuning"
const WALK_SPEED_PATH := "player.locomotion.walk_speed"
const DT := 1.0 / 60.0
## Секунда хода: разгон до предела скорости занимает около 0,2 с.
const WALK_FRAMES := 60
const SPEED_TOLERANCE := 0.05
const EYE := Vector3(0.0, 1.62, 0.0)

var _config: GameConfig
var _host: WorldHost


func before_each() -> void:
	_config = GameConfig.load_from(TUNING_DIRECTORY)
	_host = WorldHost.new()
	_host.setup(_config)
	add_child_autofree(_host)


func test_step_input_defaults_to_flat_floor() -> void:
	var input := PlayerStepInput.new()
	assert_eq(input.floor_normal, Vector3.UP, "нормаль пола по умолчанию — вверх")
	assert_eq(input.wish_dir, Vector3.ZERO, "без ввода")
	assert_false(input.on_floor, "не на полу, пока движок не сказал")
	assert_eq(input.feet, Vector3.ZERO)


func test_player_steps_from_one_input_structure() -> void:
	_bind_body()
	var velocity := Vector3.ZERO
	var step: PlayerStepView = null
	for i in WALK_FRAMES:
		var input := PlayerStepInput.new()
		input.wish_dir = Vector3.FORWARD
		input.move_input = Vector2(0.0, -1.0)
		input.facing = Vector3.FORWARD
		input.velocity = velocity
		input.on_floor = true
		step = _host.player_step(input, DT)
		assert_eq(step.motion, WorldHost.MOTION_WALK, "на земле тело двигает модель")
		velocity = step.motion_velocity
	var walk: float = _config.value(WALK_SPEED_PATH)
	assert_almost_eq(-velocity.z, walk, SPEED_TOLERANCE, "разгон до хода вперёд")
	assert_almost_eq(velocity.x, 0.0, SPEED_TOLERANCE, "без сноса вбок")
	assert_eq(step.gait, WorldHost.GAIT_WALK, "походка — ход")
	assert_true(step.motor_stepped, "шаг модели этого кадра")
	assert_eq(_host.player_mode(), WorldHost.PLAYER_GROUND)
	assert_eq(_host.player_activity(), WorldHost.ACTIVITY_GROUND)


## Без тела игрока (`bind_player`) шага нет: тело стоит, ошибка пишется один раз.
func test_step_without_body_is_refused_once() -> void:
	for i in 2:
		var step := _host.player_step(PlayerStepInput.new(), DT)
		assert_eq(step.motion, WorldHost.MOTION_STILL, "тело стоит")
	assert_engine_error_count(1, "ошибка — один раз")


## Отчёт тела без тела игрока оставляет прежнюю заметность — до первого отчёта начальную
## (`Player.INITIAL_EXPOSURE`), а не число «на земле».
func test_report_without_body_keeps_initial_exposure() -> void:
	var report := _host.report_player_pose(Vector3.ZERO, EYE, Vector3.FORWARD, DT)
	assert_eq(report.exposure, Player.INITIAL_EXPOSURE, "начальная заметность цели")
	assert_engine_error("bind_player")


func _bind_body() -> void:
	var body := Node3D.new()
	add_child_autofree(body)
	_host.bind_player(body, PhysicsLayers.TRAVERSAL_GEOMETRY, PhysicsLayers.TRAVERSAL_BODY, [])


## Узел игрока освобождён, а мир жив (смена сцены): шаг — явный отказ, а не обращение к мёртвому
## объекту; тело стоит.
func test_step_after_body_freed_is_refused() -> void:
	var body := Node3D.new()
	add_child(body)
	_host.bind_player(body, PhysicsLayers.TRAVERSAL_GEOMETRY, PhysicsLayers.TRAVERSAL_BODY, [])
	body.free()
	var step := _host.player_step(PlayerStepInput.new(), DT)
	assert_eq(step.motion, WorldHost.MOTION_STILL, "тело стоит")
	assert_engine_error("освобождён")


## Отрицательный шаг кадра — явный отказ: он растил бы буфер нажатия и таймер блокировки.
func test_negative_step_is_refused() -> void:
	_bind_body()
	var step := _host.player_step(PlayerStepInput.new(), -DT)
	assert_eq(step.motion, WorldHost.MOTION_STILL, "тело стоит")
	assert_engine_error("отрицательный")
