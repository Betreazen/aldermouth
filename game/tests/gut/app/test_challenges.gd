extends GutTest
## Испытания на полигоне: запуск `--level=<id> --challenge=<id>` через
## `SceneFlow`, зерно из данных, F9 — то же испытание, экран итога с причиной (счёт — у успеха), отказ
## неизвестного испытания. И1 и И3 проходятся и проваливаются по сценарию стенда (`ChallengeRig`):
## игрок переносится и нажимает, как в тестах механик. Строки JSONL — `test_track_recorder.gd`.
## Тесты И3 зависят от геометрии опор `i3_support_*` (`outdoor.toml`) и старта `i3_roofs.toml`: их
## ведёт дальше; точки ниже — по её эталонному пути.

const POLYGON := ChallengeRig.POLYGON
const I1 := ChallengeRig.I1
const I3 := ChallengeRig.I3
const PATROL := ChallengeRig.PATROL
const SETTLE_FRAMES := ChallengeRig.SETTLE_FRAMES
## Кадров на освобождение узлов после `queue_free`.
const FREE_FRAMES := 3
## Перед патрульным: заметит.
const IN_FRONT := 3.0
## И3, эталонный путь: край опоры А (6,0) — вис с земли, верх Б (8,5) и верх В (10,5) — «встал».
const SUPPORT_A_EDGE := Vector3(26.5, 6.0, -38.0)
const SUPPORT_B_TOP := Vector3(37.5, 8.5, -38.0)
const SUPPORT_C_TOP := Vector3(48.5, 10.5, -38.0)
## Восточные края верха А и Б: сюда оснастка переносит игрока перед следующим рывком.
const SUPPORT_A_EAST := Vector3(28.6, 6.0, -38.0)
const SUPPORT_B_EAST := Vector3(39.6, 8.5, -38.0)
## Над пустым северным двором западнее опор, за дальностью рывка с восточного края А: рывок туда —
## в воздух, исход «падает». К востоку луч упёрся бы в стену Б и дал вис.
const INTO_AIR := Vector3(16.0, 7.0, -38.0)
## Сколько ждать прибытия рывка и подъёма из виса, с мира.
const MOVE_WAIT := 3.0
## Ключи причин итога, которые даёт ядро (`ChallengeEnd::key` в `stealth_core::challenge`): у каждой
## есть текст. Новая причина в ядре — строка здесь и ключ `CHALLENGE_END_*` в `strings.csv`.
const REASONS := ["completed", "time_up", "limit_blinks", "limit_wasted_presses", "limit_takedowns",
	"forbidden_blink", "forbidden_wasted_press", "forbidden_takedown", "awareness_suspicious",
	"awareness_alert", "blink_stand", "blink_hang", "blink_fall", "landed_low", "caught", "fell_to_death"]
## Площадка для рывков подряд — выше старта И3 на 10 м: приземление на неё не «упал на землю».
const HIGH_RIG_HEIGHT := 10.0
## успех И1 быстрее этого — ошибка данных испытания (патрульный подходит к герою, старт близко).
const MIN_SUCCESS_S := 4.0
## модельный прогон приседом с начала укладывается сюда, с.
const CROUCH_RUN_MIN_S := 8.0
const CROUCH_RUN_MAX_S := 10.0
## Радиус слышимости обычного хода: шагом — до него, дальше присед.
const WALK_RADIUS_PATH := "noise.footsteps.walk_radius"
## Запас до границы слышимости при переходе на присед, м: присед включается чуть раньше.
const HEARING_MARGIN := 0.3
## Скорость, с которой присед становится подкатом.
const SLIDE_ENTRY_PATH := "player.slide.min_entry_speed"
## прогон 7 (маршрут владельца): рывком до этой дистанции, м, дальше подкат и присед. Подкат
## отсюда кончается ≈ 3,5 м от патрульного.
const OWNER_SLIDE_FROM := 10.5
## прогон 8: рывком до ≈ 10 м от патрульного, дальше присед.
const RUN_THEN_CROUCH_FROM := 10.0
## прогон 9 (уточнение): рывком до этой дистанции, м, дальше подкат и присед — один
## услышанный скрежет.
const FAR_SLIDE_FROM := 12.5
## Шумы движения героя, которые прогон И1 пишет в журнал, и их имена там.
const HERO_MOVEMENT_NOISES := {WorldHost.NOISE_FOOTSTEP: "шаг", WorldHost.NOISE_SLIDE: "скрежет"}
## Дальность выбора жертвы в настройках и запас нажатия внутри неё, м.
const ENGAGE_PATH := "abilities.takedown.engage_distance"
const PRESS_MARGIN := 0.2
## радиус шага по металлу — ×1,4 к камню. Поверхностей в настройках пока нет: прогон «по металлу»
## берёт временную копию настроек с умноженным радиусом хода (`_metal_tuning_copy`).
const METAL_STEP_FACTOR := 1.4
const NOISE_FILE := "noise.toml"
const WALK_RADIUS_KEY := "walk_radius"
## Сколько стоять на старте И3, проверяя, что никто не ловит, с мира (пост ловил за 1,9 с).
const NO_CATCH_WAIT := 4.0

