extends GutTest
## Эталонные тесты стелса до миграции (М1): зрение, слух, тревога, тела и правила директора на
## своём стенде (`tests/support/stealth_stand.tscn`). Ожидаемые числа — фактические значения
## нынешнего кода, снятые калибровочным прогоном, а не «как должно быть».
##
## Сценарии говорят только словарём пробы (`StealthProbe`): при переносе восприятия в ядро (М15)
## меняется проба, а сценарии и числа остаются.
##
## STEALTH_BASELINE_CALIBRATE=1 печатает каждый замер времени строкой `CALIBRATE <имя> <значение>`;
## STEALTH_PHASE_OFFSET=N сдвигает стартовые кадры (фазу круга обновления датчиков).

## Допуск по времени, с: не меньше 2 / sensor_update_hz (12 Гц → 0,167 с) и не больше 0,25 с.
const TIME_TOLERANCE := 0.2
## «Быстрее этого» — реакция почти мгновенная (следующее обновление датчика), с.
const FAST_REACTION := 0.2
## Сколько ждать «ничего не происходит», с.
const QUIET_SECONDS := 3.0
## Предел ожидания события, с.
const MAX_WAIT := 10.0

## Заметность неподвижного игрока (настройка `player.toml` → `[exposure]`).
const EXPOSURE_STANDING := 1.0
const EXPOSURE_CROUCHED := 0.5
const NEAR_DISTANCE := 3.0
const WIDE_ANGLE_DISTANCE := 6.0
const WIDE_ANGLE_DEG := 40.0
const BEHIND_DISTANCE := 4.0
const WALL_DISTANCE := 5.0
const WALL_SIZE := Vector3(4.0, 3.0, 0.5)
## Присед за спиной: дальше периферийного зрения (1 м), туда-сюда поперёк по 1 с.
const CROUCH_BEHIND_DISTANCE := 2.5
const CROUCH_LEG_SECONDS := 1.0
## Шум за стеной: радиус, м; повтор, с.
const MUFFLED_RADIUS := 10.0
const MUFFLED_INTERVAL := 0.25
## Громкий шум: вплотную за спиной, раз в четверть секунды.
const LOUD_RADIUS := 10.0
const LOUD_DISTANCE := 1.5
const LOUD_INTERVAL := 0.25
const LOUD_MAX_WAIT := 4.0
## Сколько держать игрока в погоне перед устранением, с: больше паузы между криками (6 с).
const CHASE_BEFORE_BODY := 6.5
const CHASE_DISTANCE := 6.0
const CHASE_WITH_BODY := 2.0
## Сколько смотреть на тело после первого крика, с: больше паузы между криками.
const BODY_WATCH_SECONDS := 8.0
## Сколько кричавший остаётся в тревоге после своего крика (проверка), с.
const AFTER_SHOUT_SECONDS := 1.0
## Крик без игрока: куда указывает кричавший, м перед ним.
const SHOUT_POINT_DISTANCE := 5.0

# Ожидаемые времена, с: фактические значения на коммите c25fdf3, допуск ±TIME_TOLERANCE.
# Калибровка: при одной фазе прогоны совпадают до кадра; при сдвигах стартовых кадров 0–4 (все фазы
# круга датчиков) каждое время гуляет не больше чем на 0,067 с — внутри допуска.
## 3 м прямо, стоя: заметность 1,0 × ближний конус 1,1/с.
const NEAR_STANDING_SUSPICIOUS := 0.233
const NEAR_STANDING_ALERTED := 0.9
## То же присев: заметность 0,5.
const NEAR_CROUCHED_SUSPICIOUS := 0.4
const NEAR_CROUCHED_ALERTED := 1.9
## 15,5 м прямо (середина дальнего конуса). Тревога раньше 1 / 0,275 с: настороже охранник
## идёт проверять и входит в ближний конус.
const FAR_STANDING_SUSPICIOUS := 0.733
const FAR_STANDING_ALERTED := 3.067
## 6 м под 40° (внутри ближнего конуса 50°, вне дальнего 24°): как прямо.
const WIDE_ANGLE_SUSPICIOUS := 0.233
const WIDE_ANGLE_ALERTED := 0.9
## Шаги игрока, снятые с его ходьбы. Радиус — настройка (`noise.toml` walk_radius / run_radius),
## не поведение: проверяется, чтобы доли радиуса ниже значили то, что написано.
const WALK_STEP_RADIUS := 3.5
const WALK_STEP_INTERVAL := 0.367
## Шаги на 0,8 радиуса за спиной: «настороже» со второго шага., 21.12.2026: каждый услышанный шаг
## заметен, 2 шага по ≈ 0,17 вместо 4 по 0,05.
const WALK_INSIDE_HEARD := 0.4
const RUN_STEP_RADIUS := 9.0
const RUN_STEP_INTERVAL := 0.317
const RUN_INSIDE_HEARD := 0.37
## Погоня: игрок исчез → через lose_target_time (2,5 с) обыск, и только тогда тело → крик.
const CHASE_BODY_FOUND_AFTER_LOSS := 2.667
## Громкий мажорный шум за спиной (радиус 10 м, 1,5 м до уха, раз в 0,25 с) → обыск.
const LOUD_TO_SEARCH := 1.067
# Почти мгновенные реакции (на калибровке 0,017–0,05 с) проверяются как «быстрее FAST_REACTION»:
# крик → союзник обыскивает; тело в поле зрения → обыск; первый крик над телом.

