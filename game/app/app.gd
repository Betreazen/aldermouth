class_name App
extends Node
## Главная сцена проекта: поток сцен, сервисы игры, корень интерфейса и место под мир.
## Запуск — `--level=<id>` после `--` (сразу этот уровень), с `--challenge=<id>` — испытание уровня
## без аргумента — главное меню.

## Тест выключает, чтобы вести поток сам: `flow.launch(...)`, `flow.start_level(...)`.
@export var autostart: bool = true

@onready var flow: SceneFlow = %SceneFlow
@onready var services: GameServices = %GameServices
## Корень интерфейса: меню и HUD миссии. Работает всегда (`PROCESS_MODE_ALWAYS` от `App`), поэтому
## под паузой HUD продолжает `_process` — его таймерам и анимациям это надо учитывать.
@onready var ui_root: CanvasLayer = %UiRoot
@onready var world_slot: Node = %WorldSlot

## Аргументы запуска действуют один раз: `App`, в который вернулись (например, из старой гавани по
## Esc), открывает меню, а не снова `--level=`.
static var _launch_args_used: bool = false


func _ready() -> void:
	if autostart:
		var args := PackedStringArray() if _launch_args_used else OS.get_cmdline_user_args()
		_launch_args_used = true
		flow.launch(args)
