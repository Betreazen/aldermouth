extends GutTest
## `LevelData`: данные уровня из ядра для Godot. Фикстура — копия минимальной
## фикстуры ядра (`rust/crates/stealth_core/tests/fixtures/levels/minimal/`).

const FIXTURE := "res://tests/fixtures/levels/minimal"
const TUNING := "res://data/tuning"
## Испорченная копия фикстуры пишется сюда.
var _broken := TestDirs.path("levels/broken_minimal")

var _config: GameConfig


func before_all() -> void:
	_config = GameConfig.load_from(TUNING)


func test_minimal_fixture_loads() -> void:
	var level := LevelData.load(FIXTURE, _config)
	assert_true(level.ok(), "ошибки: %s" % [level.errors()])
	assert_eq(level.errors().size(), 0)


func test_dictionary_has_the_building_and_its_entrances() -> void:
	var data := LevelData.load(FIXTURE, _config).to_dictionary()
	assert_eq((data["level"] as Dictionary)["id"], "minimal")
	var buildings: Array = data["buildings"]
	assert_eq(buildings.size(), 1)
	var warehouse: Dictionary = buildings[0]
	assert_eq(warehouse["id"], "warehouse")
	var entrances: Array = warehouse["entrances"]
	assert_eq(entrances.size(), 2)
	var front: Dictionary = entrances[0]
	assert_eq(front["kind"], "door")
	assert_eq(front["door"], "warehouse.d1")
	assert_eq(front["level"], 1)
	assert_eq(front["base"], [5.0, 0.0, 8.0])
	assert_false((entrances[1] as Dictionary).has("door"), "нет Option-поля — нет и ключа")


func test_queries_answer_from_level_data() -> void:
	var level := LevelData.load(FIXTURE, _config)
	var room := level.room_at(Vector3(1, 3, 4))
	assert_eq(room["building"], "warehouse")
	assert_eq(room["level"], 1)
	assert_eq(room["room"], "warehouse.gallery")
	assert_eq(level.room_at(Vector3(15, 0, 15)), {})
	assert_eq(level.surface_at(Vector3(5, 3.2, 9)), &"wood", "навес над дверью")
	assert_eq(level.surface_at(Vector3(100, 0, 100)), &"", "вне всех зон")


func test_broken_copy_reports_the_field_path() -> void:
	_copy_dir(FIXTURE, _broken)
	var path := _broken.path_join("buildings/warehouse.toml")
	var text := FileAccess.get_file_as_string(path)
	var file := FileAccess.open(path, FileAccess.WRITE)
	file.store_string(text.replace('door = "warehouse.d1"', 'door = "warehouse.d9"'))
	file.close()
	var level := LevelData.load(_broken, _config)
	assert_false(level.ok())
	var errors := level.errors()
	assert_eq(errors.size(), 1, "ошибки: %s" % [errors])
	if errors.size() > 0:
		assert_string_contains(errors[0], 'buildings/warehouse.toml: entrances[0] "warehouse.v1".door')
	assert_eq(level.to_dictionary(), {})


func _copy_dir(from: String, to: String) -> void:
	DirAccess.make_dir_recursive_absolute(to)
	for file_name: String in DirAccess.get_files_at(from):
		DirAccess.copy_absolute(from.path_join(file_name), to.path_join(file_name))
	for sub: String in DirAccess.get_directories_at(from):
		_copy_dir(from.path_join(sub), to.path_join(sub))