var _app: App
var _track_dir := ""
## Прогон «по металлу»: копия настроек и прежний каталог настроек (откат — в after_each).
var _metal_tuning := ""
var _tuning_source: Variant = null


func before_each() -> void:
	_app = SceneHelpers.add_app(get_tree())
	_track_dir = ChallengeRig.temp_track_dir("challenges")
	_app.services.track_directory = _track_dir


func after_each() -> void:
	await SceneHelpers.teardown(get_tree())
	await _process_frames(FREE_FRAMES)
	ChallengeRig.remove_dir(_track_dir)
	if _tuning_source != null:
		ProjectSettings.set_setting(GameServices.TUNING_DIRECTORY_SETTING, _tuning_source)
		_tuning_source = null
	if not _metal_tuning.is_empty():
		ChallengeRig.remove_dir(_metal_tuning)
	_metal_tuning = ""


func test_challenge_argument_starts_challenge_with_its_seed_and_start() -> void:
	_app.flow.launch(PackedStringArray(["--level=" + POLYGON, "--challenge=" + I1]))
	assert_eq(_app.flow.state, SceneFlow.State.LOADING, "испытание грузится в фоне")
	await SceneHelpers.wait_loaded(_app)
	assert_eq(_app.flow.state, SceneFlow.State.MISSION)
	var session := _app.flow.session
	if session == null:
		return
	assert_eq(session.challenge_id, I1)
	var data := ChallengeRig.data(session, I1)
	assert_eq(session.world_host().seed(), int(data["seed"]), "зерно мира — из данных испытания")
	var start: Array = (data["start"] as Dictionary)["position"]
	var feet := session.context.player.global_position
	assert_almost_eq(feet.x, float(start[0]), 0.01, "игрок на старте испытания")
	assert_almost_eq(feet.z, float(start[2]), 0.01, "игрок на старте испытания")
	assert_eq(session.mission().current_objective_id(), "eliminate_patrol", "задача — из испытания")


func test_level_without_challenge_keeps_mission_seed() -> void:
	_app.flow.launch(PackedStringArray(["--level=" + POLYGON]))
	await SceneHelpers.wait_loaded(_app)
	assert_eq(_app.flow.session.world_host().seed(), 0, "миссия — прежнее зерно")
	assert_eq(_app.flow.session.challenge_id, "")


func test_unknown_challenge_fails_with_reason() -> void:
	_app.flow.launch(PackedStringArray(["--level=" + POLYGON, "--challenge=no_such_challenge"]))
	assert_eq(_app.flow.state, SceneFlow.State.LOAD_FAILED)
	assert_eq(_app.flow.failure_key, SceneFlow.FAIL_UNKNOWN_CHALLENGE)
	assert_eq(_app.flow.load_failed.reason_key(), SceneFlow.FAIL_UNKNOWN_CHALLENGE, "причина на экране")
	assert_null(_app.flow.session, "миссии нет")
	_app.flow.start_challenge("no_such_level", I1)
	assert_eq(_app.flow.failure_key, SceneFlow.FAIL_UNKNOWN_LEVEL, "неизвестный уровень — своя причина")


func test_restart_key_restarts_same_challenge_with_same_seed() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I1), "испытание началось")
	var old_session := _app.flow.session
	var seed := old_session.world_host().seed()
	var key := InputEventKey.new()
	key.physical_keycode = KEY_F9
	key.pressed = true
	get_tree().root.push_input(key)
	await SceneHelpers.wait_loaded(_app)
	var session := _app.flow.session
	assert_false(session == old_session, "новая сессия")
	assert_eq(session.challenge_id, I1, "то же испытание")
	assert_eq(session.world_host().seed(), seed, "то же зерно")
	assert_eq(session.world_host().world_time(), 0.0, "с начала")


