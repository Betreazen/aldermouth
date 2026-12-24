class_name LevelReport
extends RefCounted
## Отчёт сборки `build_report.json` и хеш её входов (проверка 2).
##
## Свежесть сборки — только по хешу входов: Godot при сохранении выдаёт новые id, побайтово сборка не
## повторяется. Входы: все файлы папки уровня, `data/tuning/*.toml`, сцены интерьеров из данных,
## `data/art/facade_*.json` и `assets/kit_facade/kit_manifest.json`, если они есть, а также код сборщика
## (`tools/level/level_builder/*.gd`, `build_level.gd` и общие функции из `features/`) и всё, что он
## подставляет в мир: сцены двери, лестницы, неба и зоны эвакуации, пресеты ламп, материалы блоков.
## Хеш — SHA-256 конкатенации «путь, перевод строки, байты файла» в порядке путей (переводы строк — LF
## по `.gitattributes`, поэтому хеш одинаков на всех ОС).

const LEVELS_DIR := "res://data/levels/"
const TUNING_DIR := "res://data/tuning/"
const ART_DIR := "res://data/art/"
const KIT_MANIFEST := "res://assets/kit_facade/kit_manifest.json"
const REPORT_NAME := "build_report.json"
## Файлы папки данных уровня, которые сборщик не читает: не входы сборки (наборы режима проверки,
## `FocusSets.LEVEL_FILE`) — их правка не делает сборку устаревшей.
const NOT_INPUTS: Array[String] = ["focus.toml"]
## Код сборщика: точка входа и его части (скрипт метрик и прочие инструменты `tools/level/` — не входы).
const BUILDER_DIR := "res://tools/level/level_builder/"
const BUILDER_ENTRY := "res://tools/level/build_level.gd"


## Папка собранного уровня: `res://levels/<id>/generated/`.
static func generated_dir(level_id: String) -> String:
	return "res://levels/%s/generated/" % level_id


## Входы сборки уровня `level_id` по порядку путей. Папка данных — `data_dir` (по умолчанию
## поставляемая), интерьеры — из словаря данных `data`.
static func inputs(level_id: String, data: Dictionary, data_dir: String = "") -> PackedStringArray:
	var dir := data_dir if not data_dir.is_empty() else LEVELS_DIR + level_id
	var files: Array[String] = []
	_collect(dir, files)
	for name in DirAccess.get_files_at(TUNING_DIR):
		if name.get_extension() == "toml":
			files.append(TUNING_DIR + name)
	for b: Dictionary in data["buildings"]:
		if b.has("interior"):
			files.append(String(b["interior"]))
	for name in DirAccess.get_files_at(ART_DIR):
		if name.begins_with("facade_") and name.get_extension() == "json":
			files.append(ART_DIR + name)
	if FileAccess.file_exists(KIT_MANIFEST):
		files.append(KIT_MANIFEST)
	files.append_array(builder_inputs())
	var shipped := LEVELS_DIR + level_id
	files.sort_custom(func(a: String, b: String) -> bool: return _logical(a, dir, shipped) < _logical(b, dir, shipped))
	return PackedStringArray(files)


## Код сборщика и всё, что он подставляет в мир (пути берутся из констант самих модулей сборщика,
## поэтому список не расходится с кодом).
static func builder_inputs() -> Array[String]:
	var out: Array[String] = []
	_collect_ext(BUILDER_DIR, "gd", out)
	out.append(BUILDER_ENTRY)
	for script: Script in [FacadeLayout, LevelDataMath, LevelGeometry.BLOCK_SCRIPT, RoomVolume]:
		out.append(script.resource_path)
	for scene: Resource in [LevelDoors.DOOR_SCENE, LevelDoors.LADDER_SCENE, LevelBuilder.NIGHT_SKY, LevelBuilder.EXTRACTION]:
		out.append(scene.resource_path)
	out.append(LevelGeometry.BLOCKOUT_SHADER)
	for dir: String in [LevelBuilder.LAMP_PRESETS_DIR, LevelGeometry.MATERIALS_DIR, LevelGeometry.BLOCKOUT_DIR]:
		for name in DirAccess.get_files_at(dir):
			if name.get_extension() == "tres":
				out.append(dir + name)
	return out


## SHA-256 входов в шестнадцатеричном виде. Файлы копии данных (`data_dir`, например в `user://`)
## входят под путём поставляемой папки уровня: хеш зависит от содержимого, а не от места копии.
static func input_hash(level_id: String, paths: PackedStringArray, data_dir: String = "") -> String:
	var shipped := LEVELS_DIR + level_id
	var ctx := HashingContext.new()
	ctx.start(HashingContext.HASH_SHA256)
	for path in paths:
		ctx.update((_logical(path, data_dir, shipped) + "\n").to_utf8_buffer())
		ctx.update(FileAccess.get_file_as_bytes(path))
	return ctx.finish().hex_encode()


## Пишет отчёт сборки: хеш входов, входы, число узлов, время сборки.
static func write(level_id: String, paths: PackedStringArray, node_count: int, seconds: float) -> Error:
	var report := {
		"level_id": level_id,
		"input_hash": input_hash(level_id, paths),
		"inputs": Array(paths),
		"node_count": node_count,
		"build_seconds": snappedf(seconds, 0.01),
		"godot": Engine.get_version_info()["string"],
	}
	var file := FileAccess.open(generated_dir(level_id) + REPORT_NAME, FileAccess.WRITE)
	if file == null:
		return FileAccess.get_open_error()
	file.store_string(JSON.stringify(report, "  ", false) + "\n")
	return OK


## Отчёт сборки уровня или пустой словарь, если его нет.
static func read(level_id: String) -> Dictionary:
	var path := generated_dir(level_id) + REPORT_NAME
	if not FileAccess.file_exists(path):
		return {}
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(path))
	return parsed if parsed is Dictionary else {}


## Путь файла копии данных под именем поставляемой папки уровня.
static func _logical(path: String, data_dir: String, shipped: String) -> String:
	if not data_dir.is_empty() and path.begins_with(data_dir):
		return shipped + path.trim_prefix(data_dir)
	return path


static func _collect_ext(dir: String, extension: String, out: Array[String]) -> void:
	for name in DirAccess.get_files_at(dir):
		if name.get_extension() == extension:
			out.append(dir.path_join(name))
	for sub in DirAccess.get_directories_at(dir):
		_collect_ext(dir.path_join(sub), extension, out)


static func _collect(dir: String, out: Array[String]) -> void:
	for name in DirAccess.get_files_at(dir):
		if NOT_INPUTS.has(name):
			continue
		out.append(dir.path_join(name))
	for sub in DirAccess.get_directories_at(dir):
		_collect(dir.path_join(sub), out)
