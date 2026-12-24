extends GutTest
## Подсветка режима проверки: подключается только в
## отладочной сборке и только с известным набором; рамка и метка на каждый объект набора, клавиша
## прячет и показывает; `--spawn` ставит героя у объекта.

const POLYGON_SCENE := "res://levels/test_polygon/test_polygon.tscn"
const DOOR_ID := "test_house.d1"
## Герой после `--spawn` не дальше этого от объекта, м (расстояние из данных — 2 м).
const SPAWN_REACH := 3.0
## Повторов одной позы камеры в проверке детерминизма стрелки.
const REPEATS := 20

var _ui: CanvasLayer
var _level: Level


func before_each() -> void:
	_ui = CanvasLayer.new()
	add_child_autofree(_ui)
	_level = (load(POLYGON_SCENE) as PackedScene).instantiate() as Level
	add_child_autofree(_level)


func after_each() -> void:
	get_tree().paused = false


func test_release_build_attaches_nothing() -> void:
	assert_null(FocusOverlay.attach(_ui, _level, "doors", false), "в выпускной сборке подсветки нет")
	assert_eq(_ui.get_child_count(), 0, "в интерфейс ничего не добавлено")


func test_without_set_attaches_nothing() -> void:
	assert_null(FocusOverlay.attach(_ui, _level, "", true), "без ключа подсветки нет")
	assert_eq(_ui.get_child_count(), 0)


func test_unknown_set_warns_with_known_sets() -> void:
	assert_null(FocusOverlay.attach(_ui, _level, "no_such_set", true))
	assert_eq(_ui.get_child_count(), 0, "неизвестный набор — без узлов")
	var warned := false
	for error: GutTrackedError in get_errors():
		if error.is_push_warning() and error.contains_text("«no_such_set»"):
			error.handled = true
			warned = true
			for known: String in FocusSets.load_file(FocusSets.DATA_PATH).names():
				assert_true(error.contains_text(known), "предупреждение перечисляет набор %s" % known)
	assert_true(warned, "предупреждение называет неизвестный набор")


func test_doors_get_frame_and_label_each() -> void:
	var overlay := FocusOverlay.attach(_ui, _level, "doors", true)
	assert_not_null(overlay, "подсветка подключена")
	if overlay == null:
		return
	assert_true(overlay.get_parent() == _ui, "подсветка — в интерфейсе, а не в уровне")
	var doors := _level.doors().size()
	assert_eq(overlay.marked().size(), doors, "по объекту на дверь")
	assert_eq(overlay.find_children("*", "Label3D", true, false).size(), doors, "метка на дверь")
	assert_eq(overlay.find_children("*", "MeshInstance3D", true, false).size(), doors, "рамка на дверь")
	var label := overlay.find_children("*", "Label3D", true, false)[0] as Label3D
	assert_true(label.no_depth_test and label.fixed_size, "метка видна сквозь стены и издалека")
	assert_eq(_level.find_children("*", "Label3D", true, false).size(), 0, "уровень не тронут")


func test_toggle_hides_and_shows() -> void:
	var overlay := FocusOverlay.attach(_ui, _level, "doors", true)
	if overlay == null:
		fail_test("подсветка не подключилась")
		return
	assert_true(overlay.is_shown(), "сразу видна")
	overlay._unhandled_input(_toggle_press())
	assert_false(overlay.is_shown(), "клавиша прячет")
	assert_false((overlay.find_children("*", "Label3D", true, false)[0] as Label3D).is_visible_in_tree())
	overlay.toggle()
	assert_true(overlay.is_shown(), "и показывает снова")


func test_nearest_marked_object() -> void:
	var overlay := FocusOverlay.attach(_ui, _level, "doors", true)
	if overlay == null:
		fail_test("подсветка не подключилась")
		return
	var door := FocusSets.find_id(_level, DOOR_ID)
	assert_eq(overlay.nearest(door.global_position + Vector3(0.0, 1.0, 0.5)), door)


func test_arrow_only_for_object_out_of_view() -> void:
	var overlay := FocusOverlay.attach(_ui, _level, "doors", true)
	if overlay == null:
		fail_test("подсветка не подключилась")
		return
	var door := FocusSets.find_id(_level, DOOR_ID)
	var camera := Camera3D.new()
	add_child_autofree(camera)
	camera.make_current()
	var eye := door.global_position + Vector3(0.0, 1.5, 3.0)
	camera.look_at_from_position(eye, door.global_position + Vector3(0.0, 1.0, 0.0))
	overlay._aim_arrow()
	assert_ne(overlay._arrow_target, door, "дверь в кадре — стрелка не к ней")
	camera.look_at_from_position(eye, eye + Vector3(0.0, 0.0, 5.0))
	overlay._aim_arrow()
	assert_eq(overlay._arrow_target, door, "дверь за спиной — стрелка к ней")
	# Дверь справа за краем кадра (камера смотрит на −Z): стрелка у правого края.
	var left_of_door := door.global_position + Vector3(-5.0, 1.0, 0.5)
	camera.look_at_from_position(left_of_door, left_of_door + Vector3(0.0, 0.0, -5.0))
	overlay._aim_arrow()
	assert_eq(overlay._arrow_target, door, "дверь вне кадра справа — стрелка к ней")
	assert_gt(overlay._arrow_dir.x, 0.5, "стрелка смотрит вправо")
	assert_gt(overlay._arrow_at.x, overlay.get_viewport_rect().size.x * 0.5, "и стоит у правого края")


