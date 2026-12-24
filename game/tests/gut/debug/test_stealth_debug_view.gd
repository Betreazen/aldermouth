extends GutTest
## Отладочная отрисовка стелса: кадр, где рисовать нечего (нет охраны в сознании и шумов), не
## создаёт поверхность и не пишет ошибку движка «No vertices were added» каждый кадр.

const TUNING_DIRECTORY := "res://data/tuning"

var _view: StealthDebugView
var _events: EventRouter


func before_each() -> void:
	var config := GameConfig.load_from(TUNING_DIRECTORY)
	_events = EventRouter.new()
	add_child_autofree(_events)
	_view = StealthDebugView.new()
	add_child_autofree(_view)
	_view.bind(GameContext.new(config, null, _events, null))
	_view.toggle()


func test_empty_frame_makes_no_surface_and_no_engine_error() -> void:
	await wait_process_frames(3)
	assert_eq(_view.mesh.get_surface_count(), 0, "рисовать нечего — поверхности нет")
	assert_engine_error_count(0, "пустой кадр не пишет ошибку движка")


func test_noise_ring_is_drawn() -> void:
	_events.noise.emit(0, Vector3.ZERO, 5.0)
	await wait_process_frames(1)
	assert_eq(_view.mesh.get_surface_count(), 1, "кольцо шума рисуется")
	assert_engine_error_count(0, "без ошибок движка")
