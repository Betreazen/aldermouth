class_name LevelCatalog
extends RefCounted
## Каталог уровней по данным: id уровня — папка данных `data/levels/<id>/`, его сцена —
## `levels/<id>/<id>.tscn` (то же соглашение, что у `Level.level_id`). Запустить можно уровень, у
## которого есть и данные, и сцена. Имён уровней в коде нет: список берётся из папок данных.

const SCENES_DIR := "res://levels/"
const SCENE_EXTENSION := ".tscn"
## Испытания уровня: `data/levels/<id>/challenges/<испытание>.toml`.
const CHALLENGES_DIR := "challenges"
const DATA_EXTENSION := ".toml"
## Id уровня — строчные латинские буквы, цифры и `_`, как у папок данных. Строже имени файла: на
## Windows папки не различают регистр, хвостовые точки и пробелы, и `Test_Polygon` или
## `test_polygon.` нашли бы чужую папку.
const ID_PATTERN := "^[a-z0-9_]+$"

static var _id_regex: RegEx = RegEx.create_from_string(ID_PATTERN)


## Путь сцены запускаемого уровня `id`; пусто — id не того вида, у уровня нет данных или сцены.
static func resolve(id: String) -> String:
	if _id_regex.search(id) == null:
		return ""
	if not DirAccess.dir_exists_absolute(Level.LEVELS_DIR + id):
		return ""
	var path := _scene_path(id)
	return path if ResourceLoader.exists(path, "PackedScene") else ""


## Id всех запускаемых уровней по алфавиту.
static func launchable() -> PackedStringArray:
	var result := PackedStringArray()
	for id in DirAccess.get_directories_at(Level.LEVELS_DIR):
		if not resolve(id).is_empty():
			result.append(id)
	result.sort()
	return result


## Ключ имени уровня (`name_key` из `level.toml`); данные не загрузились — сам id.
static func title_key(id: String, config: GameConfig) -> String:
	return _name_key(_data(id, config), id)


## Id испытаний запускаемого уровня `id` по алфавиту: имена файлов папки `challenges/` того же вида,
## что id уровня. Уровень не запускается — пусто. Проверка данных — дело `LevelData` при загрузке.
static func challenges(id: String) -> PackedStringArray:
	var result := PackedStringArray()
	if resolve(id).is_empty():
		return result
	var dir := Level.LEVELS_DIR + id + "/" + CHALLENGES_DIR
	if not DirAccess.dir_exists_absolute(dir):
		return result
	for file in DirAccess.get_files_at(dir):
		var stem := file.trim_suffix(DATA_EXTENSION)
		if file.ends_with(DATA_EXTENSION) and _id_regex.search(stem) != null:
			result.append(stem)
	result.sort()
	return result


## Пункт меню уровня: `{id, title_key, challenges: [{id, title_key}]}`. Ключи — из данных уровня
## (`name_key`, `title` испытаний); данные не загрузились — сами id.
static func entry(id: String, config: GameConfig) -> Dictionary:
	var data := _data(id, config)
	var titles := {}
	for each: Dictionary in data.get("challenges", []):
		titles[each["id"]] = str(each.get("title", each["id"]))
	var list: Array[Dictionary] = []
	for challenge in challenges(id):
		list.append({"id": challenge, "title_key": titles.get(challenge, challenge)})
	return {
		"id": id,
		"title_key": _name_key(data, id),
		"challenges": list,
	}


## Данные уровня словарём; настроек нет или данные не загрузились — пусто.
static func _data(id: String, config: GameConfig) -> Dictionary:
	return LevelData.load(Level.LEVELS_DIR + id, config).to_dictionary() if config != null else {}


## `name_key` из `level.toml` в словаре данных; нет — сам id.
static func _name_key(data: Dictionary, id: String) -> String:
	var level: Variant = data.get("level")
	return str((level as Dictionary).get("name_key", id)) if level is Dictionary else id


## Путь сцены уровня `id` по соглашению (без проверки, что она есть).
static func _scene_path(id: String) -> String:
	return SCENES_DIR + id + "/" + id + SCENE_EXTENSION
