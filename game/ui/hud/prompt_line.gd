class_name PromptLine
extends Label
## Подсказка действия под прицелом: ключ `strings.csv` из `GameContext.prompt_changed` (до
## `PromptService`, М19). Подсказка-пояснение без действия показывается тусклее.
##
## Ключ без текста в `strings.csv` — дефект данных: на экран не идёт сам ключ, а в журнал — одно
## предупреждение на ключ.

@export var dimmed_modulate: Color = Color.WHITE

## Ключи без текста, о которых уже предупредили.
var _untranslated: Dictionary = {}


func _ready() -> void:
	visible = false


func show_prompt(key: StringName, dimmed: bool) -> void:
	visible = not key.is_empty() and _has_text(key)
	text = key
	modulate = dimmed_modulate if dimmed else Color.WHITE


## Скрыть до следующей подсказки (итог миссии поверх).
func clear() -> void:
	visible = false


## Есть ли у ключа текст в переводах; о ключе без текста — предупреждение один раз.
func _has_text(key: StringName) -> bool:
	var translated := tr(key)
	if not translated.is_empty() and translated != String(key):
		return true
	if not _untranslated.has(key):
		_untranslated[key] = true
		push_warning("PromptLine: у ключа %s нет текста в strings.csv" % key)
	return false