var probe: StealthProbe


func before_each() -> void:
	probe = await StealthProbe.boot(get_tree())


func after_each() -> void:
	await probe.shutdown()


# --- Проверка стенда -------------------------------------------------------------------------------

## Проверка самого стенда, не поведения: два охранника, оба воспринимают, спокойны при игроке вдали.
func test_stand_boots_calm() -> void:
	assert_eq(probe.guard_count(), 2, "на стенде два охранника")
	assert_eq(probe.perceiving_count(), 2, "у обоих работает восприятие")
	assert_true(await probe.stays_calm(probe.watcher(), QUIET_SECONDS), "Watcher спокоен, игрок далеко")
	assert_true(probe.is_calm(probe.buddy()), "Buddy спокоен")


# --- Зрение ----------------------------------------------------------------------------------------

func test_near_zone_standing() -> void:
	var times := await _sight_times(NEAR_DISTANCE, 0.0, false)
	_check_time("near_standing_suspicious", times[0], NEAR_STANDING_SUSPICIOUS)
	_check_time("near_standing_alerted", times[1], NEAR_STANDING_ALERTED)


func test_near_zone_crouched() -> void:
	var times := await _sight_times(NEAR_DISTANCE, 0.0, true)
	_check_time("near_crouched_suspicious", times[0], NEAR_CROUCHED_SUSPICIOUS)
	_check_time("near_crouched_alerted", times[1], NEAR_CROUCHED_ALERTED)


func test_far_cone_standing() -> void:
	var cones := probe.vision()
	var times := await _sight_times((cones.near_range + cones.far_range) * 0.5, 0.0, false)
	_check_time("far_standing_suspicious", times[0], FAR_STANDING_SUSPICIOUS)
	_check_time("far_standing_alerted", times[1], FAR_STANDING_ALERTED)


func test_far_cone_edge_not_seen() -> void:
	probe.place_near(probe.watcher(), probe.vision().far_range + StealthProbe.BEYOND_FAR, 0.0)
	assert_true(await probe.stays_calm(probe.watcher(), QUIET_SECONDS), "за пределом дальнего конуса не видит")


func test_near_cone_wide_angle() -> void:
	var times := await _sight_times(WIDE_ANGLE_DISTANCE, WIDE_ANGLE_DEG, false)
	_check_time("wide_angle_suspicious", times[0], WIDE_ANGLE_SUSPICIOUS)
	_check_time("wide_angle_alerted", times[1], WIDE_ANGLE_ALERTED)


func test_outside_near_angle_and_far_cone_not_seen() -> void:
	var angle := probe.vision().near_half_angle_deg + StealthProbe.BEYOND_NEAR_ANGLE_DEG
	probe.place_near(probe.watcher(), WIDE_ANGLE_DISTANCE, angle)
	assert_true(await probe.stays_calm(probe.watcher(), QUIET_SECONDS), "сбоку вне углов обоих конусов не видит")


func test_behind_not_seen() -> void:
	probe.place_near(probe.watcher(), BEHIND_DISTANCE, 180.0)
	assert_true(await probe.stays_calm(probe.watcher(), QUIET_SECONDS), "за спиной не видит")


func test_wall_blocks_sight() -> void:
	var watcher := probe.watcher()
	await probe.add_wall(probe.point_from(watcher, WALL_DISTANCE * 0.5, 0.0), WALL_SIZE)
	probe.place_near(watcher, WALL_DISTANCE, 0.0)
	assert_true(await probe.stays_calm(watcher, QUIET_SECONDS), "за стеной не видит")