func test_menu_lists_challenges_of_level() -> void:
	_app.flow.launch(PackedStringArray())
	assert_eq(_app.flow.main_menu.challenge_ids(POLYGON), PackedStringArray([I1, I3]),
		"испытания полигона — из папки данных, по алфавиту")


func test_every_reason_and_title_has_text_in_both_languages() -> void:
	var keys: Array[String] = [MissionDirector.CHALLENGE_SUCCESS_KEY, MissionDirector.CHALLENGE_FAILED_KEY,
		MissionSummary.SCORE_KEY, MissionSummary.TIME_KEY, SceneFlow.FAIL_UNKNOWN_CHALLENGE]
	for metric: String in MissionSummary.SHOWN_METRICS:
		keys.append(MissionSummary.METRIC_PREFIX + metric.to_upper())
	for reason: String in REASONS:
		keys.append(MissionSummary.REASON_PREFIX + reason.to_upper())
	var config := GameConfig.load_from("res://data/tuning")
	for challenge: Dictionary in LevelCatalog.entry(POLYGON, config)["challenges"]:
		keys.append(str(challenge["title_key"]))
	for locale: String in ["en", "ru"]:
		var translation := TranslationServer.get_translation_object(locale)
		for key in keys:
			assert_false(String(translation.get_message(key)).is_empty(), "%s: текст %s" % [locale, key])


func test_i1_passes_from_behind_with_one_wasted_press() -> void:
	var result := await ChallengeRig.run_i1_with_wasted_press(get_tree(), _app)
	assert_true(result.get("success", false), "устранение со спины — успех: %s" % [result])
	assert_eq(result.get("reason"), "completed")
	var metrics: Dictionary = result.get("metrics", {})
	assert_eq(int(metrics.get("wasted_presses", -1)), 1, "одно нажатие впустую")
	assert_eq(int((metrics.get("wasted_by_reason", {}) as Dictionary).get("too_far", -1)), 1, "причина — далеко")
	var time_s := float(result.get("time_s", 0.0))
	assert_almost_eq(float(result.get("score", 0.0)), 1000.0 - 10.0 * time_s - 200.0, 1e-6, "счёт по формуле")
	assert_eq(_app.flow.state, SceneFlow.State.SUMMARY, "экран итога")
	assert_eq(_app.flow.summary.result_key(), MissionDirector.CHALLENGE_SUCCESS_KEY)
	assert_eq(_app.flow.summary.reason_key(), &"CHALLENGE_END_COMPLETED", "причина на экране")
	assert_true(_app.flow.summary.score_text().contains(str(roundi(float(result.get("score", 0.0))))),
		"счёт на экране")


func test_i1_same_seed_and_scenario_give_same_result() -> void:
	var first := await ChallengeRig.run_i1_with_wasted_press(get_tree(), _app)
	await SceneHelpers.teardown(get_tree())
	_app = SceneHelpers.add_app(get_tree())
	_app.services.track_directory = _track_dir
	var second := await ChallengeRig.run_i1_with_wasted_press(get_tree(), _app)
	assert_false(first.is_empty(), "первый прогон дал итог")
	assert_eq(second, first, "итог совпадает")


func test_i1_fails_when_patrol_notices() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I1), "испытание началось")
	var session := _app.flow.session
	# Игрок переносится перед патрульным оснасткой (как в `MechanicsRig`): тест проверяет правило
	# провала по вниманию, а не путь к охраннику.
	var patrol := MechanicsRig.guard(session, PATROL)
	SceneHelpers.place_player(session, patrol.global_position - patrol.global_basis.z * IN_FRONT)
	var result := await ChallengeRig.wait_result(get_tree(), session)
	assert_false(result.get("success", true), "замечен — провал: %s" % [result])
	assert_eq(result.get("reason"), "awareness_suspicious")
	assert_eq(result.get("reason_agent"), PATROL)
	assert_eq(_app.flow.summary.result_key(), MissionDirector.CHALLENGE_FAILED_KEY)
	assert_eq(_app.flow.summary.reason_key(), &"CHALLENGE_END_AWARENESS_SUSPICIOUS")


