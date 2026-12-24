class_name MissionBanner
extends Control
## Баннер итога миссии и фатальной ошибки запуска: сообщение (ключ `strings.csv`) и подсказка
## перезапуска под ним.

@onready var _message: Label = %Message


func _ready() -> void:
	visible = false


func show_message(message_key: StringName) -> void:
	_message.text = message_key
	visible = true
