class_name EventRouter
extends Node
## Раздаёт события ядра подписчикам обычными сигналами по виду.
##
## Каждый физический кадр сразу после такта мира (`process_physics_priority` −1, `WorldHost` — −2)
## забирает `WorldHost.drain_events()` и испускает сигнал события. Обработчики работают вне такта и
## могут вызывать ядро. Новое событие ядра — константа `WorldHost.EV_*` и сигнал здесь.

## Шум в мире: вид (`WorldHost.NOISE_*`), место и радиус слышимости, м. Крик тревоги — тоже шум.
signal noise(event: int, position: Vector3, radius: float)
## Агент появился в мире: индекс, id из данных уровня, архетип, поза.
signal agent_spawned(agent: int, content: String, archetype: String, position: Vector3, forward: Vector3)
## Агент выведен из строя: индекс, вид (`WorldHost.DOWN_*`), причина (`DownCause`: 0 —
## устранение, 1 — сценарий) и кто (`WorldHost.BY_PLAYER` или `WorldHost.BY_NONE` — сценарий; индекс
## агента появится вместе с боем).
signal agent_down(agent: int, kind: int, cause: int, by: int)
## Охранник нашёл тело (ядро): кто нашёл, чьё тело (индекс агента) и вид тела (`WorldHost.DOWN_*`).
## На поведение охраны вид не влияет — только на реплику и счёт итога.
signal body_found(agent: int, body: int, kind: int)
## Устранение не сработало (ядро): намеченная жертва и причина `TakedownSolver.BLOCK_*`.
signal takedown_refused(victim: int, reason: int)
## Рывок телепорта игрока кончился: исход (`TraversalSolver.OUTCOME_*`) и ступни (испытания, телеметрия).
signal blink_finished(outcome: int, feet: Vector3)
## Дверь открылась или закрылась (ядро): id из данных, открыта, замок закрыт, сторона
## створки (`WorldHost.SWING_*`). Створку ведёт сама дверь (`Door`).
signal door_state_changed(door: String, open: bool, locked: bool, swing: int)
## Взаимодействие героя отказано (ядро): вид (`WorldHost.INTERACT_*`), id объекта, причина
## (`WorldHost.REFUSAL_*`). Только игроку: подсказка и звук (ручка запертой двери), без шума.
signal interact_refused(kind: int, target: String, refusal: int)
## Цель миссии сменила состояние (ядро, М17): id цели из `mission.toml` и `WorldHost.OBJECTIVE_*`.
signal objective_changed(objective: String, status: int)
## Все обязательные цели миссии выполнены (ядро, М17): id миссии.
signal mission_completed(mission: String)
## Испытание кончилось (ядро): `challenge`, `success`, `reason` (ключ причины: `completed`,
## `time_up`, `limit_blinks`, `awareness_suspicious`, `blink_fall` …), `reason_agent`, `time_s`, `score`,
## `metrics` (словарь метрик ядра). Приходит один раз за испытание.
signal challenge_finished(result: Dictionary)

var _world: WorldHost


func bind(world: WorldHost) -> void:
	_world = world


func _physics_process(_delta: float) -> void:
	dispatch_pending()


## Раздаёт накопленные события сейчас. Каждый кадр это делает такт роутера; вне кадра — при старте
## миссии, чтобы охрана появилась по `AgentSpawned` до первого кадра.
func dispatch_pending() -> void:
	if _world == null:
		return
	for record: Dictionary in _world.drain_events():
		_dispatch(record)


func _dispatch(record: Dictionary) -> void:
	match int(record["kind"]):
		WorldHost.EV_NOISE:
			noise.emit(int(record["event"]), record["position"] as Vector3, float(record["radius"]))
		WorldHost.EV_AGENT_SPAWNED:
			agent_spawned.emit(int(record["agent"]), str(record["content"]), str(record["archetype"]),
				record["position"] as Vector3, record["forward"] as Vector3)
		WorldHost.EV_AGENT_DOWN:
			agent_down.emit(int(record["agent"]), int(record["down_kind"]), int(record["cause"]), int(record["by"]))
		WorldHost.EV_BODY_FOUND:
			body_found.emit(int(record["agent"]), int(record["body"]), int(record["down_kind"]))
		WorldHost.EV_TAKEDOWN_REFUSED:
			takedown_refused.emit(int(record["victim"]), int(record["reason"]))
		WorldHost.EV_BLINK_FINISHED:
			blink_finished.emit(int(record["outcome"]), record["feet"] as Vector3)
		WorldHost.EV_DOOR_STATE_CHANGED:
			door_state_changed.emit(str(record["door"]), bool(record["open"]), bool(record["locked"]),
				int(record["swing"]))
		WorldHost.EV_INTERACT_REFUSED:
			interact_refused.emit(int(record["target_kind"]), str(record["target"]), int(record["refusal"]))
		WorldHost.EV_OBJECTIVE_CHANGED:
			objective_changed.emit(str(record["objective"]), int(record["status"]))
		WorldHost.EV_MISSION_COMPLETED:
			mission_completed.emit(str(record["mission"]))
		WorldHost.EV_CHALLENGE_FINISHED:
			challenge_finished.emit(_challenge_result(record))
		_:
			push_error("EventRouter: неизвестный вид события %s" % record["kind"])


## Итог испытания без служебных полей записи (`kind`, `seq`, `tick`).
static func _challenge_result(record: Dictionary) -> Dictionary:
	var result := record.duplicate(true)
	for key: String in ["kind", "seq", "tick"]:
		result.erase(key)
	return result
