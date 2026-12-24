class_name DebugFps
extends Label
## Отладочный счётчик кадров в углу HUD; виден по клавише отладки (`MissionSession`).


func _ready() -> void:
	visible = false


func _process(_delta: float) -> void:
	if visible:
		text = "FPS %d" % Engine.get_frames_per_second()
