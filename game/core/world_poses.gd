class_name WorldPoses
extends Node
## Пакет поз для мира ядра («Такт»). Первым в физическом кадре (`process_physics_priority`
## −4: до шага игрока −3 и такта мира −2) отдаёт позы, грудь и глаза охраны, «дошёл до цели» и точки
## тел. Шаг игрока видит охрану такой, какой её оставил прошлый кадр и поправил `physics_frame`
## (тесты ставят охрану до обработки узлов). Цель восприятия игрока отдаёт сам игрок после своего
## движения (`Player._physics_process`).

var _context: GameContext


func bind(ctx: GameContext) -> void:
	_context = ctx


func _physics_process(_delta: float) -> void:
	if _context == null:
		return
	for guard in _context.guards:
		if is_instance_valid(guard):
			guard.report_pose(_context.world)
