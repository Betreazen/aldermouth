class_name ArtVariantPicker
extends Label
## Отладочный выбор варианта оформления: действие
## `cycle_art_variant` листает варианты уровня по кругу, имя варианта видно `announce_seconds`.
## На паузе миссии не листает (`process_mode` сцены — как у мира), как и прежде, когда ввод ловил
## сам переключатель уровня.
## Подключается к интерфейсу (`UiRoot`) только в отладочной сборке; сам переключатель уровня
## (`ArtVariantSwitcher`) интерфейса не строит и ввод не ловит.

const SCENE_PATH := "res://features/debug/art_variant_picker.tscn"
const CYCLE_ACTION := &"cycle_art_variant"

## Сколько секунд показывать имя варианта после переключения.
@export_range(0.0, 10.0, 0.1, "suffix:s") var announce_seconds: float = 2.5

var _switcher: ArtVariantSwitcher

@onready var _timer: Timer = $Timer


## Подключает выбор к `parent`, если сборка отладочная (`OS.is_debug_build()` у вызывающего) и у
## уровня есть варианты; иначе `null` и в интерфейсе ничего не появляется.
static func attach(parent: Node, level: Node, debug_build: bool) -> ArtVariantPicker:
	if not debug_build or level == null:
		return null
	var switcher := find_switcher(level)
	if switcher == null or switcher.variant_count() == 0:
		return null
	var picker := (load(SCENE_PATH) as PackedScene).instantiate() as ArtVariantPicker
	picker._switcher = switcher
	parent.add_child(picker)
	return picker


## Переключатель вариантов среди прямых детей уровня; `null` — у уровня вариантов нет.
static func find_switcher(level: Node) -> ArtVariantSwitcher:
	for child in level.get_children():
		if child is ArtVariantSwitcher:
			return child as ArtVariantSwitcher
	return null


func _ready() -> void:
	visible = false
	_timer.timeout.connect(hide)


func _unhandled_input(event: InputEvent) -> void:
	if event.is_action_pressed(CYCLE_ACTION):
		cycle()
		get_viewport().set_input_as_handled()


## Следующий вариант по кругу и его имя на экране.
func cycle() -> void:
	if not is_instance_valid(_switcher):
		return
	_switcher.select((_switcher.current_index() + 1) % _switcher.variant_count())
	if announce_seconds <= 0.0:
		return
	text = _switcher.current_name()
	visible = true
	_timer.start(announce_seconds)
