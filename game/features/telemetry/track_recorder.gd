class_name TrackRecorder
extends RefCounted
## Писатель трека и телеметрии: файл `<каталог>/<дата>_<run_id>.jsonl`, одна строка —
## один объект JSON с полем `type`. Единственный писатель: живёт в `GameContext` миссии.
##
## Переходное: пишет только испытания — строку `run` на старте и
## `summary` по событию ядра `ChallengeFinished` (или `aborted`, если прогон прерван до итога).
## Строки `pose` и `event`, итог миссии и список событий из `telemetry.toml` придут — этот же
## писатель дорастает, а не заменяется.
##
## Ядро файлов не пишет: сюда приходят его события через `EventRouter`. Ошибка записи (нет каталога,
## нет прав) — в журнал (`push_error`); игра и испытание из-за неё не останавливаются.

## Каталог записей по умолчанию. Тест подменяет его через `GameServices.track_directory`.
const DEFAULT_DIRECTORY := "user://playtest/"
## Версия формата строк: читатели (`metrics_compare.py`, бот) проверяют её.
const SCHEMA := 1
const EXTENSION := ".jsonl"
## Байт случайного `run_id` (в имени файла — вдвое больше шестнадцатеричных знаков).
const RUN_ID_BYTES := 4
## Шаги округления чисел при записи: ядро считает точно, округляет писатель. Время — до
## 1 мс, счёт — до 0,1, координаты и высоты — до 1 см.
const TIME_STEP := 0.001
const SCORE_STEP := 0.1
const POSITION_STEP := 0.01
## Причина строки `summary` прерванного прогона (F9, меню, закрытие окна до итога).
const ABORTED_REASON := "aborted"

var directory: String
## Файл этого прогона; пусто — строки `run` не было или запись не удалась.
var _path: String = ""
## Строка `summary` уже записана: она одна на прогон (итог или «прерван»).
var _has_summary := false
## Зерно прогона из строки `run`: оно же в строке `summary`.
var _run_seed: int = 0


func _init(p_directory: String = DEFAULT_DIRECTORY) -> void:
	directory = p_directory


## Путь файла этого прогона; пусто — файла нет.
func path() -> String:
	return _path


## Начинает файл прогона строкой `run`: `schema` и `fields` (`build`, `level_id`,
## `run_seed`, пресеты, ОС, `bot`; у испытания — `challenge`). `false` — запись не удалась (ошибка в
## журнале), дальше писатель молчит.
func begin_run(fields: Dictionary) -> bool:
	_path = ""
	_has_summary = false
	if DirAccess.make_dir_recursive_absolute(directory) != OK:
		push_error("TrackRecorder: каталог записей «%s» не создан" % directory)
		return false
	var file_path := directory.path_join(_file_name())
	var file := FileAccess.open(file_path, FileAccess.WRITE)
	if file == null:
		push_error("TrackRecorder: файл «%s» не открыт: %s" % [file_path, error_string(FileAccess.get_open_error())])
		return false
	_run_seed = int(fields.get("run_seed", 0))
	var line := {"type": "run", "schema": SCHEMA}
	line.merge(fields)
	file.store_line(JSON.stringify(line))
	file.close()
	_path = file_path
	return true


## Строка `summary` в файл прогона: `fields` и зерно прогона. Строка одна на прогон: вторая — `false`
## без записи. Без файла (`begin_run` не удался или не был) — `false` без новой ошибки: о причине
## журнал уже знает.
func write_summary(fields: Dictionary) -> bool:
	if _path.is_empty() or _has_summary:
		return false
	var file := FileAccess.open(_path, FileAccess.READ_WRITE)
	if file == null:
		push_error("TrackRecorder: файл «%s» не открыт: %s" % [_path, error_string(FileAccess.get_open_error())])
		return false
	var line := {"type": "summary", "run_seed": _run_seed}
	line.merge(fields)
	file.seek_end()
	file.store_line(JSON.stringify(line))
	file.close()
	_has_summary = true
	return true