func test_i1_fails_on_blink() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I1), "испытание началось")
	var session := _app.flow.session
	ChallengeRig.press_blink(session)
	var result := await ChallengeRig.wait_result(get_tree(), session)
	assert_false(result.get("success", true), "телепорт запрещён: %s" % [result])
	assert_eq(result.get("reason"), "forbidden_blink", "потолок 0 — запрет")
	assert_eq(_app.flow.summary.reason_key(), &"CHALLENGE_END_FORBIDDEN_BLINK")
	_assert_failure_screen(result)


## Эталонный путь: вис на А и подтягивание, «встал» на Б, «встал» на В — цель.
func test_i3_passes_over_three_supports() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I3), "испытание началось")
	var session := _app.flow.session
	var player := session.context.player
	ChallengeRig.aim_at(player, SUPPORT_A_EDGE)
	ChallengeRig.press_blink(session)
	assert_true(await _wait_mode(session, WorldHost.PLAYER_HANG), "с земли на опору А — вис")
	var presses: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.forward_pressed = presses[0] == 0
		presses[0] += 1
	)
	assert_true(await _wait_mode(session, WorldHost.PLAYER_GROUND), "подъём из виса")
	MechanicsRig.drive(session, Callable())
	assert_gt(player.global_position.y, 5.5, "на опоре А")
	# По верху опоры к восточному краю игрок переносится оснасткой (как в `MechanicsRig`): тест
	# проверяет правила испытания (рывки, исходы, цель), а не ходьбу по опоре.
	await _blink_from(session, SUPPORT_A_EAST, SUPPORT_B_TOP)
	var on_b := func() -> bool:
		return player.mode() == WorldHost.PLAYER_GROUND and player.global_position.y > 8.0
	assert_true(await MechanicsRig.wait_world_until(get_tree(), session, on_b, MOVE_WAIT),
		"на опоре Б — встал, игрок %s" % [player.global_position])
	await _blink_from(session, SUPPORT_B_EAST, SUPPORT_C_TOP)
	var result := await ChallengeRig.wait_result(get_tree(), session)
	assert_true(result.get("success", false), "на опоре В — успех: %s, игрок %s" % [result, player.global_position])
	var metrics: Dictionary = result.get("metrics", {})
	assert_eq(int(metrics.get("blinks", -1)), 3, "три рывка")
	var outcomes: Dictionary = metrics.get("blink_outcomes", {})
	assert_eq([int(outcomes.get("stand", -1)), int(outcomes.get("hang", -1)), int(outcomes.get("fall", -1))],
		[2, 1, 0], "вис и два «встал»")
	# `i3_roofs.toml [score]`: 1000 − 100·рывков − 10·t, рывков 3.
	var time_s := float(result.get("time_s", 0.0))
	assert_almost_eq(float(result.get("score", 0.0)), 1000.0 - 300.0 - 10.0 * time_s, 1e-6, "счёт по формуле")


## рывок в воздух с опоры А и падение на землю старта — провал «упал на землю»; исход
## `fall` остаётся метрикой рывка. Игрок переносится на опору оснасткой (как в `MechanicsRig`): тест
## проверяет правило испытания, а не путь наверх.
func test_i3_fails_when_blink_into_air_ends_on_ground() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I3), "испытание началось")
	var session := _app.flow.session
	SceneHelpers.place_player(session, SUPPORT_A_EAST)
	await SceneHelpers.frames(get_tree(), SETTLE_FRAMES)
	ChallengeRig.aim_at(session.context.player, INTO_AIR)
	ChallengeRig.press_blink(session)
	var result := await ChallengeRig.wait_result(get_tree(), session)
	assert_false(result.get("success", true), "рывок в воздух и земля — провал: %s" % [result])
	assert_eq(result.get("reason"), "landed_low")
	var outcomes: Dictionary = (result.get("metrics", {}) as Dictionary).get("blink_outcomes", {})
	assert_eq(int(outcomes.get("fall", -1)), 1, "исход «падает» посчитан метрикой")


## после первого рывка (вис на опоре А у старта) игрок отпускает край и встаёт на землю — провал.
func test_i3_fails_when_player_lets_go_of_hang() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I3), "испытание началось")
	var session := _app.flow.session
	ChallengeRig.aim_at(session.context.player, SUPPORT_A_EDGE)
	ChallengeRig.press_blink(session)
	assert_true(await _wait_mode(session, WorldHost.PLAYER_HANG), "с земли на опору А — вис")
	MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.crouch = true)
	var result := await ChallengeRig.wait_result(get_tree(), session)
	MechanicsRig.drive(session, Callable())
	assert_false(result.get("success", true), "спрыгнул на землю — провал: %s" % [result])
	assert_eq(result.get("reason"), "landed_low")
	assert_eq(_app.flow.summary.reason_key(), &"CHALLENGE_END_LANDED_LOW")


