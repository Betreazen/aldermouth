class_name PauseMenu
extends Control
## Пауза поверх миссии: продолжить, перезапустить, в меню.

signal resume_chosen
signal restart_chosen
signal menu_chosen

@onready var _resume: Button = %Resume


func _ready() -> void:
	_resume.pressed.connect(resume_chosen.emit)
	(%Restart as Button).pressed.connect(restart_chosen.emit)
	(%ToMenu as Button).pressed.connect(menu_chosen.emit)
	visibility_changed.connect(_on_visibility_changed)


func _on_visibility_changed() -> void:
	if visible:
		_resume.grab_focus.call_deferred()
