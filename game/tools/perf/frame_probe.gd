extends SceneTree
## Замер времени кадра по точкам уровня («Протокол замера»). Точки — неподвижные
## камеры из `metrics.toml [[perf_points]]` уровня сцены `main.tscn`: игрок ставится ступнями в точку,
## взгляд — рысканье и наклон точки. Окно 1280 × 720, без VSync и ограничения кадров, пресет графики —
## аргумент; в каждой точке — прогрев, затем замер. Пишет среднее FPS, среднее время кадра и 99-й
## перцентиль по id точки в `reports/perf/<метка>.json` и в stdout.
##
##   tools/heavy.sh measure "замер кадра" -- "$GODOT" --path game -s res://tools/perf/frame_probe.gd \
##       -- <метка> <пресет графики> [--check]
##
## `--check` — только прочитать точки и пресет и выйти (без замера; можно без окна).
## Код возврата: 0 — готово; 1 — нет точек, пресета или данных уровня; 2 — не те аргументы.

const MAIN_SCENE := "res://main.tscn"
const TUNING_DIR := "res://data/tuning"
const LEVELS_DIR := "res://data/levels/"
const REPORTS_DIR := "res://reports/perf/"
const CHECK_FLAG := "--check"
const WINDOW_SIZE := Vector2i(1280, 720)
## Кадров прогрева и замера в каждой точке.
const WARMUP_FRAMES := 180
const SAMPLE_FRAMES := 900
const PERCENTILE := 0.99


func _initialize() -> void:
	_run.call_deferred()


func _run() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() < 2 or args.size() > 3 or (args.size() == 3 and args[2] != CHECK_FLAG):
		printerr("Использование: frame_probe.gd -- <метка> <пресет графики> [--check]")
		quit(2)
		return
	var config := GameConfig.load_from(TUNING_DIR)
	# Только пресет поставки: выбор и переопределения игрока (user://) в замер не попадают.
	var graphics: GraphicsSettings = null
	if config != null:
		graphics = GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, "", LevelGraphics.max_lamp_reach(config))
	if graphics == null or not graphics.set_preset(args[1]):
		printerr("нет пресета графики «%s» или настройки не читаются" % args[1])
		quit(1)
		return
	if args.size() == 2:
		DisplayServer.window_set_size(WINDOW_SIZE)
		DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
		Engine.max_fps = 0
	var main := (load(MAIN_SCENE) as PackedScene).instantiate() as Main
	root.add_child(main)
	await SceneHelpers.frames(self, 10)
	main.apply_graphics(graphics.effective())
	var points := perf_points(main.context.config, main.level.level_id)
	if points.is_empty():
		printerr("у уровня %s нет точек замера (metrics.toml [[perf_points]])" % main.level.level_id)
		quit(1)
		return
	if args.size() == 3:
		for point in points:
			print("точка %s: %s, рысканье %s°, наклон %s°" % [point["id"], point["position"], point["yaw_deg"], point["pitch_deg"]])
		quit(0)
		return
	var results: Array[Dictionary] = []
	for point in points:
		main.context.player.place_at(LevelDataMath.point(point["position"]))
		main.context.player.rotation.y = deg_to_rad(float(point["yaw_deg"]))
		main.context.player.camera.set_pitch_deg(float(point["pitch_deg"]))
		main.context.player.input_source = PlayerInput.idle
		results.append(await _measure(point))
	var report := {
		"label": args[0],
		"level": main.level.level_id,
		"graphics_preset": args[1],
		"window": [WINDOW_SIZE.x, WINDOW_SIZE.y],
		"renderer": RenderingServer.get_video_adapter_name(),
		"godot": Engine.get_version_info()["string"],
		"points": results,
	}
	DirAccess.make_dir_recursive_absolute(REPORTS_DIR)
	var file := FileAccess.open(REPORTS_DIR + args[0] + ".json", FileAccess.WRITE)
	if file == null:
		printerr("отчёт не записан: %s (%s)" % [REPORTS_DIR + args[0] + ".json", error_string(FileAccess.get_open_error())])
		quit(1)
		return
	file.store_string(JSON.stringify(report, "  ", false) + "\n")
	quit(0)


## Точки замера уровня `level_id` из его `metrics.toml`; пусто — данные не читаются или точек нет.
static func perf_points(config: GameConfig, level_id: String) -> Array[Dictionary]:
	var data := LevelData.load(LEVELS_DIR + level_id, config).to_dictionary()
	var out: Array[Dictionary] = []
	if data.is_empty():
		return out
	for point: Dictionary in (data["metrics"] as Dictionary)["perf_points"]:
		out.append(point)
	return out


func _measure(point: Dictionary) -> Dictionary:
	for i in WARMUP_FRAMES:
		await process_frame
	var times := PackedFloat64Array()
	var last := Time.get_ticks_usec()
	for i in SAMPLE_FRAMES:
		await process_frame
		var now := Time.get_ticks_usec()
		times.append((now - last) / 1000.0)
		last = now
	var total := 0.0
	for t in times:
		total += t
	var sorted := times.duplicate()
	sorted.sort()
	var mean := total / times.size()
	var p99 := sorted[mini(sorted.size() - 1, int(sorted.size() * PERCENTILE))]
	var out := {
		"id": point["id"],
		"label": point["label"],
		"position": point["position"],
		"yaw_deg": point["yaw_deg"],
		"pitch_deg": point["pitch_deg"],
		"fps_mean": snappedf(1000.0 / mean, 0.1),
		"frame_ms_mean": snappedf(mean, 0.001),
		"frame_ms_p99": snappedf(p99, 0.001),
	}
	print("точка %s: %.1f FPS, кадр %.2f мс, 99-й перцентиль %.2f мс" % [point["id"], out["fps_mean"], mean, p99])
	return out