func test_i3_fails_when_blinks_run_out() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I3), "испытание началось")
	var session := _app.flow.session
	# Площадка оснастки выше старта: рывки по ней — не «упал на землю», тест проверяет потолок рывков.
	var up := Vector3(0.0, HIGH_RIG_HEIGHT, 0.0)
	MechanicsRig.add_block(session, MechanicsRig.MOVE_RIG_ORIGIN + up - Vector3(0.0, 1.0, 0.0),
		Vector3(MechanicsRig.MOVE_RIG_SIZE, 1.0, MechanicsRig.MOVE_RIG_SIZE))
	await MechanicsRig.settle_at(get_tree(), session, MechanicsRig.MOVE_RIG_ORIGIN + up + Vector3(0.0, 0.0, 15.0))
	session.context.player.camera.set_pitch_deg(-30.0)
	var cooldown := MechanicsRig.tuning(session, "abilities.blink.cooldown")
	var gap := ceili((cooldown + 0.3) * Engine.physics_ticks_per_second)
	var frame: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.blink_held = frame[0] % gap == 0
		frame[0] += 1
	)
	var limit := int((ChallengeRig.data(session, I3)["limits"] as Dictionary)["blinks"])
	var result := await ChallengeRig.wait_result(get_tree(), session, (cooldown + 0.5) * (limit + 2))
	MechanicsRig.drive(session, Callable())
	assert_false(result.get("success", true), "рывок сверх потолка — провал: %s" % [result])
	assert_eq(result.get("reason"), "limit_blinks")
	assert_eq(int((result.get("metrics", {}) as Dictionary).get("blinks", -1)), limit + 1, "рывков — потолок плюс один")


func test_i3_fails_when_time_runs_out() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I3), "испытание началось")
	var session := _app.flow.session
	var limit := float((ChallengeRig.data(session, I3)["limits"] as Dictionary)["time_s"])
	var result := await ChallengeRig.wait_result(get_tree(), session, limit + 2.0)
	assert_false(result.get("success", true), "время вышло: %s" % [result])
	assert_eq(result.get("reason"), "time_up")
	assert_almost_eq(float(result.get("time_s", 0.0)), limit, 1.0 / 60.0 + 1e-6, "итог — в такте конца времени")
	assert_eq(_app.flow.summary.reason_key(), &"CHALLENGE_END_TIME_UP")


# --- Помощники -----------------------------------------------------------------------------------

func _wait_mode(session: MissionSession, mode: int) -> bool:
	var player := session.context.player
	return await MechanicsRig.wait_world_until(get_tree(), session,
		func() -> bool: return player.mode() == mode, MOVE_WAIT)


## Перенос игрока в `from`, ожидание перезарядки и рывок в `target`.
func _blink_from(session: MissionSession, from: Vector3, target: Vector3) -> void:
	SceneHelpers.place_player(session, from)
	var cooled := func() -> bool: return float(session.world_host().hud_snapshot()["blink_cooldown"]) <= 0.0
	assert_true(await MechanicsRig.wait_world_until(get_tree(), session, cooled, MOVE_WAIT), "перезарядка прошла")
	ChallengeRig.aim_at(session.context.player, target)
	ChallengeRig.press_blink(session)


func _process_frames(count: int) -> void:
	for i in count:
		await get_tree().process_frame


## Переходное: смертельное падение решает директор, но в испытании он отдаёт его ядру
## командой — экран итога берёт причину и счёт из `ChallengeFinished`, как у остальных причин.
func test_fall_to_death_in_challenge_ends_through_core() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I3), "испытание началось")
	var session := _app.flow.session
	session.context.player.fell_to_death.emit()
	var result := await ChallengeRig.wait_result(get_tree(), session)
	assert_eq(result.get("reason"), "fell_to_death", "причина — из ядра: %s" % [result])
	assert_false(result.get("success", true))
	assert_eq(_app.flow.state, SceneFlow.State.SUMMARY, "экран итога")
	assert_eq(_app.flow.summary.result_key(), MissionDirector.CHALLENGE_FAILED_KEY)
	assert_eq(_app.flow.summary.reason_key(), &"CHALLENGE_END_FELL_TO_DEATH")
	assert_eq(_app.flow.summary.score_text(), "", "при провале строки счёта нет")
	assert_false(_app.flow.summary.time_text().is_empty(), "время на экране")


