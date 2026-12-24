extends SceneTree
## Метрики и изовисты уровня без окна (О8): только отчёт, тесты не валит. Читает данные
## `data/levels/<id>/` и собранный мир `levels/<id>/generated/`, пишет `reports/levels/<id>_metrics.json`
## и `.md` с таблицей «метрика — значение — коридор из metrics.toml — в коридоре или нет».
##
##   tools/heavy.sh cpu "метрики уровня" -- "$GODOT" --headless --path game \
##       -s res://tools/level/level_metrics.gd -- <id уровня> [--region=x0,z0,x1,z1 | --region=<зона>]
##
## Регион (`--region`) — метрики части уровня без отдельной копии: прямоугольник на плане XZ (углы в
## любом порядке, края входят) или зона `outdoor.toml` (её прямоугольник). Отчёт —
## `<id>_metrics_<x0>_<z0>_<x1>_<z1>` или `<id>_metrics_<зона>` (.json и .md, регион записан в обоих);
## полный отчёт не перезаписывается. Мир, навмеш и лучи — всего уровня; в метрики идёт только регион:
##
## - Охрана (М13–М18, М22–М24): охранник в регионе, если внутри любая точка его маршрута — узел или
##   точка отрезка между узлами, включая отрезок от последнего узла к первому (патруль ходит по
##   кругу); пост — если внутри точка поста. Такой охранник считается целиком: длина маршрута М16 —
##   весь маршрут (ломаная по точкам без замыкания), окно М18 — весь круг; плотность М14 и М15 —
##   охрана целиком на площадь региона.
## - Изовисты М19 и М20: только глаза внутри (посты и точки по кругу патрулей) и клетки навмеша внутри.
##   Глаза снаружи у границы не учитываются: у края видимая доля занижена, тёмные карманы завышены.
## - Площадь (М1, М2, М14, М15): только навмеш внутри — многоугольники обрезаны по региону.
## - Остальные — по `MetricsRegion.RULES` (столбец «Регион» отчёта); М11 и М12 не ограничиваются
##   регионом: они не считаются.
##
## Код возврата: 0 — отчёт записан; 1 — нет данных, сборки или навигации; 2 — нет аргумента или
## неверный ключ (регион не разобран, нет такой зоны, регион вне уровня).

const TUNING_DIR := "res://data/tuning"
const LEVELS_DIR := "res://data/levels/"
const USAGE := "Использование: level_metrics.gd -- <id уровня> [--region=x0,z0,x1,z1 | --region=<зона>]"
const REGION_KEY := "--region="


func _initialize() -> void:
	_run.call_deferred()


func _run() -> void:
	var args := parse_args(OS.get_cmdline_user_args())
	if args["error"] != "":
		printerr(args["error"])
		printerr(USAGE)
		quit(2)
		return
	quit(await report(args["level_id"], args["region"]))


## Аргументы скрипта: `{level_id, region (текст ключа или null), error}`; `error` не пуст — код 2.
static func parse_args(args: PackedStringArray) -> Dictionary:
	var out := {"level_id": "", "region": null, "error": ""}
	var positional: Array[String] = []
	for arg in args:
		if arg.begins_with(REGION_KEY) and out["region"] == null:
			out["region"] = arg.substr(REGION_KEY.length())
		elif arg.begins_with("--"):
			out["error"] = "неизвестный или повторный ключ: " + arg
		else:
			positional.append(arg)
	if out["error"] == "" and positional.size() != 1:
		out["error"] = "нужен один id уровня"
	if positional.size() == 1:
		out["level_id"] = positional[0]
	return out


## Считает метрики уровня `level_id` (или его региона `region_value` — значение `--region`) и пишет
## отчёт; возвращает код выхода.
func report(level_id: String, region_value: Variant = null) -> int:
	var config := GameConfig.load_from(TUNING_DIR)
	if config == null:
		return 1
	var level := LevelData.load(LEVELS_DIR + level_id, config)
	if not level.ok():
		for error in level.errors():
			printerr(error)
		return 1
	var data := level.to_dictionary()
	var region := MetricsRegion.whole_level()
	if region_value != null:
		var parsed := MetricsRegion.parse(region_value, data)
		if parsed["error"] != "":
			printerr(parsed["error"])
			printerr(USAGE)
			return 2
		region = parsed["region"]
	var path := LevelReport.generated_dir(level_id) + level_id + "_world.tscn"
	if not ResourceLoader.exists(path):
		printerr("нет собранного уровня ", path)
		return 1
	var viewport := SubViewport.new()
	viewport.own_world_3d = true
	viewport.render_target_update_mode = SubViewport.UPDATE_DISABLED
	root.add_child(viewport)
	var world := (load(path) as PackedScene).instantiate() as Node3D
	viewport.add_child(world)
	var map := world.get_world_3d().navigation_map
	var nav_region := world.get_node_or_null(^"Navigation") as NavigationRegion3D
	if nav_region == null or nav_region.navigation_mesh == null:
		printerr("в собранном уровне нет навмеша: ", path)
		viewport.queue_free()
		return 1
	if not await _navigation_ready(map, data):
		printerr("карта навигации не поднялась за nav_ready_frames кадров")
		viewport.queue_free()
		return 1
	var navmesh := nav_region.navigation_mesh
	var rows := LevelMetrics.compute(data, config, world, map, navmesh, region)
	var error := MetricsReport.write(level_id, rows, MetricsReport.REPORTS_DIR, region)
	viewport.queue_free()
	if error != OK:
		printerr("отчёт не записан: ", error_string(error))
		return 1
	print(MetricsReport.markdown(level_id, rows, region))
	return 0


## Карта навигации приняла собранный мир: от старта строится путь (ждёт до `nav_ready_frames`).
func _navigation_ready(map: RID, data: Dictionary) -> bool:
	var start := LevelDataMath.point(((data["level"] as Dictionary)["start"] as Dictionary)["position"])
	var nav_frames := int(((data["metrics"] as Dictionary)["checks"] as Dictionary)["nav_ready_frames"])
	for i in nav_frames:
		await physics_frame
		if not NavigationServer3D.map_get_path(map, start, start + Vector3.RIGHT, false).is_empty():
			return true
	return false