## Строка `summary` прерванного прогона: `reason = "aborted"`, счёт 0, время и метрики ядра на
## момент прерывания (`progress` — `WorldHost.challenge_progress()`). Итог уже записан или испытание
## уже кончилось (`progress` пуст) — `false` без записи.
func write_aborted(progress: Dictionary) -> bool:
	if progress.is_empty():
		return false
	return write_summary(summary_fields({
		"challenge": progress.get("challenge"),
		"success": false,
		"reason": ABORTED_REASON,
		"reason_agent": "",
		"time_s": progress.get("time_s"),
		"score": 0.0,
		"metrics": progress.get("metrics", {}),
	}))


## Записана ли строка `summary` этого прогона.
func has_summary() -> bool:
	return _has_summary


## Подписка на итог испытания: строка `summary` по событию ядра.
func listen(events: EventRouter) -> void:
	events.challenge_finished.connect(_on_challenge_finished)


## Строка итога испытания: общие поля `challenge`, `success`, `time_s`, `score`, причина и
## метрики ядра (`blinks`, `blink_outcomes`, `wasted_presses`, `wasted_by_reason`, `takedowns`,
## `mantles`, `climb_height_m`). Числа округлены: время, счёт, высота подъёма.
static func summary_fields(result: Dictionary) -> Dictionary:
	var fields := {}
	for key: String in ["challenge", "success", "reason", "reason_agent", "time_s", "score"]:
		fields[key] = result.get(key)
	fields["time_s"] = round_time(float(result.get("time_s", 0.0)))
	fields["score"] = round_score(float(result.get("score", 0.0)))
	var metrics := (result.get("metrics", {}) as Dictionary).duplicate(true)
	if metrics.has("climb_height_m"):
		metrics["climb_height_m"] = round_length(float(metrics["climb_height_m"]))
	fields.merge(metrics)
	return fields


## Время, с, до 1 мс.
static func round_time(seconds: float) -> float:
	return snappedf(seconds, TIME_STEP)


## Счёт до 0,1.
static func round_score(score: float) -> float:
	return snappedf(score, SCORE_STEP)


## Длина или высота, м, до 1 см.
static func round_length(meters: float) -> float:
	return snappedf(meters, POSITION_STEP)


## Точка для строки трека — `[x, y, z]` до 1 см (строки `pose` и `event` придут).
static func round_position(point: Vector3) -> Array[float]:
	return [round_length(point.x), round_length(point.y), round_length(point.z)]


## Поля строки `run` для уровня `level_id`, зерна `run_seed` и испытания `challenge`.
## Сложности ещё нет — пусто; бота нет — пусто.
static func run_fields(level_id: String, run_seed: int, challenge: String, graphics_preset: String) -> Dictionary:
	return {
		"build": build_id(),
		"level_id": level_id,
		"run_seed": run_seed,
		"challenge": challenge,
		"difficulty": "",
		"graphics": graphics_preset,
		"os": OS.get_name(),
		"bot": "",
	}


## Сборка: версия проекта (`application/config/version`, пусто — `dev`) и вид сборки.
static func build_id() -> String:
	var version := str(ProjectSettings.get_setting("application/config/version", ""))
	if version.is_empty():
		version = "dev"
	return "%s-%s" % [version, "debug" if OS.is_debug_build() else "release"]


func _on_challenge_finished(result: Dictionary) -> void:
	write_summary(summary_fields(result))


## `<дата>_<run_id>.jsonl`: дата и время системы без двоеточий (их нет в именах файлов Windows) и
## случайный `run_id`.
static func _file_name() -> String:
	var stamp := Time.get_datetime_string_from_system(false, false).replace(":", "-")
	var run_id := Crypto.new().generate_random_bytes(RUN_ID_BYTES).hex_encode()
	return "%s_%s%s" % [stamp, run_id, EXTENSION]