## экран провала — «Провал», причина словами, время и свои метрики испытания; строки «Счёт»
## нет, счёт итога — 0.
func _assert_failure_screen(result: Dictionary) -> void:
	var summary := _app.flow.summary
	assert_eq(float(result.get("score", -1.0)), 0.0, "провал — счёт 0")
	assert_eq(summary.result_key(), MissionDirector.CHALLENGE_FAILED_KEY, "заголовок «Провал»")
	assert_eq(String(TranslationServer.get_translation_object("ru").get_message(MissionDirector.CHALLENGE_FAILED_KEY)),
		"Провал", "текст заголовка")
	assert_eq(summary.score_text(), "", "строки счёта нет")
	assert_false(summary.time_text().is_empty(), "время на экране")
	# И1: свои метрики — рывки (потолок 0) и промахи устранения (в счёте), значения — из итога ядра.
	var metrics: Dictionary = result.get("metrics", {})
	var lines := summary.metrics_text().split("\n")
	assert_eq(lines.size(), 2, "метрики испытания на экране: %s" % [lines])
	if lines.size() == 2:
		assert_true(lines[0].ends_with(": %d" % int(metrics.get("blinks", -1))), "рывки: %s" % lines[0])
		assert_true(lines[1].ends_with(": %d" % int(metrics.get("wasted_presses", -1))), "промахи: %s" % lines[1])


## у И3 охраны нет — пост западного двора не появляется и никого не ловит.
func test_i3_has_no_guards() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I3), "испытание началось")
	var session := _app.flow.session
	assert_eq(session.context.guards.size(), 0, "охраны в испытании нет")
	assert_eq(session.level.guards().size(), 0, "узлов охраны в уровне нет")
	var result := await ChallengeRig.wait_result(get_tree(), session, NO_CATCH_WAIT)
	assert_true(result.is_empty(), "стоя на старте, игрок не пойман: %s" % [result])


## в И1 — только свой патрульный.
func test_i1_has_only_its_patrol() -> void:
	assert_true(await ChallengeRig.start(get_tree(), _app, I1), "испытание началось")
	var session := _app.flow.session
	var ids: Array[String] = []
	for guard in session.context.guards:
		ids.append(guard.content_key())
	assert_eq(ids, [PATROL] as Array[String], "охрана испытания — из данных")


## модельный прогон И1: со старта герой идёт прямо на патрульного шагом (`run` —
## рывком), пока до него дальше `crouch_from` м, ближе — приседом, и жмёт устранение, когда жертва
## ближе дальности выбора. `crouch_from = INF` — присед с начала, `0` — до конца без приседа. Присед на
## скорости рывка — подкат (как у игрока); `brake` — перед приседом сбросить скорость ходом ниже входа
## в подкат, чтобы присед остался приседом. Итог испытания и числа прогона: `walked_to` — наименьшая
## дистанция без приседа, `heard_steps` — шумы движения героя (шаг, скрежет подката) в радиусе
## слышимости (дистанция до глаз патрульного и подозрение в кадре шума), `peak_suspicion` — наибольшее
## подозрение патрульного, `pressed_at` — дистанция при первом нажатии устранения.
func _i1_model_run(crouch_from: float, run := false, brake := false) -> Dictionary:
	if not await ChallengeRig.start(get_tree(), _app, I1):
		return {}
	var session := _app.flow.session
	var patrol := MechanicsRig.guard(session, PATROL)
	var player := session.context.player
	var reach := MechanicsRig.tuning(session, ENGAGE_PATH) - PRESS_MARGIN
	var walked_to: Array[float] = [INF]
	var pressed_at: Array[float] = [-1.0]
	var peak: Array[float] = [0.0]
	var heard_steps: Array[String] = []
	var slide_entry := MechanicsRig.tuning(session, SLIDE_ENTRY_PATH)
	var on_noise := func(event: int, position: Vector3, radius: float) -> void:
		var distance := patrol.eyes_position().distance_to(position)
		if event in HERO_MOVEMENT_NOISES and distance <= radius:
			heard_steps.append("%s %.2f м (подозрение в кадре шума %.3f)" % [
				HERO_MOVEMENT_NOISES[event], distance, _suspicion(session, patrol)])
	session.context.events.noise.connect(on_noise)
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		var to := patrol.global_position - player.global_position
		to.y = 0.0
		player.rotation.y = atan2(-to.x, -to.z)
		input.move = Vector2(0.0, -1.0)
		input.crouch = to.length() <= crouch_from
		if brake and input.crouch \
				and Vector2(player.velocity.x, player.velocity.z).length() >= slide_entry:
			input.crouch = false
		input.run = run and to.length() > crouch_from
		if not input.crouch:
			walked_to[0] = minf(walked_to[0], to.length())
		input.attack_pressed = to.length() <= reach
		if input.attack_pressed and pressed_at[0] < 0.0:
			pressed_at[0] = to.length()
		peak[0] = maxf(peak[0], _suspicion(session, patrol))
	)
	var limit := float((ChallengeRig.data(session, I1)["limits"] as Dictionary)["time_s"])
	var result := await ChallengeRig.wait_result(get_tree(), session, limit + 1.0)
	MechanicsRig.drive(session, Callable())
	if is_instance_valid(session) and session.context.events.noise.is_connected(on_noise):
		session.context.events.noise.disconnect(on_noise)
	result["walked_to"] = walked_to[0]
	result["heard_steps"] = heard_steps
	result["peak_suspicion"] = peak[0]
	result["pressed_at"] = pressed_at[0]
	result["walk_radius"] = MechanicsRig.tuning(session, WALK_RADIUS_PATH)
	gut.p("И1, модельный прогон (присед с %.1f м, рывок %s, сброс скорости %s): успех %s за %.2f с, причина %s; без приседа до %.2f м; шумы движения в радиусе: %s; подозрение до %.3f; нажатие на %.2f м" % [
		crouch_from, run, brake, result.get("success", false), float(result.get("time_s", 0.0)),
		result.get("reason", ""), walked_to[0], ", ".join(heard_steps), peak[0], pressed_at[0]])
	return result


