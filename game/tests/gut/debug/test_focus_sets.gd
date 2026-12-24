extends GutTest
## Наборы режима проверки из данных (`data/debug/focus.toml`): набор находит объекты собранного
## полигона по классу, группе, архетипу охраны и шаблону id; неизвестный набор — пусто.

const POLYGON_SCENE := "res://levels/test_polygon/test_polygon.tscn"
const DOOR_ID := "test_house.d1"
## Фикстура с наборами уровня (`focus.toml` в папке данных уровня).
const FIXTURE_LEVEL := "res://tests/fixtures/levels/minimal"

var _sets: FocusSets


func before_each() -> void:
	_sets = FocusSets.load_file(FocusSets.DATA_PATH)


func test_data_file_names_sets() -> void:
	for name: String in ["doors", "stairs", "noble", "hang_edges", "challenge"]:
		assert_true(_sets.has(name), "набор %s есть в данных" % name)
	assert_false(_sets.has("no_such_set"))
	assert_false(_sets.title("doors").is_empty(), "у набора есть подпись")


func test_doors_find_polygon_house_door() -> void:
	var level := _polygon()
	var ids := _ids(_sets.find("doors", level))
	assert_has(ids, DOOR_ID, "двери полигона — с дверью дома")
	assert_eq(ids.size(), level.doors().size(), "только двери и все двери")


func test_stairs_and_hang_edges_find_polygon_objects() -> void:
	var level := _polygon()
	var stairs := _ids(_sets.find("stairs", level))
	assert_has(stairs, "test_house.fire_escape", "пожарная лестница")
	assert_has(stairs, "StairS1", "лестница интерьера")
	assert_has(_ids(_sets.find("hang_edges", level)), "hang_ledge", "уступ для виса")


func test_archetype_rule_finds_guard() -> void:
	var sets := FocusSets.new({"sets": {"vip": {"archetypes": ["noble"]}}})
	var root := Node3D.new()
	# Вне дерева: голый Guard без своей сцены не готовится (`_ready`), правилу это не нужно.
	autofree(root)
	var noble := Guard.new()
	noble.archetype = &"noble"
	noble.content_id = "boss"
	var plain := Guard.new()
	plain.content_id = "grunt"
	root.add_child(noble)
	root.add_child(plain)
	assert_eq(_ids(sets.find("vip", root)), PackedStringArray(["boss"]))


func test_group_and_id_pattern_rules() -> void:
	var sets := FocusSets.new({"sets": {"marked": {"groups": ["probe"], "ids": ["crate_*"]}}})
	var root := Node3D.new()
	add_child_autofree(root)
	for name: String in ["crate_low", "fence", "lamp"]:
		var node := Node3D.new()
		node.name = name
		root.add_child(node)
	root.get_node("lamp").add_to_group(&"probe")
	assert_eq(_ids(sets.find("marked", root)), PackedStringArray(["crate_low", "lamp"]))


func test_unknown_set_finds_nothing() -> void:
	assert_eq(_sets.find("no_such_set", _polygon()).size(), 0)


func test_find_id_by_content_id_and_name() -> void:
	var level := _polygon()
	var door := FocusSets.find_id(level, DOOR_ID)
	assert_not_null(door, "дверь по content_id")
	assert_eq(FocusSets.node_id(door), DOOR_ID)
	assert_not_null(FocusSets.find_id(level, "hang_ledge"), "блок по имени")
	assert_null(FocusSets.find_id(level, "no_such_object"))


func _polygon() -> Level:
	var level := (load(POLYGON_SCENE) as PackedScene).instantiate() as Level
	add_child_autofree(level)
	return level


func _ids(nodes: Array[Node3D]) -> PackedStringArray:
	var out := PackedStringArray()
	for node in nodes:
		out.append(FocusSets.node_id(node))
	return out


func test_level_file_adds_and_overrides_sets() -> void:
	var sets := FocusSets.for_level(FIXTURE_LEVEL)
	assert_true(sets.has("crates"), "набор уровня добавлен")
	assert_true(sets.has("noble"), "общие наборы на месте")
	assert_eq(sets.title("doors"), "Двери склада", "набор уровня заменяет общий с тем же именем")
	assert_eq(sets.spawn_distance(), 3.0, "и настройки --spawn")
	var root := Node3D.new()
	add_child_autofree(root)
	var crate := Node3D.new()
	crate.name = "crate"
	root.add_child(crate)
	assert_eq(_ids(sets.find("crates", root)), PackedStringArray(["crate"]))


func test_level_without_file_gets_common_sets() -> void:
	var sets := FocusSets.for_level("res://data/levels/no_such_level")
	assert_eq(sets.names(), _sets.names(), "файла уровня нет — только общие")
	assert_eq(sets.title("doors"), _sets.title("doors"))


func test_rule_of_wrong_type_is_skipped_with_warning() -> void:
	var sets := FocusSets.new({"sets": {"mixed": {"groups": "probe", "ids": ["crate", 3], "classes": ["Door"]}}})
	assert_push_warning("groups", "правило не массивом — предупреждение")
	assert_push_warning("ids", "массив не из строк — предупреждение")
	var root := Node3D.new()
	add_child_autofree(root)
	var crate := Node3D.new()
	crate.name = "crate"
	crate.add_to_group(&"probe")
	root.add_child(crate)
	assert_eq(sets.find("mixed", root).size(), 0, "пропущенные правила не срабатывают, без ошибки")


func test_set_that_is_not_a_table_is_dropped_with_warning() -> void:
	var sets := FocusSets.new({"sets": {"broken": ["Door"]}})
	assert_push_warning("broken")
	assert_false(sets.has("broken"))


func test_empty_level_file_is_not_an_error() -> void:
	var dir := TestDirs.path("focus_empty_level")
	DirAccess.make_dir_recursive_absolute(dir)
	FileAccess.open(dir.path_join(FocusSets.LEVEL_FILE), FileAccess.WRITE).close()
	var sets := FocusSets.for_level(dir)
	assert_eq(sets.names(), _sets.names(), "пустой файл уровня — только общие наборы, без ошибки")
	DirAccess.remove_absolute(dir.path_join(FocusSets.LEVEL_FILE))
	DirAccess.remove_absolute(dir)
