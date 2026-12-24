class_name Main
extends MissionSession
## Вход в замороженную старую гавань (`play_harbor.tscn` наследует `main.tscn`) до Б11: сборка —
## общая (`MissionSession`), свои здесь только HUD и отладочный выбор вариантов оформления дочерними
## узлами (у старой гавани нет `App` и `UiRoot`) и перезапуск. Игра и тесты механик
## идут через `App` и `SceneFlow`; `Main` и `main.tscn` удаляются одним коммитом со старой гаванью
## («Переходное состояние»).

## Куда вернуться по Esc (`pause_menu`): сцену `App` задаёт `SceneFlow`, когда открывает гавань из
## меню. Пусто — гавань открыта сама (редактор, тесты), и Esc только отпускает курсор, как раньше.
## Паузы у старой гавани нет — она придёт на Б11 вместе с её переводом.
static var return_scene: String = ""


func _ready() -> void:
	hud = %Hud
	super()
	if failure_key.is_empty():
		ArtVariantPicker.attach(self, level, OS.is_debug_build())


func _unhandled_input(event: InputEvent) -> void:
	if event.is_action_pressed(InputActions.RESTART_MISSION):
		# Переходное (до Б11): у старой гавани нет `SceneFlow`, перезапуск — перечитать сцену.
		get_tree().reload_current_scene()
	elif event.is_action_pressed(InputActions.PAUSE) and not return_scene.is_empty():
		var target := return_scene
		return_scene = ""
		get_viewport().set_input_as_handled()
		get_tree().change_scene_to_file(target)
	else:
		super(event)