# --- Слух ------------------------------------------------------------------------------------------

func test_footsteps_walk_inside_and_outside_radius() -> void:
	await _footsteps_case("walk", false, WALK_STEP_RADIUS, WALK_STEP_INTERVAL, WALK_INSIDE_HEARD)


func test_footsteps_run_inside_and_outside_radius() -> void:
	await _footsteps_case("run", true, RUN_STEP_RADIUS, RUN_STEP_INTERVAL, RUN_INSIDE_HEARD)


## Сквозная проверка: живой игрок ходит по дуге за спиной, шаги шумит сам игрок.
func test_player_walking_behind_is_heard() -> void:
	var outside_guard := probe.buddy()
	var mark := probe.noise_mark()
	probe.start_arc_walk(outside_guard, WALK_STEP_RADIUS * StealthProbe.OUTSIDE_RADIUS)
	assert_true(await probe.stays_calm(outside_guard, QUIET_SECONDS), "ход снаружи радиуса не слышен")
	assert_gt(probe.footstep_noises_since(mark), 0, "снаружи игрок шумел шагами")

	var inside_guard := probe.watcher()
	probe.start_arc_walk(inside_guard, WALK_STEP_RADIUS * StealthProbe.INSIDE_RADIUS)
	var heard := await probe.time_to_heard(inside_guard, MAX_WAIT)
	assert_true(heard >= 0.0, "ход внутри радиуса за спиной слышен")
	assert_gt(probe.walked_distance(), 1.0, "игрок шёл")


func test_crouch_is_silent() -> void:
	var watcher := probe.watcher()
	probe.crouch()
	await probe.wait_seconds(1.0)
	assert_true(probe.is_player_crouching(), "игрок присел")
	probe.place(probe.point_from(watcher, CROUCH_BEHIND_DISTANCE, 180.0), probe.position_of(watcher))
	var mark := probe.noise_mark()
	probe.start_crouch_sweep(CROUCH_LEG_SECONDS)
	var calm := await probe.stays_calm(watcher, QUIET_SECONDS)
	assert_gt(probe.walked_distance(), 1.0, "игрок двигался в приседе")
	assert_true(probe.is_player_crouching(), "всё время в приседе")
	assert_eq(probe.footstep_noises_since(mark), 0, "присед не шумит шагами")
	assert_true(calm, "охранник не слышит присед за спиной")


## Фактический результат: стена сокращает радиус шума (occlusion_factor 0,45), поэтому шум на
## 0,8 радиуса за стеной не слышен, а без стены — слышен.
func test_noise_behind_wall_is_muffled() -> void:
	var watcher := probe.watcher()
	var buddy := probe.buddy()
	var distance := MUFFLED_RADIUS * StealthProbe.INSIDE_RADIUS
	var open_noise := probe.point_at_ear_level(buddy, distance, 180.0)
	var open := await probe.emit_until(StealthProbe.NoiseKind.LANDING, open_noise, MUFFLED_RADIUS, MUFFLED_INTERVAL,
		func() -> bool: return probe.heard(buddy), QUIET_SECONDS)
	assert_true(open >= 0.0, "без стены шум на 0,8 радиуса слышен")

	await probe.add_wall(probe.point_from(watcher, distance * 0.5, 180.0), WALL_SIZE)
	var walled_noise := probe.point_at_ear_level(watcher, distance, 180.0)
	var walled := await probe.emit_until(StealthProbe.NoiseKind.LANDING, walled_noise, MUFFLED_RADIUS, MUFFLED_INTERVAL,
		func() -> bool: return probe.heard(watcher), QUIET_SECONDS)
	assert_eq(walled, -1.0, "за стеной шум на 0,8 радиуса не слышен")


# --- Союзники и тела -------------------------------------------------------------------------------

func test_shout_alerts_buddy() -> void:
	var watcher := probe.watcher()
	var buddy := probe.buddy()
	probe.place_near(watcher, NEAR_DISTANCE, 0.0)
	assert_true(await probe.time_to(watcher, StealthProbe.Awareness.ALERTED, MAX_WAIT) >= 0.0, "Watcher поднял тревогу")
	var shouted := await probe.wait_until(func() -> bool: return probe.guard_shouted_at(watcher).size() > 0, 1.0)
	assert_true(shouted >= 0.0, "Watcher крикнул")
	if shouted < 0.0:
		return
	var shout_frame := probe.guard_shouted_at(watcher)[0]
	var reacts := await probe.time_to_heard(buddy, MAX_WAIT, shout_frame)
	_check_fast("shout_buddy_reacts", reacts)
	assert_eq(probe.awareness(buddy), StealthProbe.Awareness.SEARCHING, "Buddy обыскивает место")
	# Свой крик кричавший не слышит: тревога держится, второго крика нет.
	assert_true(await probe.stays(watcher, StealthProbe.Awareness.ALERTED, AFTER_SHOUT_SECONDS), "кричавший в тревоге")
	assert_eq(probe.guard_shouted_at(watcher).size(), 1, "кричавший не отреагировал на свой крик")


