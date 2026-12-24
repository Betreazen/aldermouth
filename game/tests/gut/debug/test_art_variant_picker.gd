extends GutTest
## Выбор варианта оформления — отладочный интерфейс:
## подключается только в отладочной сборке, листает варианты уровня действием и
## показывает имя. Переключатель уровня интерфейса не строит.

const NAMES := ["Камень", "Дерево", "Сланец"]

var _ui: Control
var _level: Node3D
var _switcher: ArtVariantSwitcher


func before_each() -> void:
	_ui = Control.new()
	add_child_autofree(_ui)
	_level = Node3D.new()
	add_child_autofree(_level)
	_switcher = ArtVariantSwitcher.new()
	for display_name: String in NAMES:
		_switcher.variants.append(_variant_scene(display_name))
	_level.add_child(_switcher)


func test_release_build_attaches_nothing() -> void:
	assert_null(ArtVariantPicker.attach(_ui, _level, false), "в выпускной сборке выбора нет")
	assert_eq(_ui.get_child_count(), 0, "в интерфейс ничего не добавлено")


func test_level_without_switcher_attaches_nothing() -> void:
	var bare := Node3D.new()
	add_child_autofree(bare)
	assert_null(ArtVariantPicker.attach(_ui, bare, true), "у уровня нет вариантов")
	assert_eq(_ui.get_child_count(), 0)


func test_debug_build_cycles_variants_and_shows_name() -> void:
	var picker := ArtVariantPicker.attach(_ui, _level, true)
	assert_not_null(picker, "в отладочной сборке выбор подключён")
	if picker == null:
		return
	assert_true(picker.get_parent() == _ui, "выбор — в интерфейсе, а не в уровне")
	assert_false(picker.visible, "до переключения имени нет")
	assert_eq(_switcher.current_index(), 0)
	for expected: int in [1, 2, 0]:
		picker._unhandled_input(_cycle_press())
		assert_eq(_switcher.current_index(), expected, "следующий по кругу")
	assert_true(picker.visible, "имя варианта видно")
	assert_eq(picker.text, NAMES[0])


func test_switcher_builds_no_interface() -> void:
	var methods := (_switcher.get_script() as Script).get_script_method_list().map(func(m: Dictionary) -> String: return m["name"])
	assert_false(methods.has("_unhandled_input"), "переключатель сам ввод не ловит")
	_switcher.select(1)
	assert_eq(_switcher.find_children("*", "CanvasItem", true, false).size(), 0, "своих узлов интерфейса нет")
	assert_eq(_switcher.current_name(), NAMES[1])


func _cycle_press() -> InputEventAction:
	var event := InputEventAction.new()
	event.action = ArtVariantPicker.CYCLE_ACTION
	event.pressed = true
	return event


func _variant_scene(display_name: String) -> PackedScene:
	var root := ArtVariant.new()
	root.display_name = display_name
	var scene := PackedScene.new()
	scene.pack(root)
	root.free()
	return scene
