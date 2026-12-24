class_name WorldCommands
extends RefCounted
## Словари команд для `WorldHost.push`: формат команды — в одном месте.
##
## Вид шума — константа `WorldHost.NOISE_*`, строковых видов шума нет. Радиус и класс берутся из
## `noise.toml`; свой радиус (стенд теста) передаёт `sized_noise`. Шумы тела игрока, его устранение и
## отказ порождает само ядро в шаге игрока.


## Шум события с радиусом из `noise.toml [events]` (стенд, отладка).
static func noise(event: int, position: Vector3) -> Dictionary:
	return {"kind": WorldHost.CMD_EMIT_NOISE, "event": event, "position": position}


## Шум со своим радиусом (стенд теста).
static func sized_noise(event: int, position: Vector3, radius: float) -> Dictionary:
	var command := noise(event, position)
	command["radius"] = radius
	return command


## Сценарное устранение агента `victim` видом `down_kind` (`WorldHost.DOWN_*`; тест, отладка): без
## проверки правила. Ядро выводит жертву из строя и само шумит падением тела и устранением.
static func takedown(victim: int, down_kind: int = WorldHost.DOWN_KILL) -> Dictionary:
	return {"kind": WorldHost.CMD_TAKEDOWN, "victim": victim, "down_kind": down_kind}


## Агент выведен из строя без правила устранения (сценарий стенда, отладка): только шум падения.
static func incapacitate(agent: int) -> Dictionary:
	return {"kind": WorldHost.CMD_INCAPACITATE, "agent": agent}


## Агент кричит тревогу, указывая на `intruder_at` (сценарий стенда, отладка).
static func raise_alarm(agent: int, intruder_at: Vector3) -> Dictionary:
	return {"kind": WorldHost.CMD_RAISE_ALARM, "agent": agent, "intruder_at": intruder_at}


## Охранник `agent` дошёл до связи навигации двери `door` (id из данных) и просит её открыть
## Решает ядро: запертую открывает только охранник с её ключом; закрывает ядро.
static func open_door(agent: int, door: String) -> Dictionary:
	return {"kind": WorldHost.CMD_OPEN_DOOR, "agent": agent, "door": door}


## Провал испытания, который решает Godot (`MissionDirector`, переходное): `reason` —
## `WorldHost.CHALLENGE_END_*`. Итог с причиной и счётом выдаёт ядро (`EV_CHALLENGE_FINISHED`).
static func end_challenge(reason: int) -> Dictionary:
	return {"kind": WorldHost.CMD_END_CHALLENGE, "reason": reason}


## Герой нажал F на объекте `target` вида `kind` (`WorldHost.INTERACT_*`). Решает ядро:
## можно — действие (дверь от героя, шум по походке), нельзя — `EV_INTERACT_REFUSED` только игроку.
static func interact(kind: int, target: String) -> Dictionary:
	return {"kind": WorldHost.CMD_INTERACT, "target_kind": kind, "target": target}