## 1,.6: успех прогона — не быстрее 4 с.
func _assert_not_too_fast(result: Dictionary) -> void:
	if result.get("success", false):
		assert_gte(float(result.get("time_s", 0.0)), MIN_SUCCESS_S, "успех не быстрее 4 с")


## 1: приседом с начала — успех за 8–10 с.
func test_i1_crouch_run_succeeds_in_design_time() -> void:
	var result := await _i1_model_run(INF)
	assert_true(result.get("success", false), "догнал приседом и устранил: %s" % [result])
	assert_between(float(result.get("time_s", 0.0)), CROUCH_RUN_MIN_S, CROUCH_RUN_MAX_S,
		"прогон приседом — 8–10 с")
	_assert_not_too_fast(result)


## 2: шагом до границы слышимости хода, дальше приседом — успех, не быстрее 4 с.
func test_i1_walk_then_crouch_succeeds_not_faster_than_floor() -> void:
	var radius := float(GameConfig.load_from("res://data/tuning").value(WALK_RADIUS_PATH))
	var result := await _i1_model_run(radius + HEARING_MARGIN)
	assert_true(result.get("success", false), "шагом, потом приседом — успех: %s" % [result])
	_assert_not_too_fast(result)


## 3: шагом до конца по камню — окно между радиусом 3,5 м и дальностью устранения вмещает 1–2
## услышанных шага. Принятый исход — успех (один шаг, ≈ 0,17 < порога «проверить»), не быстрее 4 с;
## числа прогона — в журнале теста.
func test_i1_walk_to_the_end_on_stone_succeeds() -> void:
	var result := await _i1_model_run(0.0)
	assert_true(result.get("success", false), "шагом до конца по камню — успех: %s" % [result])
	_assert_not_too_fast(result)


## 4: шагом до конца по маршруту из металла (радиус шага ×1,4) — провал по вниманию: 2–3
## услышанных шага, патрульный оборачивается. Поверхностей в настройках пока нет: стенд берёт
## временную копию настроек с радиусом хода по металлу (откат — в after_each), данные полигона не
## трогает.
func test_i1_walk_to_the_end_is_heard() -> void:
	var stone := float(GameConfig.load_from(_tuning_directory()).value(WALK_RADIUS_PATH))
	var problem := _use_metal_tuning_copy(stone * METAL_STEP_FACTOR)
	assert_eq(problem, "", "копия настроек «металл»")
	if not problem.is_empty():
		return
	var result := await _i1_model_run(0.0)
	assert_almost_eq(float(result.get("walk_radius", 0.0)), stone * METAL_STEP_FACTOR, 1e-3,
		"испытание шло по копии «металл»")
	assert_false(result.get("success", false), "шагом до конца по металлу — не успех: %s" % [result])
	assert_eq(result.get("reason"), "awareness_suspicious", "провал по вниманию")


