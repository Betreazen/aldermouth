class_name LegacyMission
extends RefCounted
## Прежний ход миссии по ресурсу `MissionDefinition` (до М17): задачи по порядку в GDScript.
##
## Переходное, только для старой гавани `harbor_district`: её сцена заморожена и задаёт миссию
## ресурсом `harbor_mission.tres`, а замороженные тесты гавани читают `ObjectiveDefinition`
## («Переходное состояние»). В данные старая гавань не переводится (решение
## 19.12): её заменит новая `harbor` на `mission.toml`. Этот файл, `MissionDefinition` и
## `ObjectiveDefinition` удаляются при Б11 тем же коммитом, что и `harbor_district`. Провал и итог
## показывает `MissionDirector`.

## Задача стала текущей: ключ её текста.
signal objective_changed(title_key: StringName)
## Задачи кончились: миссия выполнена.
signal succeeded

var _definition: MissionDefinition
var _context: GameContext
var _level: Level
var _index: int = -1
var _stopped: bool = false


func _init(definition: MissionDefinition, ctx: GameContext, level: Level) -> void:
	_definition = definition
	_context = ctx
	_level = level


func start() -> void:
	for guard in _context.guards:
		guard.incapacitated.connect(_on_guard_incapacitated)
	_level.extraction_zone.player_entered.connect(_on_extraction_reached)
	_advance()


func current_objective() -> ObjectiveDefinition:
	if _index < 0 or _index >= _definition.objectives.size():
		return null
	return _definition.objectives[_index]


## Миссия кончилась (провал или успех): задачи больше не меняются.
func stop() -> void:
	_stopped = true


func _advance() -> void:
	_index += 1
	var objective := current_objective()
	if objective == null:
		_stopped = true
		succeeded.emit()
		return
	_level.extraction_zone.set_active(objective.kind == ObjectiveDefinition.Kind.REACH_EXTRACTION)
	objective_changed.emit(objective.title_key)
	if _is_satisfied(objective):
		_advance()


func _is_satisfied(objective: ObjectiveDefinition) -> bool:
	match objective.kind:
		ObjectiveDefinition.Kind.ELIMINATE_TARGETS:
			return _context.guards.all(
				func(g: Guard) -> bool: return not g.is_mission_target or g.is_incapacitated()
			)
		_:
			return false


func _on_guard_incapacitated(_guard: Guard) -> void:
	var objective := current_objective()
	if not _stopped and objective != null and _is_satisfied(objective):
		_advance()


func _on_extraction_reached() -> void:
	var objective := current_objective()
	if not _stopped and objective != null and objective.kind == ObjectiveDefinition.Kind.REACH_EXTRACTION:
		_advance()
