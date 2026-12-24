class_name LoadingScreen
extends Control
## Экран фоновой загрузки уровня.

@onready var _progress: ProgressBar = %Progress


## Доля загрузки 0…1.
func set_progress(ratio: float) -> void:
	_progress.value = clampf(ratio, 0.0, 1.0)
