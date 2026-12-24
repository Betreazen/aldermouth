extends SceneTree
## Сборщик уровня без окна: читает `data/levels/<id>/` через `LevelData` и пишет
## `levels/<id>/generated/<id>_world.tscn`, `<id>_nav.res` и `build_report.json`.
##
##   tools/heavy.sh cpu "сборка уровня" -- "$GODOT" --headless --path game \
##       -s res://tools/level/build_level.gd -- <id уровня>
##
## Код возврата: 0 — собрано; 1 — ошибка данных или записи (сообщения — в stderr); 2 — нет аргумента.

const TUNING_DIR := "res://data/tuning"


func _initialize() -> void:
	_run.call_deferred()


func _run() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() != 1:
		printerr("Использование: build_level.gd -- <id уровня>")
		quit(2)
		return
	quit(await build(args[0]))


## Собирает уровень `level_id`; возвращает код выхода.
func build(level_id: String) -> int:
	var started := Time.get_ticks_msec()
	var config := GameConfig.load_from(TUNING_DIR)
	if config == null:
		printerr("настройки не загрузились: ", TUNING_DIR)
		return 1
	var level := LevelData.load(LevelReport.LEVELS_DIR + level_id, config)
	if not level.ok():
		for error in level.errors():
			printerr(error)
		return 1
	var data := level.to_dictionary()
	var missing := LevelBuilder.missing_lamp_presets(data)
	for problem in missing:
		printerr(problem)
	if not missing.is_empty():
		return 1
	var world := LevelBuilder.build_world(data, config)
	root.add_child(world)
	# Блоки строят коллизию в _ready; кадр — чтобы формы встали в мир до разбора навмеша.
	await physics_frame
	var dir := LevelReport.generated_dir(level_id)
	DirAccess.make_dir_recursive_absolute(dir)
	var navmesh := LevelNavigation.bake(world, data, config)
	var nav_path := dir + level_id + "_nav.res"
	var error := ResourceSaver.save(navmesh, nav_path, ResourceSaver.FLAG_CHANGE_PATH)
	if error != OK:
		printerr("навмеш не сохранён: %s (%s)" % [nav_path, error_string(error)])
		world.queue_free()
		return 1
	LevelBuilder.navigation_region(world).navigation_mesh = navmesh
	var scene := PackedScene.new()
	error = scene.pack(world)
	var world_path := dir + level_id + "_world.tscn"
	if error == OK:
		error = ResourceSaver.save(scene, world_path)
	if error != OK:
		printerr("мир не сохранён: %s (%s)" % [world_path, error_string(error)])
		world.queue_free()
		return 1
	var nodes := LevelBuilder.count_nodes(world)
	var seconds := (Time.get_ticks_msec() - started) / 1000.0
	error = LevelReport.write(level_id, LevelReport.inputs(level_id, data), nodes, seconds)
	if error != OK:
		printerr("отчёт сборки не записан: ", error_string(error))
		world.queue_free()
		return 1
	print("собран уровень %s: узлов %d, %.1f с, полигонов навмеша %d" % [level_id, nodes, seconds, navmesh.get_polygon_count()])
	world.queue_free()
	return 0
