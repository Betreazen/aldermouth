class_name GameContext
extends RefCounted
## Сервисы уровня, которые композиционный корень (`MissionSession`) раздаёт персонажам.
##
## Персонажи не ищут сервисы сами (через автозагрузки или пути в дереве), а получают их сверху
## в bind_context(). Так любую сцену можно запустить в тесте с подменёнными сервисами.

## Переходное, до `PromptService` (М19): подсказка действия игрока для HUD сменилась (ключ
## `strings.csv`; пустой — скрыть). `dimmed` — подсказка-пояснение без действия (например, почему
## тихое убийство сейчас невозможно). Игрок зовёт `show_prompt`, HUD слушает сигнал — ссылки на
## игрока у HUD нет.
signal prompt_changed(key: StringName, dimmed: bool)

var config: GameConfig
## Мир ядра: охрана, восприятие, пакет поз, команды (`push`) и события.
var world: WorldHost
## Тот же `world` под прежним именем восприятия: им пользуются замороженные тесты гавани
## (`sensor_count`). Новому коду — `world`.
var stealth: WorldHost
## События ядра сигналами по виду.
var events: EventRouter
var traversal: TraversalSolver
## Писатель трека и телеметрии: пока пишет только испытания.
var track: TrackRecorder
var player: Player
var guards: Array[Guard] = []
## Выбор объекта в фокусе героя и F: двери уровня регистрируют в нём свои зоны.
var interaction: InteractionService
## Переходное, до `PromptService` (М19): ключи надписей обучения, уже показанных в этой
## миссии. Хранение между миссиями и запусками — с `PromptService` и сохранениями.
var shown_hints: Dictionary = {}


func _init(
	p_config: GameConfig,
	p_world: WorldHost,
	p_events: EventRouter,
	p_traversal: TraversalSolver,
) -> void:
	config = p_config
	world = p_world
	stealth = p_world
	events = p_events
	traversal = p_traversal


## Подсказка игрока — подписчикам `prompt_changed` (переходное, до М19).
func show_prompt(key: StringName, dimmed: bool) -> void:
	prompt_changed.emit(key, dimmed)