func test_body_found() -> void:
	var watcher := probe.watcher()
	var buddy := probe.buddy()
	probe.face(buddy, probe.position_of(watcher))
	await probe.wait_seconds(0.5)
	assert_true(probe.is_calm(buddy), "Buddy спокоен до устранения")
	var start := probe.frame
	probe.take_down(watcher)
	var found := await probe.time_to_heard(buddy, MAX_WAIT, start)
	_check_fast("body_found", found)
	assert_eq(probe.awareness(buddy), StealthProbe.Awareness.SEARCHING, "нашёл тело — обыск")


# --- Правила директора -----------------------------------------------------------------------------

func test_body_ignored_in_chase() -> void:
	var watcher := probe.watcher()
	var buddy := probe.buddy()
	probe.face(buddy, probe.position_of(watcher))
	probe.hold(buddy)
	probe.hold(watcher)
	probe.place_near(buddy, CHASE_DISTANCE, 0.0)
	assert_true(await probe.time_to(buddy, StealthProbe.Awareness.ALERTED, MAX_WAIT) >= 0.0, "Buddy видит игрока: тревога")
	await probe.wait_seconds(CHASE_BEFORE_BODY)
	assert_eq(probe.guard_shouted_at(buddy).size(), 1, "один крик при тревоге")

	var body_frame := probe.frame
	probe.take_down(watcher)
	await probe.wait_seconds(CHASE_WITH_BODY)
	assert_eq(probe.awareness(buddy), StealthProbe.Awareness.ALERTED, "Buddy всё ещё в погоне")
	assert_eq(probe.guard_shouted_at(buddy, body_frame).size(), 0, "в погоне тело в поле зрения не замечено")

	# Игрок исчез: тревога → обыск, и только теперь тело замечено (крик).
	var lost_frame := probe.frame
	probe.park()
	var found := await probe.wait_until(
		func() -> bool: return probe.guard_shouted_at(buddy, lost_frame).size() > 0, MAX_WAIT, lost_frame
	)
	_check_time("chase_body_found_after_loss", found, CHASE_BODY_FOUND_AFTER_LOSS)
	assert_eq(probe.awareness(buddy), StealthProbe.Awareness.SEARCHING, "после погони — обыск")


func test_body_counted_once() -> void:
	var watcher := probe.watcher()
	var buddy := probe.buddy()
	probe.face(buddy, probe.position_of(watcher))
	probe.hold(buddy)
	await probe.wait_seconds(0.5)
	var start := probe.frame
	probe.take_down(watcher)
	var first := await probe.wait_until(
		func() -> bool: return probe.guard_shouted_at(buddy, start).size() > 0, MAX_WAIT, start
	)
	_check_fast("body_once_first_shout", first)
	await probe.wait_seconds(BODY_WATCH_SECONDS)
	assert_eq(probe.guard_shouted_at(buddy, start).size(), 1, "тело подняло тревогу один раз")
	assert_eq(probe.awareness(buddy), StealthProbe.Awareness.SEARCHING, "всё ещё обыск (тело в поле зрения)")


## Мажорный шум доводит до обыска, минорный — только настораживает.
func test_loud_noise_behind_major_searches_minor_only_suspects() -> void:
	var major := await _loud_noise_to_search(probe.watcher(), StealthProbe.NoiseKind.TAKEDOWN)
	_check_time("loud_major_to_search", major, LOUD_TO_SEARCH)
	var minor := await _loud_noise_to_search(probe.buddy(), StealthProbe.NoiseKind.FOOTSTEP)
	assert_eq(minor, -1.0, "минорный шум до обыска не доводит")
	assert_eq(probe.awareness(probe.buddy()), StealthProbe.Awareness.SUSPICIOUS, "минорный — только настороже")


func test_source_does_not_hear_itself() -> void:
	var watcher := probe.watcher()
	var buddy := probe.buddy()
	var start := probe.frame
	probe.shout(watcher, probe.point_from(watcher, SHOUT_POINT_DISTANCE, 0.0))
	var reacts := await probe.time_to_heard(buddy, MAX_WAIT, start)
	_check_fast("own_shout_buddy_reacts", reacts)
	assert_true(await probe.stays_calm(watcher, QUIET_SECONDS), "кричавший свой крик не слышит")


