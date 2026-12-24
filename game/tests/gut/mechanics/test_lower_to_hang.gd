extends GutTest
## Спуск с края в вис на полигоне: западный край плоской крыши дома (x = 0, 10,5 м),
## под ним — глухая стена. Присед + назад спиной к краю — вис; зажатый присед вис не отпускает;
## вперёд — обратно на крышу. Охрана видит висящего героя геометрией края: точки восприятия ниже
## края, голову видно только вблизи края. Надпись обучения — при первом приседе у края.
##
## Тест зависит от геометрии `test_house` полигона: западный край крыши x = `EDGE_X`, высота
## `ROOF_Y`, глухая стена под краем у z = `EDGE_Z`, охранник `GUARD`. Полигон ведёт дальше
## если крышу сдвинут или изменят стену у края, обновите эти константы.

const LEDGE_DROP_PATH := "abilities.ledge.hang_drop"
const LOWER_TIME_PATH := "abilities.ledge.lower_to_hang_time"
const BODY_RADIUS_PATH := "player.body.radius"
const SKIN_PATH := "abilities.ledge.surface_skin"
## Крыша дома и её западный край.
const ROOF_Y := 10.5
const EDGE_X := 0.0
const EDGE_Z := -25.0
## Герой на крыше в этом расстоянии от края, спиной к нему; дальний — вне досягаемости спуска.
const START_GAP := 0.3
const FAR_GAP := 3.0
## Охранника на крышу ставит сам тест: в 1,5 м от края голову видно, в 3 м — нет (край закрывает).
## Патруля на крыше в данных полигона нет.
const GUARD_NEAR_GAP := 1.5
const GUARD_FAR_GAP := 3.0
const GUARD := "house_patrol"
## Взгляд вдоль +X (от края) и −X (к краю): поворот по Y.
const YAW_EAST := -PI / 2.0
const YAW_WEST := PI / 2.0
## Допуск положения тела, м (прилипание к полу и зазоры движка).
const POSITION_TOLERANCE := 0.05
## Кадры: тело встаёт на место; запас к длительности спуска; ожидание подъёма; охранник успевает
## обновить зрение (12 Гц — пять обновлений в секунду с запасом); предел ожидания надписи.
const SETTLE_FRAMES := 3
const LOWER_SLACK_FRAMES := 10
const CLIMB_FRAMES := 120
const SIGHT_WAIT_FRAMES := 60
const HINT_WAIT_FRAMES := 60
const SEEN_SECONDS_PATH := "player.hints.seen_seconds"

var session: MissionSession


func after_each() -> void:
	session = null
	await SceneHelpers.teardown(get_tree())


## Герой на крыше в `gap` м от края, спиной к нему; стоит без ввода.
func _stand_at_edge(gap: float) -> Player:
	var player := session.context.player
	MechanicsRig.drive(session, Callable())
	player.place_at(Vector3(EDGE_X + gap, ROOF_Y, EDGE_Z))
	player.rotation.y = YAW_EAST
	await SceneHelpers.frames(get_tree(), SETTLE_FRAMES)
	return player


## Присед + назад до виса (присед зажат и дальше). Итог — повис ли.
func _lower(player: Player) -> bool:
	var frame: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.crouch = true
		input.move = Vector2(0.0, 1.0) if frame[0] == 0 else Vector2.ZERO
		frame[0] += 1
	)
	var limit := ceili(MechanicsRig.tuning(session, LOWER_TIME_PATH) * Engine.physics_ticks_per_second) + LOWER_SLACK_FRAMES
	return await SceneHelpers.wait_for(get_tree(), func() -> bool: return player.mode() == WorldHost.PLAYER_HANG, limit)


## Из виса — вперёд (W), присед зажат или нет. Итог — снова на полу.
func _climb(player: Player, crouch: bool) -> bool:
	var presses: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.crouch = crouch
		input.forward_pressed = presses[0] == 0
		presses[0] += 1
	)
	return await SceneHelpers.wait_for(get_tree(),
		func() -> bool: return player.mode() == WorldHost.PLAYER_GROUND and player.is_on_floor(), CLIMB_FRAMES)


func test_lower_from_roof_edge_and_climb_back() -> void:
	session = await MechanicsRig.boot(get_tree())
	var player := await _stand_at_edge(START_GAP)
	assert_true(await _lower(player), "Ctrl + S спиной к краю — вис")
	var hang_x := EDGE_X - MechanicsRig.tuning(session, BODY_RADIUS_PATH) - MechanicsRig.tuning(session, SKIN_PATH)
	var hang_y := ROOF_Y - MechanicsRig.tuning(session, LEDGE_DROP_PATH)
	assert_almost_eq(player.global_position.y, hang_y, POSITION_TOLERANCE, "ступни в висе ниже края на hang_drop")
	assert_almost_eq(player.global_position.x, hang_x, POSITION_TOLERANCE, "тело у стены, под краем")
	assert_false(player.is_crouching(), "в висе тело вытянуто")
	await SceneHelpers.frames(get_tree(), Engine.physics_ticks_per_second)
	assert_eq(player.mode(), WorldHost.PLAYER_HANG, "зажатый Ctrl вис не срывает")
	var back_on_roof := await _climb(player, false)
	MechanicsRig.drive(session, Callable())
	assert_true(back_on_roof, "W — подтянулся")
	assert_almost_eq(player.global_position.y, ROOF_Y, POSITION_TOLERANCE, "снова на крыше")
	assert_gt(player.global_position.x, EDGE_X, "на крыше, а не над улицей")


