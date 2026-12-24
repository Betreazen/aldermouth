class_name ObjectiveBoard
extends RefCounted
## Табло задач директора миссии (М17): открытые цели по событиям ядра. В HUD видна первая открытая
## цель в порядке `mission.toml`; маяк зоны эвакуации горит, пока открыта хоть одна цель «дойти» до неё.
## Цели «дойти» до своих областей испытания маяк эвакуации не зажигают.

## Область `level.toml extraction` в данных целей (`stealth_core::level::EXTRACTION_AREA`).
const EXTRACTION_AREA := "extraction"

var _order: Array[String] = []
var _titles: Dictionary = {}
var _reach: Dictionary = {}
var _open: Dictionary = {}


## `objectives` — `objectives` из `mission.toml` (словари `LevelData`): `id`, `title`, `kind`.
func _init(objectives: Array) -> void:
	for o: Dictionary in objectives:
		var id := String(o["id"])
		_order.append(id)
		_titles[id] = StringName(o["title"])
		if o["kind"] == "reach" and o.get("area") == EXTRACTION_AREA:
			_reach[id] = true


## Смена состояния цели (`WorldHost.OBJECTIVE_*`). `true` — сменилась видимая задача.
func apply(objective: String, status: int) -> bool:
	var before := current()
	if status == WorldHost.OBJECTIVE_ACTIVE:
		_open[objective] = true
	else:
		_open.erase(objective)
	return current() != before


## Видимая задача: первая открытая по порядку файла; пусто — открытых нет.
func current() -> String:
	for id in _order:
		if _open.has(id):
			return id
	return ""


## Ключ текста задачи (`title`); пусто — нет такой цели.
func title(objective: String) -> StringName:
	return _titles.get(objective, &"")


## Открыта ли хоть одна цель «дойти» до зоны эвакуации.
func reach_open() -> bool:
	for id: String in _open:
		if _reach.has(id):
			return true
	return false
