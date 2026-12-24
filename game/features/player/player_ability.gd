@abstract
class_name PlayerAbility
extends Node
## Узел способности в сцене игрока. Правило, перезарядку и исход решает мир ядра; узел
## только показывает итог кадра (`PlayerReportView`). `Player` собирает дочерние способности по
## `ability_id` и не знает их поимённо.


## Способность в мире ядра (`WorldHost.ABILITY_*`).
@abstract func ability_id() -> int


## Связь с игроком при его `bind_context`.
func bind(_player: Player) -> void:
	pass


## Итог кадра игрока.
@abstract func show_report(report: PlayerReportView) -> void


## Ключ подсказки способности; пусто — подсказки нет.
func prompt_key() -> StringName:
	return &""


## Подсказка — пояснение без действия (показывается тусклее).
func prompt_dimmed() -> bool:
	return false