## Охранник на крыше в `gap` м от края лицом к висящему герою. Итог — увидел ли за `SIGHT_WAIT_FRAMES`.
func _guard_sees_hanging_player(gap: float) -> bool:
	session = await MechanicsRig.boot(get_tree())
	var player := await _stand_at_edge(START_GAP)
	assert_true(await _lower(player), "вис")
	var guard := MechanicsRig.guard(session, GUARD)
	guard.set_physics_process(false)
	guard.global_position = Vector3(EDGE_X + gap, ROOF_Y, EDGE_Z)
	guard.rotation.y = YAW_WEST
	var world := session.context.world
	var seen := await SceneHelpers.wait_for(get_tree(), func() -> bool:
		return bool(world.agent_snapshot(guard.agent_index()).get("sees_intruder", false)), SIGHT_WAIT_FRAMES)
	assert_eq(player.mode(), WorldHost.PLAYER_HANG, "всё время в висе")
	return seen


func test_edge_guard_sees_hanging_head() -> void:
	assert_true(await _guard_sees_hanging_player(GUARD_NEAR_GAP), "охранник у края видит голову")


func test_roof_guard_misses_hanging_player() -> void:
	assert_false(await _guard_sees_hanging_player(GUARD_FAR_GAP), "в 3 м от края край закрывает героя")


## Ввод: присед зажат (или ничего).
func _hold_crouch(crouch: bool) -> void:
	if crouch:
		MechanicsRig.drive(session, func(input: PlayerInput) -> void: input.crouch = true)
	else:
		MechanicsRig.drive(session, Callable())


## Ждёт, пока последней подсказкой станет `key`. Итог — дождался ли.
func _wait_prompt(prompts: Array[StringName], key: StringName) -> bool:
	return await SceneHelpers.wait_for(get_tree(),
		func() -> bool: return not prompts.is_empty() and prompts.back() == key, HINT_WAIT_FRAMES)


## Присед и ожидание стойки; ещё кадр — подсказка этого кадра уже ушла.
func _crouch_and_settle(player: Player) -> void:
	_hold_crouch(true)
	await SceneHelpers.wait_for(get_tree(), player.is_crouching, HINT_WAIT_FRAMES)
	await get_tree().physics_frame


## Надпись спуска в вис: только у края, снимается с условием, одна за миссию — и после виса с
## подъёмом в приседе обратно к краю тоже.
func test_lower_hint_shows_once_when_crouching_at_edge() -> void:
	session = await MechanicsRig.boot(get_tree())
	var player := await _stand_at_edge(FAR_GAP)
	var prompts: Array[StringName] = []
	session.context.prompt_changed.connect(func(key: StringName, _dimmed: bool) -> void: prompts.append(key))
	var shown := func() -> int: return prompts.count(Player.LOWER_HINT)
	await _crouch_and_settle(player)
	assert_eq(shown.call(), 0, "вдали от края надписи нет")

	await _stand_at_edge(START_GAP)
	_hold_crouch(true)
	assert_true(await _wait_prompt(prompts, Player.LOWER_HINT), "присел у края — надпись")
	await SceneHelpers.frames(get_tree(), _seen_frames())
	assert_eq(prompts.back(), Player.LOWER_HINT, "надпись держится, пока герой в приседе у края")
	assert_eq(player.mode(), WorldHost.PLAYER_GROUND, "без «назад» спуска нет")
	_hold_crouch(false)
	assert_true(await _wait_prompt(prompts, &""), "встал — надпись снята")

	await _crouch_and_settle(player)
	assert_true(await _lower(player), "вис")
	assert_true(await _climb(player, true), "подтянулся в приседе")
	await SceneHelpers.wait_for(get_tree(), player.is_crouching, HINT_WAIT_FRAMES)
	await get_tree().physics_frame
	_hold_crouch(false)
	assert_eq(shown.call(), 1, "второй раз за миссию надписи нет")


## Надпись, мелькнувшая короче `player.hints.seen_seconds`, не считается увиденной и покажется снова.
func test_flashed_lower_hint_shows_again() -> void:
	session = await MechanicsRig.boot(get_tree())
	var player := await _stand_at_edge(START_GAP)
	var prompts: Array[StringName] = []
	session.context.prompt_changed.connect(func(key: StringName, _dimmed: bool) -> void: prompts.append(key))
	var shown := func() -> int: return prompts.count(Player.LOWER_HINT)
	_hold_crouch(true)
	assert_true(await _wait_prompt(prompts, Player.LOWER_HINT), "надпись")
	_hold_crouch(false)
	assert_true(await _wait_prompt(prompts, &""), "мелькнула и снята")
	_hold_crouch(true)
	assert_true(await _wait_prompt(prompts, Player.LOWER_HINT), "мелькнувшая надпись — снова")
	await SceneHelpers.frames(get_tree(), _seen_frames())
	_hold_crouch(false)
	assert_true(await _wait_prompt(prompts, &""), "увидел и встал")
	await _crouch_and_settle(player)
	_hold_crouch(false)
	assert_eq(shown.call(), 2, "увиденная надпись больше не показывается")


## Кадров на экране, после которых надпись считается увиденной, с запасом в кадр.
func _seen_frames() -> int:
	return ceili(MechanicsRig.tuning(session, SEEN_SECONDS_PATH) * Engine.physics_ticks_per_second) + 1
