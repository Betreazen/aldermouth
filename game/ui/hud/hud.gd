class_name Hud
extends CanvasLayer
## Интерфейс миссии поверх игры: сборка виджетов из `ui/hud/` и их подписки.
## Ссылок на игрока и охрану нет:
## - непрерывное читается из снимка мира (`WorldHost.hud_snapshot`) раз в кадр и раздаётся
##   сигналом `snapshot_read` виджетам непрерывного;
## - разовое приходит сигналами: подсказки — `GameContext.prompt_changed` (до `PromptService`,
##   М19), цели и итог — `MissionDirector`.
## Новый виджет — своя сцена и одна подписка здесь. Тексты — ключи `strings.csv`.
## На паузе HUD стоит (`process_mode` сцены — как у мира): снимок не читается впустую; меню паузы
## и экран итога живут в `UiRoot` отдельно от HUD.

## Снимок этого кадра; его получают виджеты непрерывного (`show_snapshot`).
signal snapshot_read(snapshot: Dictionary)

@onready var _objective: Label = %Objective
@onready var _prompt: PromptLine = %Prompt
@onready var _blink_cooldown: BlinkCooldownBar = %BlinkCooldown
@onready var _banner: MissionBanner = %Banner
@onready var _debug_fps: DebugFps = %DebugFps
@onready var _help: Label = $Root/Help

## Откуда брать снимок: функция без аргументов, возвращающая словарь снимка.
var _snapshot_source: Callable


func _ready() -> void:
	set_process(false)
	snapshot_read.connect(_blink_cooldown.show_snapshot)
	# Отладочные клавиши (F6 — перечитать настройки) работают только в отладочной сборке: там и
	# справка о них.
	if OS.is_debug_build():
		_help.text = "%s · %s" % [tr(_help.text), tr(&"HUD_HELP_DEBUG")]


## Источники миссии: снимок её мира, подсказки контекста, цели и итог директора.
func bind(ctx: GameContext, mission: MissionDirector) -> void:
	bind_snapshot(ctx.world.hud_snapshot)
	bind_prompts(ctx)
	bind_mission(mission)


## Снимок читается раз в кадр, пока источник жив (в тестах — подменённая функция).
func bind_snapshot(source: Callable) -> void:
	_snapshot_source = source
	set_process(true)


func bind_prompts(ctx: GameContext) -> void:
	ctx.prompt_changed.connect(_prompt.show_prompt)


func bind_mission(mission: MissionDirector) -> void:
	mission.objective_changed.connect(_show_objective)
	mission.completed.connect(_show_banner)
	mission.failed.connect(_show_banner)


## Фатальная ошибка запуска (например, не загрузились настройки).
func show_fatal(message_key: StringName) -> void:
	_show_banner(message_key)


func set_debug_visible(debug_visible: bool) -> void:
	_debug_fps.visible = debug_visible


## Сколько пикселей снизу экрана занимает строка справки по клавишам (от её верха до низа экрана);
## справка скрыта — 0. Нужно отладочной подсветке, чтобы стрелка не наезжала на справку.
func help_reserve() -> float:
	if not _help.is_visible_in_tree():
		return 0.0
	return maxf(0.0, _help.get_viewport_rect().size.y - _help.get_global_rect().position.y)


func _process(_delta: float) -> void:
	if not _snapshot_source.is_valid():
		# Мир миссии уже освобождён (разборка идёт): читать больше нечего.
		set_process(false)
		return
	snapshot_read.emit(_snapshot_source.call())


## Строка задачи: ключ текста видимой цели (`strings.csv`), перевод — автоматический.
func _show_objective(title_key: StringName) -> void:
	_objective.text = title_key


func _show_banner(message_key: StringName) -> void:
	_banner.show_message(message_key)
	_prompt.clear()
