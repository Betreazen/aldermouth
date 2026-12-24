class_name MainMenu
extends Control
## Главное меню: уровни из данных (`LevelCatalog`) с подсписком испытаний, пункт старой
## гавани, выход. Вкладки настроек — М19.

signal level_chosen(id: String)
## Испытание уровня: подсписок под кнопкой уровня.
signal challenge_chosen(level_id: String, challenge_id: String)
signal legacy_chosen(path: String)
signal quit_chosen

## Сцена замороженной старой гавани (до Б11); пусто — пункта нет. Путь — данные сцены меню, не код.
@export_file("*.tscn") var legacy_scene: String = ""

## Отступ кнопки испытания под кнопкой уровня, пикселей.
const CHALLENGE_INDENT := 24

@onready var _levels: VBoxContainer = %Levels
@onready var _legacy: Button = %Legacy
@onready var _quit: Button = %Quit

var _ids := PackedStringArray()
## Id испытаний по id уровня, в порядке показа.
var _challenges: Dictionary[String, PackedStringArray] = {}


func _ready() -> void:
	_legacy.visible = not legacy_scene.is_empty()
	_legacy.pressed.connect(func() -> void: legacy_chosen.emit(legacy_scene))
	_quit.pressed.connect(quit_chosen.emit)


## Кнопки уровней: `entries` — `{id, title_key, challenges}` по порядку показа (`LevelCatalog.entry`);
## под кнопкой уровня — кнопки его испытаний `{id, title_key}`.
func show_levels(entries: Array[Dictionary]) -> void:
	for child in _levels.get_children():
		_levels.remove_child(child)
		child.queue_free()
	_ids = PackedStringArray()
	_challenges.clear()
	for entry in entries:
		var id: String = entry["id"]
		_add_button(entry["title_key"], level_chosen.emit.bind(id), 0)
		_ids.append(id)
		var listed := PackedStringArray()
		for challenge: Dictionary in entry.get("challenges", []):
			var challenge_id: String = challenge["id"]
			_add_button(challenge["title_key"], challenge_chosen.emit.bind(id, challenge_id), CHALLENGE_INDENT)
			listed.append(challenge_id)
		_challenges[id] = listed
	var first := _levels.get_child(0) as Button if _levels.get_child_count() > 0 else _quit
	first.grab_focus.call_deferred()


## Id уровней в меню по порядку.
func level_ids() -> PackedStringArray:
	return _ids


## Id испытаний уровня `level_id` в меню по порядку.
func challenge_ids(level_id: String) -> PackedStringArray:
	return _challenges.get(level_id, PackedStringArray())


func _add_button(text: String, on_pressed: Callable, indent: int) -> void:
	var button := Button.new()
	button.text = text
	button.pressed.connect(on_pressed)
	if indent == 0:
		_levels.add_child(button)
		return
	# Текст кнопки — ключ перевода: отступ — полем вокруг кнопки, а не пробелами в тексте.
	var margin := MarginContainer.new()
	margin.add_theme_constant_override("margin_left", indent)
	margin.add_child(button)
	_levels.add_child(margin)
