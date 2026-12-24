extends GutTest
## Писатель трека: каталог по умолчанию `user://playtest/`, ошибка записи — в
## журнал без падения испытания, после прохождения И1 — файл с двумя строками `run` и `summary`;
## прерванный до итога прогон — `summary` с `aborted`; числа округлены.
## Каталог записей в тестах — временный под `user://`, после теста убирается.

## Поля строки `run` (плюс `challenge` испытания).
const RUN_FIELDS := ["type", "schema", "build", "level_id", "run_seed", "challenge", "difficulty", "graphics",
	"os", "bot"]
## Общие поля строки `summary` испытания и метрики ядра.
const SUMMARY_FIELDS := ["type", "run_seed", "challenge", "success", "reason", "reason_agent", "time_s", "score",
	"blinks", "blink_outcomes", "wasted_presses", "wasted_by_reason", "takedowns", "mantles", "climb_height_m"]
## Сколько ждать, не придёт ли поздний итог ядра, с мира.
const LATE_WAIT := 2.0

var _dirs: Array[String] = []
var _blocker := ""


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())
	for dir in _dirs:
		ChallengeRig.remove_dir(dir)
	_dirs.clear()
	if not _blocker.is_empty():
		DirAccess.remove_absolute(_blocker)
		_blocker = ""


func test_default_directory_is_user_playtest() -> void:
	assert_eq(TrackRecorder.DEFAULT_DIRECTORY, "user://playtest/")
	assert_eq(TrackRecorder.new().directory, "user://playtest/", "писатель по умолчанию пишет туда")
	assert_eq((autofree(GameServices.new()) as GameServices).track_directory, "user://playtest/", "сервисы игры — туда же")


## Каталог не создаётся (на его месте — файл): ошибка в журнале, `false`, дальше писатель молчит.
func test_unwritable_directory_is_reported_without_crash() -> void:
	_blocker = TestDirs.path("track_blocked_%d" % Time.get_ticks_usec())
	var file := FileAccess.open(_blocker, FileAccess.WRITE)
	file.store_string("not a directory")
	file.close()
	var recorder := TrackRecorder.new(_blocker.path_join("sub/"))
	assert_false(recorder.begin_run({"level_id": "x"}), "запись не удалась")
	assert_push_error("не создан")
	# Сам Godot тоже пишет в журнал отказ `make_dir_recursive`.
	assert_engine_error("Returning: err")
	assert_eq(recorder.path(), "", "файла нет")
	assert_false(recorder.write_summary({"challenge": "x"}), "итог без файла — без падения")


## Испытание с неписуемым каталогом идёт и кончается как обычно: итог на экране.
func test_challenge_runs_when_track_cannot_be_written() -> void:
	_blocker = TestDirs.path("track_blocked_%d" % Time.get_ticks_usec())
	var file := FileAccess.open(_blocker, FileAccess.WRITE)
	file.store_string("not a directory")
	file.close()
	var app := SceneHelpers.add_app(get_tree())
	app.services.track_directory = _blocker.path_join("sub/")
	var result := await ChallengeRig.run_i1_with_wasted_press(get_tree(), app)
	assert_push_error("не создан")
	assert_engine_error("Returning: err")
	assert_true(result.get("success", false), "испытание прошло: %s" % [result])
	assert_eq(app.flow.state, SceneFlow.State.SUMMARY, "итог на экране")


func test_passed_challenge_writes_run_and_summary_lines() -> void:
	var dir := ChallengeRig.temp_track_dir("track")
	_dirs.append(dir)
	var app := SceneHelpers.add_app(get_tree())
	app.services.track_directory = dir
	var result := await ChallengeRig.run_i1_with_wasted_press(get_tree(), app)
	assert_true(result.get("success", false), "И1 пройдено: %s" % [result])
	var files := DirAccess.get_files_at(dir)
	assert_eq(files.size(), 1, "один файл прогона")
	if files.size() != 1:
		return
	assert_true(files[0].ends_with(TrackRecorder.EXTENSION), "файл .jsonl")
	assert_eq(app.flow.session.context.track.path(), dir.path_join(files[0]), "писатель — один, его файл")
	var lines := FileAccess.get_file_as_string(dir.path_join(files[0])).strip_edges().split("\n")
	assert_eq(lines.size(), 2, "строки run и summary")
	if lines.size() != 2:
		return
	var run: Dictionary = JSON.parse_string(lines[0])
	var summary: Dictionary = JSON.parse_string(lines[1])
	assert_eq(_sorted(run.keys()), _sorted(RUN_FIELDS), "поля run")
	assert_eq(run["type"], "run")
	assert_eq(int(run["schema"]), TrackRecorder.SCHEMA, "версия формата")
	assert_eq(run["level_id"], ChallengeRig.POLYGON)
	assert_eq(run["challenge"], ChallengeRig.I1)
	assert_eq(int(run["run_seed"]), app.flow.session.world_host().seed(), "зерно мира")
	assert_eq(run["bot"], "", "бота нет")
	assert_eq(_sorted(summary.keys()), _sorted(SUMMARY_FIELDS), "поля summary")
	assert_eq(summary, _expected_summary(result, int(run["run_seed"])), "строка итога — как событие ядра")


