extends GutTest
## Сервисы потока сцен: каждая новая миссия (старт, перезапуск, выбор из меню) берёт
## настройки с диска заново, как прежний перезапуск сценой; подменённые тестом сервисы остаются.

const APP_SCENE := "res://app/app.tscn"
const POLYGON := "test_polygon"
## Временная копия каталога настроек: её правят тесты.
var _tuning_copy := TestDirs.path("tuning_copy")
const TUNED_FILE := "abilities.toml"
const TUNED_PATH := "abilities.takedown.engage_distance"
const TUNED_LINE := "engage_distance = 2.4 "
const RETUNED_LINE := "engage_distance = 2.5 "
const RETUNED_VALUE := 2.5

var _app: App
var _tuning_directory: Variant


func before_each() -> void:
	_tuning_directory = ProjectSettings.get_setting(GameServices.TUNING_DIRECTORY_SETTING)
	_app = (load(APP_SCENE) as PackedScene).instantiate() as App
	_app.autostart = false
	get_tree().root.add_child(_app)


func after_each() -> void:
	ProjectSettings.set_setting(GameServices.TUNING_DIRECTORY_SETTING, _tuning_directory)
	_app.queue_free()
	await get_tree().process_frame
	await get_tree().process_frame
	_remove_tuning_copy()


func test_restart_reads_tuning_from_disk_again() -> void:
	assert_true(_make_tuning_copy(), "копия настроек сделана")
	ProjectSettings.set_setting(GameServices.TUNING_DIRECTORY_SETTING, _tuning_copy)
	assert_true(await _start(), "миссия началась на копии настроек")
	var before := float(_app.flow.session.context.config.value(TUNED_PATH))
	assert_ne(before, RETUNED_VALUE, "до правки — прежнее число")

	assert_true(_retune(), "число в копии поправлено")
	_app.flow.restart()
	await SceneHelpers.wait_loaded(_app)
	assert_eq(_app.flow.state, SceneFlow.State.MISSION, "перезапуск собрал миссию")
	assert_almost_eq(float(_app.flow.session.context.config.value(TUNED_PATH)), RETUNED_VALUE, 1e-6,
		"после перезапуска — число с диска")


func test_menu_choice_reads_tuning_from_disk_again() -> void:
	assert_true(_make_tuning_copy(), "копия настроек сделана")
	ProjectSettings.set_setting(GameServices.TUNING_DIRECTORY_SETTING, _tuning_copy)
	assert_true(await _start(), "первая миссия")
	_app.flow.show_menu()
	assert_true(_retune(), "число в копии поправлено")
	assert_true(await _start(), "миссия из меню")
	assert_almost_eq(float(_app.flow.session.context.config.value(TUNED_PATH)), RETUNED_VALUE, 1e-6,
		"новая миссия — с новыми настройками")


func test_overridden_services_survive_restart() -> void:
	var config := GameServices.load_config()
	var graphics := GameServices.load_graphics(config)
	_app.services.override(config, graphics)
	assert_true(await _start(), "миссия на подменённых сервисах")
	assert_true(_app.flow.session.context.config == config, "сессия получила подменённые настройки")
	_app.flow.restart()
	await SceneHelpers.wait_loaded(_app)
	assert_true(_app.flow.session.context.config == config, "перезапуск не перечитал подменённое")

	_app.services.clear_override()
	_app.flow.restart()
	await SceneHelpers.wait_loaded(_app)
	assert_false(_app.flow.session.context.config == config, "без подмены — снова с диска")


# --- Помощники -----------------------------------------------------------------------------------

func _start() -> bool:
	_app.flow.start_level(POLYGON)
	await SceneHelpers.wait_loaded(_app)
	return _app.flow.state == SceneFlow.State.MISSION


func _make_tuning_copy() -> bool:
	var source := str(_tuning_directory)
	if DirAccess.make_dir_recursive_absolute(_tuning_copy) != OK:
		return false
	for file in DirAccess.get_files_at(source):
		if file.get_extension() == "toml" and DirAccess.copy_absolute(source.path_join(file), _tuning_copy.path_join(file)) != OK:
			return false
	return true


func _retune() -> bool:
	var path := _tuning_copy.path_join(TUNED_FILE)
	var text := FileAccess.get_file_as_string(path)
	if not text.contains(TUNED_LINE):
		return false
	var file := FileAccess.open(path, FileAccess.WRITE)
	if file == null:
		return false
	file.store_string(text.replace(TUNED_LINE, RETUNED_LINE))
	file.close()
	return true


func _remove_tuning_copy() -> void:
	if not DirAccess.dir_exists_absolute(_tuning_copy):
		return
	for file in DirAccess.get_files_at(_tuning_copy):
		DirAccess.remove_absolute(_tuning_copy.path_join(file))
	DirAccess.remove_absolute(_tuning_copy)
