extends GutTest
## Все пути настроек, которые запрашивает GDScript, существуют.
##
## Скрипты объявляют пути константами `*_PATH` вверху файла; тест собирает их простым разбором текста
## во всех `.gd` проекта (кроме `addons/` и `.godot/`) и спрашивает каждый у `GameConfig.value`.
## Правило: константа пути — обычная строка `"…"` (не `&"…"`) с точкой внутри, иначе тест её не
## увидит; константы `*_PATH` без точки и пути файлов `res://` в настройки не смотрят и пропускаются.
## Пути, собранные из частей (архетип → профиль, GuardTuningPaths), перечислены явным списком.

const TUNING_DIRECTORY := "res://data/tuning"
const SKIPPED_DIRECTORIES: Array[String] = ["res://addons", "res://.godot"]
const PATH_CONSTANT := "(?m)^const\\s+([A-Z0-9_]+_PATH)\\s*(?::=|:\\s*String\\s*=)\\s*\"([^\"]+)\""
## Архетипы guards.toml.
const ARCHETYPES: Array[StringName] = [&"guard", &"noble"]


func test_every_tuning_path_in_scripts_exists() -> void:
	var config := GameConfig.load_from(TUNING_DIRECTORY)
	assert_not_null(config, "настройки загружаются")
	if config == null:
		return
	var paths := _collect_paths("res://")
	assert_gt(paths.size(), 0, "в скриптах есть пути настроек")
	for path: String in paths:
		assert_not_null(config.value(path), "настройка «%s» (%s)" % [path, paths[path]])


## Полные составные пути для каждого архетипа: те, что собирают GuardTuningPaths и guard.gd.
func test_composite_guard_paths_exist() -> void:
	var config := GameConfig.load_from(TUNING_DIRECTORY)
	var paths: Array[String] = [
		"guards.archetypes.guard.perception",
		"guards.archetypes.guard.behaviour",
		"guards.archetypes.noble.perception",
		"guards.archetypes.noble.behaviour",
		"guards.archetypes.guard.hood",
		"guards.archetypes.noble.hood",
		"perception.profiles.guard.vision",
		"perception.profiles.noble.vision",
		"guards.behaviours.guard.arrive_distance",
		"guards.behaviours.noble.arrive_distance",
	]
	for path: String in paths:
		assert_not_null(config.value(path), "настройка «%s»" % path)
	for archetype: StringName in ARCHETYPES:
		var vision := GuardTuningPaths.vision(config, archetype)
		assert_true(vision.has("near_range"), "зрение архетипа %s" % archetype)
		var behaviour := GuardTuningPaths.behaviour(config, archetype)
		assert_true(behaviour.has(Guard.ARRIVE_DISTANCE_KEY), "поведение архетипа %s" % archetype)


func test_value_returns_numbers_and_section_returns_tables() -> void:
	var config := GameConfig.load_from(TUNING_DIRECTORY)
	assert_eq(typeof(config.value("player.locomotion.walk_speed")), TYPE_FLOAT, "число — float")
	assert_eq(typeof(config.value("simulation.perception.max_sensor_updates_per_tick")), TYPE_INT, "целое — int")
	for channel: String in ["vision", "hearing"]:
		var path := "simulation.perception.max_%s_rays_per_tick" % channel
		assert_eq(typeof(config.value(path)), TYPE_INT, "потолок лучей %s — int" % channel)
	var camera := config.section("player.camera")
	assert_true(camera.has("fov_deg"), "раздел камеры содержит fov_deg")
	assert_eq(camera["fov_deg"], config.value("player.camera.fov_deg"), "раздел и путь дают одно значение")


## Путь → «файл: константа» для всех констант путей настроек в скриптах под `directory`.
func _collect_paths(directory: String) -> Dictionary:
	var found := {}
	var regex := RegEx.create_from_string(PATH_CONSTANT)
	for file: String in _scripts(directory):
		var text := FileAccess.get_file_as_string(file)
		for m: RegExMatch in regex.search_all(text):
			var path := m.get_string(2)
			if path.contains(".") and not path.begins_with("res://"):
				found[path] = "%s: %s" % [file, m.get_string(1)]
	return found


func _scripts(directory: String) -> Array[String]:
	var files: Array[String] = []
	for name: String in DirAccess.get_files_at(directory):
		if name.get_extension() == "gd":
			files.append(directory.path_join(name))
	for name: String in DirAccess.get_directories_at(directory):
		var child := directory.path_join(name)
		if child not in SKIPPED_DIRECTORIES:
			files.append_array(_scripts(child))
	return files