## Ожидаемая строка `summary`: итог из события ядра через JSON (числа — как их пишет JSON).
func _expected_summary(result: Dictionary, run_seed: int) -> Dictionary:
	var line := {"type": "summary", "run_seed": run_seed}
	line.merge(TrackRecorder.summary_fields(result))
	return JSON.parse_string(JSON.stringify(line))


func _sorted(keys: Array) -> Array:
	var copy := keys.duplicate()
	copy.sort()
	return copy


## Провал «разбился» в И3 (переходное) идёт через ядро: строка `summary` с этой причиной
## приходит сразу, позднего итога ядра (время) нет.
func test_director_failure_writes_summary_at_once() -> void:
	var dir := ChallengeRig.temp_track_dir("track_fall")
	_dirs.append(dir)
	var app := SceneHelpers.add_app(get_tree())
	app.services.track_directory = dir
	assert_true(await ChallengeRig.start(get_tree(), app, ChallengeRig.I3), "испытание началось")
	var session := app.flow.session
	session.context.player.fell_to_death.emit()
	var result := await ChallengeRig.wait_result(get_tree(), session)
	assert_eq(result.get("reason"), "fell_to_death")
	await MechanicsRig.wait_world_until(get_tree(), session, func() -> bool: return false, LATE_WAIT)
	var lines := _lines(dir)
	assert_eq(lines.size(), 2, "run и один summary: %s" % [lines])
	if lines.size() == 2:
		var summary: Dictionary = JSON.parse_string(lines[1])
		assert_eq(summary["reason"], "fell_to_death", "причина в строке итога")


## F9 сразу после итога: второй строки `summary` нет ни в старом файле, ни в новом (там только
## `run`; он прерван, и его `summary` с `aborted` придёт, когда сессия уйдёт).
func test_restart_after_result_gives_no_second_summary() -> void:
	var dir := ChallengeRig.temp_track_dir("track_f9")
	_dirs.append(dir)
	var app := SceneHelpers.add_app(get_tree())
	app.services.track_directory = dir
	var result := await ChallengeRig.run_i1_with_wasted_press(get_tree(), app)
	assert_false(result.is_empty(), "итог пришёл")
	app.flow.restart()
	await SceneHelpers.wait_loaded(app)
	await SceneHelpers.frames(get_tree(), ChallengeRig.SETTLE_FRAMES)
	var types: Array[String] = []
	for file in DirAccess.get_files_at(dir):
		for line in FileAccess.get_file_as_string(dir.path_join(file)).strip_edges().split("\n"):
			types.append(str((JSON.parse_string(line) as Dictionary)["type"]))
	types.sort()
	assert_eq(types, ["run", "run", "summary"] as Array[String], "два прогона, один итог")


func _lines(dir: String) -> PackedStringArray:
	var files := DirAccess.get_files_at(dir)
	if files.size() != 1:
		return PackedStringArray()
	return FileAccess.get_file_as_string(dir.path_join(files[0])).strip_edges().split("\n")