## Объект за нижним краем экрана 1280 × 720 (окно тестов headless — 64 × 64, поэтому место стрелки
## проверяется функцией `arrow_point`, которой пользуется `_aim_arrow`): острие стрелки выше полосы
## справки HUD — по запасу отладки и по переданному прямоугольнику справки; отступ от боковых и
## верхнего краёв — `ARROW_MARGIN`.
func test_arrow_below_screen_stays_above_help_band() -> void:
	var screen := Vector2(1280.0, 720.0)
	for dir: Vector2 in [Vector2.DOWN, Vector2(0.6, 0.8), Vector2(-0.96, 0.28)]:
		for reserve: float in [FocusOverlay.HUD_HELP_RESERVE, 200.0]:
			var at := FocusOverlay.arrow_point(dir, screen, reserve)
			var tip := at + dir * FocusOverlay.ARROW_SIZE
			assert_lt(tip.y, screen.y - reserve, "%s, справка %d px: острие выше справки" % [dir, reserve])
			assert_between(at.x, FocusOverlay.ARROW_MARGIN, screen.x - FocusOverlay.ARROW_MARGIN, "%s: отступ по бокам" % dir)
			assert_gt(at.y, FocusOverlay.ARROW_MARGIN, "%s: отступ сверху" % dir)
	var up := FocusOverlay.arrow_point(Vector2.UP, screen, FocusOverlay.HUD_HELP_RESERVE)
	assert_almost_eq(up.y, FocusOverlay.ARROW_MARGIN, 0.01, "вверх — у верхнего края, как раньше")
	var tiny := FocusOverlay.arrow_point(Vector2.DOWN, Vector2(64.0, 64.0), FocusOverlay.HUD_HELP_RESERVE)
	assert_between(tiny.y, 0.0, 64.0, "в маленьком окне стрелка на экране")


## В живом окне запас справки (`bottom_reserve`) меняет только место стрелки, не цель и направление.
func test_help_reserve_keeps_arrow_direction() -> void:
	var overlay := FocusOverlay.attach(_ui, _level, "doors", true)
	if overlay == null:
		fail_test("подсветка не подключилась")
		return
	var door := FocusSets.find_id(_level, DOOR_ID)
	var camera := Camera3D.new()
	add_child_autofree(camera)
	camera.make_current()
	# Камера высоко над дверью смотрит вдаль по горизонтали: двери под нижним краем кадра.
	var eye := door.global_position + Vector3(0.0, 30.0, 4.0)
	camera.look_at_from_position(eye, eye + Vector3(0.0, 0.0, -5.0))
	overlay._aim_arrow()
	assert_not_null(overlay._arrow_target, "двери под кадром — стрелка есть")
	assert_gt(overlay._arrow_dir.y, 0.9, "стрелка смотрит вниз")
	var target := overlay._arrow_target
	var direction := overlay._arrow_dir
	overlay.bottom_reserve = func() -> float: return 30.0
	overlay._aim_arrow()
	assert_eq(overlay._arrow_target, target, "цель та же")
	assert_almost_eq(overlay._arrow_dir, direction, Vector2(1e-4, 1e-4), "направление то же")
	var screen := overlay.get_viewport_rect().size
	assert_lt(overlay._arrow_at.y, screen.y, "стрелка на экране")


func test_spawn_places_player_near_object() -> void:
	var player := Node3D.new()
	add_child_autofree(player)
	assert_true(FocusOverlay.place_player(player, _level, DOOR_ID, true), "id найден")
	var door := FocusSets.find_id(_level, DOOR_ID)
	var flat := Vector2(player.global_position.x - door.global_position.x, player.global_position.z - door.global_position.z)
	assert_lt(flat.length(), SPAWN_REACH, "герой у двери")
	assert_gt(flat.length(), 0.5, "но не в ней")
	var facing := -player.global_basis.z
	assert_gt(Vector2(facing.x, facing.z).dot(-flat.normalized()), 0.9, "лицом к двери")


func test_spawn_unknown_id_or_release_keeps_player() -> void:
	var player := Node3D.new()
	add_child_autofree(player)
	player.global_position = Vector3(1.0, 2.0, 3.0)
	assert_false(FocusOverlay.place_player(player, _level, "no_such_object", true))
	assert_push_warning("no_such_object")
	assert_false(FocusOverlay.place_player(player, _level, DOOR_ID, false), "в выпускной сборке — нет")
	assert_eq(player.global_position, Vector3(1.0, 2.0, 3.0), "герой на месте")


