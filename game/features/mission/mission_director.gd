class_name MissionDirector
extends Node
## Показ миссии (М17). Цели из `mission.toml` уровня ведёт ядро (`WorldHost.start_mission`);
## директор слушает `EventRouter` и показывает: строку задачи HUD, маяк зоны эвакуации, итог.
##
## Провал (игрока схватили, смертельное падение) пока решает директор, и это переходное:
## экрана «миссия провалена» в игре не будет — смерть станет загрузкой сохранения и счётчиком
## `reloads`, а «пойман» исчезнет вместе с боем.

signal objective_changed(title_key: StringName)
signal completed(message_key: StringName)
signal failed(message_key: StringName)

const COMPLETED_KEY := &"HUD_MISSION_COMPLETE"
const CAUGHT_KEY := &"HUD_MISSION_FAILED_CAUGHT"
const FALL_KEY := &"HUD_MISSION_FAILED_FALL"
## Итог испытания: успех или провал; причина и счёт — в `challenge_result()`.
const CHALLENGE_SUCCESS_KEY := &"CHALLENGE_SUCCESS"
const CHALLENGE_FAILED_KEY := &"CHALLENGE_FAILED"

## Переходное («Переходное состояние»): миссия ресурсом — только у
## замороженной старой гавани `harbor_district` (до Б11). Задан — прежний ход `LegacyMission`; пусто —
## миссия из данных уровня.
@export var definition: MissionDefinition

var _context: GameContext
var _level: Level
var _finished: bool = false
var _legacy: LegacyMission
var _completed_key: StringName = COMPLETED_KEY
var _caught_key: StringName = CAUGHT_KEY
var _fall_key: StringName = FALL_KEY
## Открытые цели миссии из данных; `null` — миссии из данных нет.
var _board: ObjectiveBoard
## Маяк зоны включён директором.
var _beacon_on: bool = false
## Итог испытания из события ядра `ChallengeFinished`; пусто — не испытание или итога ещё нет.
var _challenge_result: Dictionary = {}
## Идёт испытание: итог решает ядро, свой провал директор отдаёт ему командой.
var _is_challenge: bool = false
## Провал директора уже отдан ядру: ждём его `ChallengeFinished`.
var _end_requested: bool = false


## Начинает миссию после того, как охрана появилась в мире. Уровень без данных (стенд) остаётся
## без целей, провал работает. `challenge` — данные испытания уровня: тогда цели — его, итог —
## событие ядра `ChallengeFinished`. `false` — мир отказал в старте (ошибка уже в журнале).
func start(ctx: GameContext, level: Level, challenge: Dictionary = {}) -> bool:
	_context = ctx
	_level = level
	for guard in ctx.guards:
		guard.caught_intruder.connect(_on_caught)
	ctx.player.fell_to_death.connect(_on_fell_to_death)
	if definition != null:
		_start_legacy()
		return true
	var data := level.data()
	if data == null:
		return true
	var started := ctx.world.start_mission(data) if challenge.is_empty() \
			else ctx.world.start_challenge(data, str(challenge["id"]))
	if not started:
		# Уровень объявлен нерабочим (Main покажет ошибку): провал поверх неё не показывается.
		_finished = true
		return false
	# События старта ждут в очереди мира: подписка до их раздачи.
	var goals: Dictionary = challenge if not challenge.is_empty() else data.to_dictionary()["mission"]
	_board = ObjectiveBoard.new(goals["objectives"])
	ctx.events.objective_changed.connect(_on_objective_changed)
	if challenge.is_empty():
		ctx.events.mission_completed.connect(_on_mission_completed)
	else:
		_is_challenge = true
		ctx.events.challenge_finished.connect(_on_challenge_finished)
	# Первая задача видна сразу, как и прежде, а не с первым кадром.
	ctx.events.dispatch_pending()
	return true


## Id видимой задачи из `mission.toml` (первая открытая по порядку файла); пусто — задачи нет
## (миссия не начата или все открытые выполнены).
func current_objective_id() -> String:
	return _board.current() if _board != null else ""


## Ключ текста текущей задачи; пусто — задачи нет.
func current_objective_title() -> StringName:
	return _board.title(_board.current()) if _board != null else &""


## Текущая задача прежнего хода (только гавань, переходное); у миссии из данных — `null`.
func current_objective() -> ObjectiveDefinition:
	return _legacy.current_objective() if _legacy != null else null


func is_finished() -> bool:
	return _finished


## Итог испытания (`challenge`, `success`, `reason`, `reason_agent`, `time_s`, `score`, `metrics`);
## пусто — не испытание или итога ещё нет.
func challenge_result() -> Dictionary:
	return _challenge_result


func _start_legacy() -> void:
	_completed_key = definition.completed_key
	_caught_key = definition.caught_key
	_fall_key = definition.fall_key
	_legacy = LegacyMission.new(definition, _context, _level)
	_legacy.objective_changed.connect(func(title_key: StringName) -> void: objective_changed.emit(title_key))
	_legacy.succeeded.connect(_finish_success)
	_legacy.start()


func _on_objective_changed(objective: String, status: int) -> void:
	if _finished:
		return
	var shown_changed := _board.apply(objective, status)
	if _board.reach_open() != _beacon_on:
		_beacon_on = not _beacon_on
		_level.extraction_zone.set_active(_beacon_on)
	if shown_changed and not _board.current().is_empty():
		objective_changed.emit(_board.title(_board.current()))


func _on_mission_completed(_mission: String) -> void:
	if not _finished:
		_finish_success()


## Итог испытания — событие ядра: успех или провал с причиной и счётом.
func _on_challenge_finished(result: Dictionary) -> void:
	if _finished:
		return
	_challenge_result = result
	_stop()
	if bool(result.get("success", false)):
		completed.emit(CHALLENGE_SUCCESS_KEY)
	else:
		failed.emit(CHALLENGE_FAILED_KEY)


func _on_caught(_guard: Guard) -> void:
	if _is_challenge:
		_end_challenge(WorldHost.CHALLENGE_END_CAUGHT)
	else:
		_fail(_caught_key)


## Смертельное падение. По правилу — откат к последнему сохранению; пока сохранений нет, это провал
## миссии (заново — F9).
func _on_fell_to_death() -> void:
	if _is_challenge:
		_end_challenge(WorldHost.CHALLENGE_END_FELL_TO_DEATH)
	else:
		_fail(_fall_key)


## Провал директора в испытании (переходное): причину и счёт решает ядро — команда
## `EndChallenge`, итог придёт событием `ChallengeFinished` в следующем такте, как у других причин.
## Управление игрока выключается сразу.
func _end_challenge(reason: int) -> void:
	if _finished or _end_requested:
		return
	_end_requested = true
	_context.player.disable_controls()
	_context.world.push(WorldCommands.end_challenge(reason))


## Провал — переходный (см. шапку). «Дошёл и пойман в одном кадре» кончается успехом: событие
## ядра `MissionCompleted` раздаёт `EventRouter` на приоритете −1, а `caught_intruder` охранника
## приходит на 0 — к нему миссия уже завершена.
func _fail(message_key: StringName) -> void:
	if _finished:
		return
	_stop()
	failed.emit(message_key)


func _finish_success() -> void:
	_stop()
	completed.emit(_completed_key)


func _stop() -> void:
	_finished = true
	if _legacy != null:
		_legacy.stop()
	_level.extraction_zone.set_active(false)
	_context.player.disable_controls()