## ядро считает точно, писатель округляет — время до 1 мс, счёт до 0,1, высота до 1 см.
## В строке JSON — не больше трёх, одного и двух знаков после запятой.
func test_summary_numbers_are_rounded_on_write() -> void:
	var dir := ChallengeRig.temp_track_dir("track_round")
	_dirs.append(dir)
	var recorder := TrackRecorder.new(dir)
	assert_true(recorder.begin_run({"level_id": "x"}), "файл начат")
	var result := {"challenge": "x", "success": true, "reason": "completed", "reason_agent": "",
		"time_s": 59.9999999999979, "score": 400.000000000021,
		"metrics": {"blinks": 0, "climb_height_m": 1.23456789}}
	assert_true(recorder.write_summary(TrackRecorder.summary_fields(result)), "итог записан")
	var lines := _lines(dir)
	assert_eq(lines.size(), 2, "run и summary")
	if lines.size() != 2:
		return
	var raw := lines[1]
	assert_lte(_decimals(raw, "time_s"), 3, "время до мс: %s" % raw)
	assert_lte(_decimals(raw, "score"), 1, "счёт до 0,1: %s" % raw)
	assert_lte(_decimals(raw, "climb_height_m"), 2, "высота до см: %s" % raw)
	var summary: Dictionary = JSON.parse_string(raw)
	assert_almost_eq(float(summary["time_s"]), 60.0, 1e-9)
	assert_almost_eq(float(summary["score"]), 400.0, 1e-9)
	assert_almost_eq(float(summary["climb_height_m"]), 1.23, 1e-9)
	assert_eq(TrackRecorder.round_position(Vector3(1.234, -0.006, 7.0)), [1.23, -0.01, 7.0] as Array[float],
		"координаты до см")
	assert_false(recorder.write_summary({"challenge": "x"}), "вторая строка summary не пишется")


## F9 до итога — в файле прогона `summary` с `aborted`, счётом 0 и всеми метриками.
func test_restart_before_result_writes_aborted() -> void:
	var dir := ChallengeRig.temp_track_dir("track_abort_f9")
	_dirs.append(dir)
	var app := SceneHelpers.add_app(get_tree())
	app.services.track_directory = dir
	assert_true(await ChallengeRig.start(get_tree(), app, ChallengeRig.I1), "испытание началось")
	app.flow.restart()
	await SceneHelpers.wait_loaded(app)
	_assert_one_aborted(dir, "F9")


## выход в меню до итога — тоже `aborted`.
func test_menu_before_result_writes_aborted() -> void:
	var dir := ChallengeRig.temp_track_dir("track_abort_menu")
	_dirs.append(dir)
	var app := SceneHelpers.add_app(get_tree())
	app.services.track_directory = dir
	assert_true(await ChallengeRig.start(get_tree(), app, ChallengeRig.I1), "испытание началось")
	app.flow.show_menu()
	_assert_one_aborted(dir, "меню")


## В каталоге ровно одна строка `summary` — прерванного прогона, по формату итога.
func _assert_one_aborted(dir: String, how: String) -> void:
	var summaries: Array[Dictionary] = []
	for file in DirAccess.get_files_at(dir):
		for line in FileAccess.get_file_as_string(dir.path_join(file)).strip_edges().split("\n"):
			var parsed: Dictionary = JSON.parse_string(line)
			if parsed["type"] == "summary":
				summaries.append(parsed)
	assert_eq(summaries.size(), 1, "%s: одна строка итога: %s" % [how, summaries])
	if summaries.size() != 1:
		return
	var summary := summaries[0]
	assert_eq(_sorted(summary.keys()), _sorted(SUMMARY_FIELDS), "%s: поля summary — как у итога" % how)
	assert_eq(summary["reason"], TrackRecorder.ABORTED_REASON, how)
	assert_false(summary["success"], how)
	assert_eq(float(summary["score"]), 0.0, "%s: счёт 0" % how)
	assert_eq(summary["challenge"], ChallengeRig.I1, how)
	assert_gt(float(summary["time_s"]), 0.0, "%s: время на момент прерывания" % how)


## Знаков после запятой у числа поля `key` в строке JSON; −1 — поля нет.
func _decimals(raw: String, key: String) -> int:
	var re := RegEx.create_from_string("\"%s\":(-?[0-9]+(?:\\.([0-9]+))?)" % key)
	var found := re.search(raw)
	if found == null:
		return -1
	return found.get_string(2).length()


## закрытие окна до итога — `aborted`; уход сессии после этого второй строки не даёт.
func test_window_close_before_result_writes_aborted_once() -> void:
	var dir := ChallengeRig.temp_track_dir("track_abort_close")
	_dirs.append(dir)
	var app := SceneHelpers.add_app(get_tree())
	app.services.track_directory = dir
	assert_true(await ChallengeRig.start(get_tree(), app, ChallengeRig.I1), "испытание началось")
	app.flow.session.notification(NOTIFICATION_WM_CLOSE_REQUEST)
	_assert_one_aborted(dir, "закрытие окна")
	app.flow.show_menu()
	_assert_one_aborted(dir, "закрытие окна, потом меню")