func _toggle_press() -> InputEventAction:
	var event := InputEventAction.new()
	event.action = FocusOverlay.TOGGLE_ACTION
	event.pressed = true
	return event


func test_hidden_or_paused_overlay_aims_no_arrow() -> void:
	var overlay := FocusOverlay.attach(_ui, _level, "doors", true)
	if overlay == null:
		fail_test("подсветка не подключилась")
		return
	var door := FocusSets.find_id(_level, DOOR_ID)
	var camera := Camera3D.new()
	add_child_autofree(camera)
	camera.make_current()
	var eye := door.global_position + Vector3(0.0, 1.5, 3.0)
	camera.look_at_from_position(eye, eye + Vector3(0.0, 0.0, 5.0))
	overlay._process(0.0)
	assert_eq(overlay._arrow_target, door, "видна — стрелка к двери за спиной")
	overlay.toggle()
	overlay._process(0.0)
	assert_null(overlay._arrow_target, "скрыта — стрелки нет")
	overlay.toggle()
	get_tree().paused = true
	overlay._process(0.0)
	get_tree().paused = false
	assert_null(overlay._arrow_target, "пауза — стрелки нет")


func test_set_larger_than_limit_is_cut_with_warning() -> void:
	var root := Node3D.new()
	add_child_autofree(root)
	for i: int in FocusOverlay.MAX_MARKED + 1:
		var node := Node3D.new()
		node.name = "crate_%d" % i
		root.add_child(node)
	var sets := FocusSets.new({"sets": {"crates": {"ids": ["crate_*"]}}})
	var overlay := FocusOverlay.attach(_ui, root, "crates", true, sets)
	assert_not_null(overlay)
	if overlay != null:
		assert_eq(overlay.marked().size(), FocusOverlay.MAX_MARKED, "обрезано по пределу")
	assert_push_warning("crates", "предупреждение называет набор")


func test_set_without_objects_warns() -> void:
	var sets := FocusSets.new({"sets": {"ghosts": {"ids": ["no_such_*"]}}})
	assert_null(FocusOverlay.attach(_ui, _level, "ghosts", true, sets), "подсвечивать нечего")
	assert_push_warning("ghosts")


func test_spawn_spot_search_steps_home_then_circles() -> void:
	var feet := Vector3(1.0, 0.0, 1.0)
	var home := Vector3(0.0, 0.0, 1.0)
	var near_wall := func(p: Vector3) -> bool: return p.distance_to(feet) > 0.9
	assert_eq(FocusOverlay.free_spot(feet, home, near_wall), feet + home * 1.0, "шагами по 0,5 м к точке появления")
	var only_side := func(p: Vector3) -> bool: return p.x > feet.x + 0.4
	var side: Variant = FocusOverlay.free_spot(feet, home, only_side)
	assert_not_null(side, "по кругу нашлось")
	if side != null:
		assert_true(only_side.call(side), "и место свободно")
		assert_almost_eq((side as Vector3).distance_to(feet), FocusOverlay.SPAWN_STEP, 1e-4, "на ближнем кольце")
	var above_floor := func(p: Vector3) -> bool: return p.y > feet.y + 0.4
	assert_eq(FocusOverlay.free_spot(feet, home, above_floor), feet + Vector3.UP * FocusOverlay.SPAWN_STEP, "сама точка, но на шаг выше")
	assert_null(FocusOverlay.free_spot(feet, home, func(_p: Vector3) -> bool: return false), "нигде — null")


## Направление стрелки зависит только от позы камеры и объекта: сразу после переноса камеры (без
## кадра) и в `REPEATS` повторах той же позы через кадры — одно и то же. Сглаживание физики
## (интерполяция позы камеры между тактами) на стрелку не влияет.
func test_arrow_direction_is_deterministic() -> void:
	var overlay := FocusOverlay.attach(_ui, _level, "doors", true)
	if overlay == null:
		fail_test("подсветка не подключилась")
		return
	var door := FocusSets.find_id(_level, DOOR_ID)
	var camera := Camera3D.new()
	add_child_autofree(camera)
	camera.make_current()
	var eye := door.global_position + Vector3(-5.0, 1.0, 0.5)
	camera.look_at_from_position(eye, eye + Vector3(0.0, 0.0, -5.0))
	overlay._aim_arrow()
	assert_eq(overlay._arrow_target, door, "дверь справа вне кадра — стрелка к ней сразу, без кадра")
	var first := overlay._arrow_dir
	assert_gt(first.x, 0.5, "и смотрит вправо: %s" % first)
	for i: int in REPEATS:
		await (get_tree().physics_frame if i % 2 == 0 else get_tree().process_frame)
		camera.look_at_from_position(eye, eye + Vector3(0.0, 0.0, -5.0))
		overlay._aim_arrow()
		assert_eq(overlay._arrow_target, door, "повтор %d — та же цель" % i)
		assert_almost_eq(overlay._arrow_dir, first, Vector2(1e-4, 1e-4), "повтор %d — то же направление" % i)
