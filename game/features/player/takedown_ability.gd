class_name TakedownAbility
extends PlayerAbility
## Тихое убийство. Выбор жертвы с буфером нажатия, грейсом и гистерезисом, само
## устранение и отказ решает мир ядра в кадре игрока (`WorldHost.report_player_pose`): жертва падает в
## том же кадре, что нажатие. Узел показывает подсказку и даёт одну проверку правила охраннику
## (`Guard.can_be_taken_down_from`).

## Удар сверху доступен с текущего места: высота падения от вершины прыжка не меньше
## `[takedown_drop] min_fall_height` и жертва в его радиусе. До удара сверху нет — подсказка
## «спрыгните на цель» выключена: она не обещает того, чего игра не даст.
const DROP_STRIKE_AVAILABLE := false

## Текущая подходящая жертва или null.
var candidate: Guard = null
## Ключ подсказки, почему ближайшая жертва в поле зрения недоступна; пусто — подсказки нет.
var blocked_prompt: StringName = &""

var _player: Player
var _solver: TakedownSolver


func ability_id() -> int:
	return WorldHost.ABILITY_TAKEDOWN


func bind(player: Player) -> void:
	_player = player
	var traversal := player.context.traversal
	_solver = TakedownSolver.create(player.context.config, traversal.geometry_mask, traversal.body_mask)


## Итог кадра игрока: кандидат или причина, почему устранить нельзя.
func show_report(report: PlayerReportView) -> void:
	candidate = null
	blocked_prompt = &""
	match report.takedown_hint:
		TakedownSolver.HINT_READY:
			candidate = _guard_of(report.takedown_agent)
		TakedownSolver.HINT_BLOCKED:
			blocked_prompt = prompt_for_block(report.takedown_block, report.takedown_below, DROP_STRIKE_AVAILABLE)


## Подсказка: жертва готова — действие, иначе пояснение причины (тусклее).
func prompt_key() -> StringName:
	return &"HUD_PROMPT_TAKEDOWN" if candidate != null else blocked_prompt


func prompt_dimmed() -> bool:
	return candidate == null


## Одна проверка тихого убийства охранника `guard` игроком, стоящим ступнями в `attacker_feet`
## (грудь — на той же высоте над ступнями, что сейчас у игрока; в подкате — как сейчас).
## Правило — ядро (`takedown::check`), то же, что у выбора жертвы.
func can_take_down(guard: Guard, attacker_feet: Vector3) -> bool:
	var chest := attacker_feet + (_player.chest_position() - _player.global_position)
	var verdict := _solver.check(
		_player,
		attacker_feet,
		chest,
		guard.global_position,
		guard.chest_position(),
		-guard.global_basis.z,
		guard.awareness_code(),
		_player.is_sliding(),
		_player.exclusions(),
	)
	return verdict == TakedownSolver.ALLOWED


## Узел охранника агента мира `agent`; null — такого нет.
func _guard_of(agent: int) -> Guard:
	for guard in _player.context.guards:
		if guard.agent_index() == agent:
			return guard
	return null


## Подсказка о причине. Жертва рядом на другой высоте: ниже героя — «спрыгните на цель»,
## только если удар сверху отсюда возможен (`drop_strike`); выше — без подсказки (не «слишком далеко»).
static func prompt_for_block(block: int, victim_below: bool, drop_strike: bool) -> StringName:
	match block:
		TakedownSolver.BLOCK_NOT_BEHIND:
			return &"HUD_PROMPT_TAKEDOWN_NOT_BEHIND"
		TakedownSolver.BLOCK_VICTIM_ALERTED:
			return &"HUD_PROMPT_TAKEDOWN_ALERTED"
		TakedownSolver.BLOCK_HEIGHT_GAP:
			return &"HUD_PROMPT_TAKEDOWN_FROM_ABOVE" if victim_below and drop_strike else &""
		_:
			return &""