# --- Сценарии ---------------------------------------------------------------------------------------

## Игрок неподвижно стоит (или сидит) в `distance` м от Watcher под углом `angle_deg` от взгляда.
## Возвращает [время до «настороже», время до «тревоги»], с (−1 — не дождался).
func _sight_times(distance: float, angle_deg: float, crouched: bool) -> Array[float]:
	var watcher := probe.watcher()
	if crouched:
		probe.crouch()
		await probe.wait_seconds(1.0)
		assert_true(probe.is_player_crouching(), "игрок присел")
	var start := probe.frame
	probe.place_near(watcher, distance, angle_deg)
	var expected_exposure := EXPOSURE_CROUCHED if crouched else EXPOSURE_STANDING
	assert_almost_eq(probe.player_exposure(), expected_exposure, 0.001, "заметность игрока")
	var suspicious := await probe.time_to_heard(watcher, MAX_WAIT, start)
	var alerted := await probe.time_to(watcher, StealthProbe.Awareness.ALERTED, MAX_WAIT, start)
	return [suspicious, alerted]


## Шаги игрока (ход или рывок) за спиной: на INSIDE_RADIUS радиуса слышны (Watcher), на
## OUTSIDE_RADIUS — нет (Buddy, свежий слушатель).
func _footsteps_case(label: String, run: bool, expected_radius: float, expected_interval: float,
		expected_inside: float) -> void:
	var step := await probe.measure_footsteps(run)
	var radius: float = step["radius"]
	var interval: float = step["interval"]
	# Радиус — настройка, не поведение: сверяется, чтобы доли радиуса ниже значили написанное.
	assert_almost_eq(radius, expected_radius, 0.001, "радиус шага (%s), настройка" % label)
	_check_time(label + "_step_interval", interval, expected_interval)
	if radius <= 0.0 or interval <= 0.0:
		return

	var watcher := probe.watcher()
	var inside := probe.point_at_ear_distance(watcher, radius * StealthProbe.INSIDE_RADIUS,
		StealthProbe.STEP_NOISE_HEIGHT, 180.0)
	var heard := await probe.emit_until(StealthProbe.NoiseKind.FOOTSTEP, inside, radius, interval,
		func() -> bool: return probe.heard(watcher), MAX_WAIT)
	_check_time(label + "_inside_heard", heard, expected_inside)

	var buddy := probe.buddy()
	var outside := probe.point_at_ear_distance(buddy, radius * StealthProbe.OUTSIDE_RADIUS,
		StealthProbe.STEP_NOISE_HEIGHT, 180.0)
	var missed := await probe.emit_until(StealthProbe.NoiseKind.FOOTSTEP, outside, radius, interval,
		func() -> bool: return probe.heard(buddy), QUIET_SECONDS)
	assert_eq(missed, -1.0, "на %.1f радиуса шагов не слышно (%s)" % [StealthProbe.OUTSIDE_RADIUS, label])


## Громкий шум `kind` вплотную за спиной охранника каждые LOUD_INTERVAL с: время до обыска, с, или −1.
func _loud_noise_to_search(guard: Guard, kind: StealthProbe.NoiseKind) -> float:
	var at := probe.point_at_ear_level(guard, LOUD_DISTANCE, 180.0)
	return await probe.emit_until(kind, at, LOUD_RADIUS, LOUD_INTERVAL,
		func() -> bool: return probe.awareness(guard) == StealthProbe.Awareness.SEARCHING, LOUD_MAX_WAIT)


func _check_time(name: String, measured: float, expected: float) -> void:
	_record(name, measured)
	assert_true(measured >= 0.0, "%s: событие случилось" % name)
	assert_almost_eq(measured, expected, TIME_TOLERANCE, "%s, с" % name)


## Почти мгновенная реакция: случилась и быстрее FAST_REACTION.
func _check_fast(name: String, measured: float) -> void:
	_record(name, measured)
	assert_true(measured >= 0.0, "%s: событие случилось" % name)
	assert_lt(measured, FAST_REACTION, "%s: быстрее %.1f с" % [name, FAST_REACTION])


func _record(name: String, value: float) -> void:
	if OS.get_environment("STEALTH_BASELINE_CALIBRATE") == "1":
		print("CALIBRATE ", name, " ", value)
