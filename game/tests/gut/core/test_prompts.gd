extends GutTest
## Подсказки интерфейса: причина «жертва ниже» показывается, только когда удар
## сверху возможен (до — никогда); ключ без текста в `strings.csv` на экран не идёт.

const PROMPT_SCENE := "res://ui/hud/prompt_line.tscn"
const KNOWN_KEY := &"HUD_PROMPT_TAKEDOWN_NOT_BEHIND"
const MISSING_KEY := &"HUD_PROMPT_NO_SUCH_KEY"


## при `HeightGap` вниз подсказки «спрыгните на цель» нет, пока удар сверху не даётся;
## выше героя — никогда (не «слишком далеко»).
func test_height_gap_below_has_no_prompt_before_drop_strike() -> void:
	var gap := TakedownSolver.BLOCK_HEIGHT_GAP
	assert_false(TakedownAbility.DROP_STRIKE_AVAILABLE, "до удара сверху нет")
	assert_eq(TakedownAbility.prompt_for_block(gap, true, TakedownAbility.DROP_STRIKE_AVAILABLE), &"",
		"жертва ниже — подсказки нет")
	assert_eq(TakedownAbility.prompt_for_block(gap, true, true), &"HUD_PROMPT_TAKEDOWN_FROM_ABOVE",
		"когда удар сверху возможен — «спрыгните на цель»")
	assert_eq(TakedownAbility.prompt_for_block(gap, false, true), &"", "жертва выше — подсказки нет")


func test_prompt_key_has_text_in_both_languages() -> void:
	for locale: String in ["en", "ru"]:
		var translation := TranslationServer.get_translation_object(locale)
		assert_not_null(translation, "перевод %s" % locale)
		if translation == null:
			continue
		var text := String(translation.get_message(&"HUD_PROMPT_TAKEDOWN_FROM_ABOVE"))
		assert_false(text.is_empty(), "%s: текст подсказки удара сверху" % locale)


## Ключ без текста не показывается (на экране был бы сам ключ), ключ с текстом — показывается.
func test_hud_hides_key_without_text() -> void:
	var prompt := (load(PROMPT_SCENE) as PackedScene).instantiate() as PromptLine
	add_child_autofree(prompt)
	prompt.show_prompt(KNOWN_KEY, false)
	assert_true(prompt.visible, "ключ с текстом виден")
	prompt.show_prompt(MISSING_KEY, false)
	assert_false(prompt.visible, "ключ без текста не показан")
	prompt.show_prompt(&"", false)
	assert_false(prompt.visible, "пустой ключ — подсказки нет")
