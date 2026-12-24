class_name FocusSets
extends RefCounted
## Наборы режима проверки (`--focus=<набор>`) из данных `data/debug/focus.toml`: набор → правила
## (класс узла, группа, архетип охраны, шаблон id). Кодом наборы не задаются: здесь только поиск по
## правилам в поддереве уровня. Формат — в самом файле данных.
## Уровень дополняет общие наборы своим `focus.toml` в папке данных уровня (`for_level`): набор с
## тем же именем заменяет общий целиком, ключи `[spawn]` — по одному. Ядро этот файл не читает.

const DATA_PATH := "res://data/debug/focus.toml"
## Наборы уровня: файл в папке данных уровня.
const LEVEL_FILE := "focus.toml"
const DEFAULT_COLOR := Color(1.0, 1.0, 1.0)
## `--spawn`: расстояние от объекта, если в данных его нет, м.
const DEFAULT_SPAWN_DISTANCE := 2.0
## Правила набора: каждое — массив строк.
const RULE_KEYS: Array[String] = ["classes", "groups", "archetypes", "ids"]

var _sets: Dictionary
var _spawn: Dictionary


## Наборы из словаря файла: набор не таблицей и правило не массивом строк — предупреждение и пропуск
## (без ошибки выполнения при поиске).
func _init(data: Dictionary = {}) -> void:
	_spawn = data.get("spawn", {}) if data.get("spawn") is Dictionary else {}
	_sets = {}
	var sets: Variant = data.get("sets", {})
	if not sets is Dictionary:
		push_warning("Режим проверки: [sets] — не таблица, наборов нет")
		return
	for set_name: String in sets:
		if sets[set_name] is Dictionary:
			_sets[set_name] = _checked_rules(set_name, sets[set_name])
		else:
			push_warning("Режим проверки: набор «%s» — не таблица, пропущен" % set_name)


## Наборы из TOML-файла `path`. Файла нет — пустые наборы и ошибка в журнале; пустой файл — просто
## пустые наборы; битый — пустые наборы и ошибка разбора в журнале.
static func load_file(path: String) -> FocusSets:
	if not FileAccess.file_exists(path):
		push_error("Наборы режима проверки не найдены: %s" % path)
		return FocusSets.new()
	return FocusSets.new(TomlDocument.parse(FileAccess.get_file_as_string(path), path))


## Общие наборы и наборы уровня из `level_dir/focus.toml`, если файл есть.
static func for_level(level_dir: String) -> FocusSets:
	var common := load_file(DATA_PATH)
	var path := level_dir.path_join(LEVEL_FILE)
	return common.merged(load_file(path)) if FileAccess.file_exists(path) else common


## Новые наборы: эти, дополненные и переопределённые `other` (набор — целиком, `[spawn]` — по ключу).
func merged(other: FocusSets) -> FocusSets:
	var sets := _sets.duplicate()
	sets.merge(other._sets, true)
	var spawn := _spawn.duplicate()
	spawn.merge(other._spawn, true)
	return FocusSets.new({"sets": sets, "spawn": spawn})


func has(set_name: String) -> bool:
	return _sets.get(set_name) is Dictionary


## Имена наборов по алфавиту.
func names() -> PackedStringArray:
	var out := PackedStringArray(_sets.keys())
	out.sort()
	return out


func title(set_name: String) -> String:
	return str(_rules(set_name).get("title", set_name))


func color(set_name: String) -> Color:
	var rgb: Variant = _rules(set_name).get("color")
	if rgb is Array and (rgb as Array).size() == 3:
		return Color(float(rgb[0]), float(rgb[1]), float(rgb[2]))
	return DEFAULT_COLOR


func spawn_distance() -> float:
	return float(_spawn.get("distance", DEFAULT_SPAWN_DISTANCE))


## Объекты набора в поддереве `root` (сам `root` не входит) в порядке дерева; неизвестный набор —
## пусто. Внутри найденного объекта дальше не ищется: дверь — одна рамка, а не рамка на створку.
func find(set_name: String, root: Node) -> Array[Node3D]:
	var out: Array[Node3D] = []
	if has(set_name):
		_collect(_rules(set_name), root, out)
	return out


## Id объекта: `content_id` (свойство или метаданные), иначе имя узла.
static func node_id(node: Node) -> String:
	var id: Variant = node.get(&"content_id")
	if id == null and node.has_meta(&"content_id"):
		id = node.get_meta(&"content_id")
	return str(id) if id != null and not str(id).is_empty() else String(node.name)


## Первый объект поддерева `root` с id `id` (точное совпадение); нет — `null`.
static func find_id(root: Node, id: String) -> Node3D:
	for node in root.find_children("*", "Node3D", true, false):
		if node_id(node) == id:
			return node as Node3D
	return null


func _rules(set_name: String) -> Dictionary:
	return _sets.get(set_name, {}) if has(set_name) else {}


func _collect(rules: Dictionary, parent: Node, out: Array[Node3D]) -> void:
	for child in parent.get_children():
		if child is Node3D and _matches(rules, child):
			out.append(child as Node3D)
		else:
			_collect(rules, child, out)


static func _matches(rules: Dictionary, node: Node) -> bool:
	for group: String in rules.get("groups", []):
		if node.is_in_group(group):
			return true
	if node is Guard and rules.get("archetypes", []).has(String((node as Guard).archetype)):
		return true
	var classes: Array = rules.get("classes", [])
	var script := node.get_script() as Script
	while script != null and not classes.is_empty():
		if classes.has(String(script.get_global_name())):
			return true
		script = script.get_base_script()
	var id := node_id(node)
	for pattern: String in rules.get("ids", []):
		if id.match(pattern):
			return true
	return false


## Правила набора без неверных: правило не массивом строк — предупреждение и пропуск.
static func _checked_rules(set_name: String, rules: Dictionary) -> Dictionary:
	var out := rules.duplicate()
	for key in RULE_KEYS:
		if not out.has(key):
			continue
		var rule: Variant = out[key]
		if rule is Array and (rule as Array).all(func(item: Variant) -> bool: return item is String):
			continue
		push_warning("Режим проверки: набор «%s», правило %s — не массив строк, пропущено" % [set_name, key])
		out.erase(key)
	return out
