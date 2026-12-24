extends GutTest
## Ключи режима проверки в потоке сцен: `--focus=<набор>` подключает подсветку к `UiRoot` (и снова
## на перезапуске), `--spawn=<id>` ставит героя у объекта; без ключей — ни одного узла подсветки.

const APP_SCENE := "res://app/app.tscn"
const POLYGON := "test_polygon"
const DOOR_ID := "test_house.d1"
## Герой после `--spawn` не дальше этого от двери, м.
const SPAWN_REACH := 3.0
const FREE_FRAMES := 3
## Внутренняя дверь зала в гостиную (x = 12): исходная точка `--spawn` у неё задевает стену.
const WALL_DOOR_ID := "test_house.d2"
## Герой после поиска места не дальше этого от двери, м (2 м отступа и шаги поиска).
const WALL_SPAWN_REACH := 5.0
## `--spawn` ставит героя через `SceneFlow.SPAWN_WAIT_FRAMES` физических кадров: проверка — сразу
## на следующем, чтобы тест держал именно этот срок.
const SPAWN_FRAMES := SceneFlow.SPAWN_WAIT_FRAMES + 1

var _app: App


func before_each() -> void:
	_app = (load(APP_SCENE) as PackedScene).instantiate() as App
	_app.autostart = false
	get_tree().root.add_child(_app)


func after_each() -> void:
	get_tree().paused = false
	_app.queue_free()
	for i in FREE_FRAMES:
		await get_tree().process_frame


func test_without_focus_key_no_overlay() -> void:
	_app.flow.launch(PackedStringArray(["--level=" + POLYGON]))
	assert_true(await _wait_loaded(), "уровень загрузился")
	assert_eq(_overlays().size(), 0, "без ключа подсветки нет")


func test_focus_key_attaches_overlay_and_survives_restart() -> void:
	_app.flow.launch(PackedStringArray(["--level=" + POLYGON, "--focus=doors"]))
	assert_true(await _wait_loaded(), "уровень загрузился")
	assert_eq(_overlays().size(), 1, "подсветка подключена")
	var first: Node = _overlays()[0] if not _overlays().is_empty() else null
	var reserve: Callable = (first as FocusOverlay).bottom_reserve if first != null else Callable()
	assert_true(reserve.is_valid(), "стрелке передан запас под справку HUD")
	if reserve.is_valid():
		assert_almost_eq(float(reserve.call()), _app.flow.session.hud.help_reserve(), 0.01, "запас — по прямоугольнику справки")
		assert_gt(float(reserve.call()), 0.0, "справка видна — запас есть")
	_app.flow.restart()
	assert_eq(_overlays().size(), 0, "прежняя разобрана")
	assert_true(await _wait_loaded(), "перезапуск загрузился")
	assert_eq(_overlays().size(), 1, "на перезапуске — снова одна")
	assert_false(is_instance_valid(first), "прежняя освобождена, а не только убрана из UiRoot")
	_app.flow.show_menu()
	assert_eq(_overlays().size(), 0, "в меню подсветки нет")


func test_spawn_key_places_player_at_object() -> void:
	_app.flow.launch(PackedStringArray(["--level=" + POLYGON, "--spawn=" + DOOR_ID]))
	assert_true(await _wait_loaded(), "уровень загрузился")
	await _physics_frames(SPAWN_FRAMES)
	var player := _app.flow.session.context.player
	var door := FocusSets.find_id(_app.flow.session.level, DOOR_ID)
	var flat := Vector2(player.global_position.x - door.global_position.x, player.global_position.z - door.global_position.z)
	assert_lt(flat.length(), SPAWN_REACH, "герой у двери")


## Дверь в стене внутри дома: исходная точка у неё в стене (тело не помещается) — герой встаёт в
## ближайшее свободное место рядом.
func test_spawn_at_object_by_wall_finds_free_spot() -> void:
	_app.flow.launch(PackedStringArray(["--level=" + POLYGON, "--spawn=" + WALL_DOOR_ID]))
	assert_true(await _wait_loaded(), "уровень загрузился")
	await _physics_frames(SPAWN_FRAMES)
	var player := _app.flow.session.context.player
	var door := FocusSets.find_id(_app.flow.session.level, WALL_DOOR_ID)
	assert_true(player.can_stand(), "тело героя помещается: не в стене")
	assert_lt(player.global_position.distance_to(door.global_position), WALL_SPAWN_REACH, "и он у двери")


func _physics_frames(count: int) -> void:
	for i: int in count:
		await get_tree().physics_frame


func _overlays() -> Array[Node]:
	return _app.flow.ui_root.get_children().filter(func(n: Node) -> bool: return n is FocusOverlay)


func _wait_loaded() -> bool:
	await SceneHelpers.wait_loaded(_app)
	return _app.flow.state == SceneFlow.State.MISSION
