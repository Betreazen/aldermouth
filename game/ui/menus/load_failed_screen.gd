class_name LoadFailedScreen
extends Control
## Отказ загрузки уровня: причина (ключ `strings.csv`), что не загрузилось, кнопка «в меню».

signal menu_chosen

@onready var _reason: Label = %Reason
@onready var _subject: Label = %Subject
@onready var _to_menu: Button = %ToMenu


func _ready() -> void:
	_to_menu.pressed.connect(menu_chosen.emit)


## `reason` — ключ причины; `subject` — id уровня или путь сцены, показывается как есть.
func show_reason(reason: StringName, subject: String) -> void:
	_reason.text = reason
	_subject.text = subject
	_to_menu.grab_focus.call_deferred()


func reason_key() -> StringName:
	return StringName(_reason.text)
