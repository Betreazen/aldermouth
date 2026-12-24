class_name MissionSummary
extends Control
## Итог миссии: чем кончилась, перезапустить, в меню. У испытания — ещё причина, время
## и свои метрики из события ядра `ChallengeFinished`; счёт — только у успеха (при провале
## строки «Счёт» нет). Статистика миссии — позже.

signal restart_chosen
signal menu_chosen

## Ключ текста причины итога испытания: `CHALLENGE_END_` + ключ причины ядра в верхнем регистре.
const REASON_PREFIX := "CHALLENGE_END_"
## Строка счёта в `strings.csv` с меткой `{score}`.
const SCORE_KEY := &"CHALLENGE_SCORE"
## Строка времени испытания с меткой `{time}` (секунды, один знак).
const TIME_KEY := &"CHALLENGE_TIME"
## Ключ строки метрики: `CHALLENGE_METRIC_` + имя метрики в верхнем регистре, метка `{value}`.
const METRIC_PREFIX := "CHALLENGE_METRIC_"
## Метрики, которые показывает экран, если их называют ограничения или счёт испытания (порядок
## строк). Имя — как в `[limits]` и `score.terms`; `time_s` — отдельной строкой времени.
const SHOWN_METRICS := ["blinks", "blinks_stand", "blinks_hang", "blinks_fall", "wasted_presses", "takedowns"]
## Метрики счёта по исходам рывка: значение — из `blink_outcomes`.
const BLINK_OUTCOME_METRICS := {"blinks_stand": "stand", "blinks_hang": "hang", "blinks_fall": "fall"}

@onready var _result: Label = %Result
@onready var _reason: Label = %Reason
@onready var _time: Label = %Time
@onready var _metrics: Label = %Metrics
@onready var _score: Label = %Score
@onready var _restart: Button = %Restart


func _ready() -> void:
	_restart.pressed.connect(restart_chosen.emit)
	(%ToMenu as Button).pressed.connect(menu_chosen.emit)


## Показывает итог: `message_key` — ключ `strings.csv` от директора миссии; `challenge` — итог
## испытания (`success`, `reason`, `time_s`, `score`, `metrics`), пусто — обычная миссия: причины,
## времени, метрик и счёта нет. `data` — данные испытания: какие метрики его (ограничения, счёт).
func show_result(message_key: StringName, challenge: Dictionary = {}, data: Dictionary = {}) -> void:
	_result.text = message_key
	var is_challenge := not challenge.is_empty()
	_reason.visible = is_challenge
	_time.visible = is_challenge
	_score.visible = is_challenge and bool(challenge.get("success", false))
	var lines := metric_lines(challenge, data) if is_challenge else PackedStringArray()
	_metrics.visible = not lines.is_empty()
	_metrics.text = "\n".join(lines)
	if is_challenge:
		_reason.text = REASON_PREFIX + str(challenge.get("reason", "")).to_upper()
		_time.text = tr(TIME_KEY).format({"time": seconds_text(float(challenge.get("time_s", 0.0)))})
		_score.text = tr(SCORE_KEY).format({"score": roundi(float(challenge.get("score", 0.0)))})
	_restart.grab_focus.call_deferred()


## Строки метрик испытания: те из `SHOWN_METRICS`, что названы в `limits` (с потолком) или в
## `score.terms` данных испытания, по порядку `SHOWN_METRICS`.
func metric_lines(challenge: Dictionary, data: Dictionary) -> PackedStringArray:
	var own := {}
	for key: String in (data.get("limits", {}) as Dictionary):
		if (data["limits"] as Dictionary)[key] != null:
			own[key] = true
	for term: Dictionary in (data.get("score", {}) as Dictionary).get("terms", []):
		own[str(term.get("metric", ""))] = true
	var metrics: Dictionary = challenge.get("metrics", {})
	var lines := PackedStringArray()
	for key: String in SHOWN_METRICS:
		if own.has(key):
			lines.append(tr(METRIC_PREFIX + key.to_upper()).format({"value": _metric_value(metrics, key)}))
	return lines


func result_key() -> StringName:
	return StringName(_result.text)


## Ключ причины итога испытания; пусто — итог миссии.
func reason_key() -> StringName:
	return StringName(_reason.text) if _reason.visible else &""


## Строка счёта испытания на экране; пусто — итог миссии или провал испытания.
func score_text() -> String:
	return _score.text if _score.visible else ""


## Строка времени испытания на экране; пусто — итог миссии.
func time_text() -> String:
	return _time.text if _time.visible else ""


## Строки метрик испытания на экране; пусто — их нет.
func metrics_text() -> String:
	return _metrics.text if _metrics.visible else ""


static func _metric_value(metrics: Dictionary, key: String) -> int:
	if BLINK_OUTCOME_METRICS.has(key):
		return int((metrics.get("blink_outcomes", {}) as Dictionary).get(BLINK_OUTCOME_METRICS[key], 0))
	return int(metrics.get(key, 0))


## Секунды с одним знаком; в русском — запятая.
static func seconds_text(seconds: float) -> String:
	var text := "%.1f" % seconds
	return text.replace(".", ",") if TranslationServer.get_locale().begins_with("ru") else text