## 5: рывком до конца — провал по вниманию (шаги рывка слышно за 9 м).
func test_i1_run_to_the_end_is_heard() -> void:
	var result := await _i1_model_run(0.0, true)
	assert_false(result.get("success", false), "рывком до конца — не успех: %s" % [result])
	assert_eq(result.get("reason"), "awareness_suspicious", "провал по вниманию")


## 7, маршрут владельца: рывком за границей слышимости рывка (9 м), с `OWNER_SLIDE_FROM` присед —
## подкат, дальше присед. Подкат кончается ближе 6 м от патрульного: 1–2 услышанных скрежета с полом
## провал по вниманию. До (линейный спад) этот маршрут проходил быстрее 4 с.
func test_i1_run_slide_crouch_is_heard() -> void:
	var result := await _i1_model_run(OWNER_SLIDE_FROM, true)
	assert_false(result.get("success", false), "рывок, подкат, присед — не успех: %s" % [result])
	assert_eq(result.get("reason"), "awareness_suspicious", "провал по вниманию")


## 8: рывком до ≈ 10 м от патрульного, там сброс скорости и присед без подката — успех, не
## быстрее 4 с.
func test_i1_run_then_crouch_succeeds_not_faster_than_floor() -> void:
	var result := await _i1_model_run(RUN_THEN_CROUCH_FROM, true, true)
	assert_true(result.get("success", false), "рывком, потом приседом — успех: %s" % [result])
	_assert_not_too_fast(result)


## 9 (уточнение): подкат с 12,5 м, потом присед — один услышанный скрежет, успех не быстрее
## 4 с (задуманное мастерство на грани).
func test_i1_far_slide_then_crouch_succeeds_not_faster_than_floor() -> void:
	var result := await _i1_model_run(FAR_SLIDE_FROM, true)
	assert_true(result.get("success", false), "подкат издалека, потом присед — успех: %s" % [result])
	_assert_not_too_fast(result)


func _tuning_directory() -> String:
	return str(ProjectSettings.get_setting(GameServices.TUNING_DIRECTORY_SETTING, ""))


## Подозрение патрульного из снимка мира (`WorldHost.agent_snapshot`).
func _suspicion(session: MissionSession, guard: Guard) -> float:
	return float(session.context.world.agent_snapshot(guard.agent_index()).get("suspicion", 0.0))


## Временная копия каталога настроек, где радиус хода — `walk_radius` (металл), и подмена ею
## каталога проекта до after_each. Пусто — получилось, иначе что не так (недоделанную копию убирает
## after_each).
func _use_metal_tuning_copy(walk_radius: float) -> String:
	var source := _tuning_directory()
	_metal_tuning = ChallengeRig.temp_track_dir("metal_tuning")
	if DirAccess.make_dir_recursive_absolute(_metal_tuning) != OK:
		return "не создать каталог %s" % _metal_tuning
	for file in DirAccess.get_files_at(source):
		if file.get_extension() == "toml" and DirAccess.copy_absolute(source.path_join(file), _metal_tuning.path_join(file)) != OK:
			return "не скопировать %s в %s" % [file, _metal_tuning]
	var path := _metal_tuning.path_join(NOISE_FILE)
	var lines := FileAccess.get_file_as_string(path).split("\n")
	var found := 0
	for i in lines.size():
		if lines[i].begins_with(WALK_RADIUS_KEY + " "):
			lines[i] = "%s = %.3f" % [WALK_RADIUS_KEY, walk_radius]
			found += 1
	if found != 1:
		return "не нашёл одну строку «%s = …» в %s: найдено %d — формат файла изменился, поправь стенд" % [
			WALK_RADIUS_KEY, NOISE_FILE, found]
	var file := FileAccess.open(path, FileAccess.WRITE)
	if file == null:
		return "не записать %s: %s" % [path, error_string(FileAccess.get_open_error())]
	file.store_string("\n".join(lines))
	file.close()
	_tuning_source = ProjectSettings.get_setting(GameServices.TUNING_DIRECTORY_SETTING, "")
	ProjectSettings.set_setting(GameServices.TUNING_DIRECTORY_SETTING, _metal_tuning)
	return ""
