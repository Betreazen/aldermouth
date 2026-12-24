extends SceneTree
## Тесты уровня «Солёная гавань»: грузят play_harbor.tscn без окна и проверяют, что уровень
## собран честно: охрана на месте и ходит, у патрулей есть навигация, каждый заявленный маршрут
## проходим по правилам перемещения (рывок, забирание, лаз), игрок стоит на полу, миссия проходится
## и за 600 кадров в журнал не попадает ни одной ошибки или предупреждения.
##
## Запуск: godot --headless --path game -s res://tests/harbor_level_tests.gd [-- --variant=N]
## Без аргумента набор прогоняется для каждого варианта оформления (ArtVariantSwitcher уровня),
## с --variant=N — только для варианта N (счёт с 0).
## Код возврата 0 — все тесты прошли, 1 — есть падения.
## Маршруты описаны; числа ниже — те же точки.

const SCENE := "res://levels/harbor_district/play_harbor.tscn"
## Высота глаз стоя (путь настройки — константой, его проверяет test_config_paths.gd).
const STAND_EYE_HEIGHT_PATH := "player.body.stand_eye_height"
const SETTLE_FRAMES := 5
const QUIET_FRAMES := 600
const GUARD_COUNT := 8
## Допуски: высота ступней после перемещения и конец пути навигации у цели.
const HEIGHT_TOLERANCE := 0.08
const PATH_END_TOLERANCE := 0.8
## Две точки на Таможенной улице: путь между ними есть, когда навигация готова.
const NAV_PROBE: Array[Vector3] = [Vector3(1.5, 0, 20), Vector3(1.5, 0, -10)]

## Линия взгляда О4 «цель видна со старта» (проверка 8).
## Когда гавань переедет в данные, шаг выборки и высота головы станут полями записи
## routes.toml [[sightlines]], а порог доли и число частей пути — коридором в metrics.toml уровня.
const SIGHTLINE_TARGET := "Harbourmaster"
## Шаг выборки точек вдоль пути цели, м.
const SIGHTLINE_SAMPLE_STEP := 1.0
## Голова цели над полом её маршрута, м.
const SIGHTLINE_HEAD_HEIGHT := 1.7
## Голова должна быть видна не меньше чем из этой доли точек.
const SIGHTLINE_MIN_VISIBLE_FRACTION := 0.5
## Путь по длине делится на столько частей; в каждой нужна хотя бы одна видимая точка.
const SIGHTLINE_SEGMENTS := 3

## Шаг маршрута: [вид, точка ступней, второй аргумент, ожидаемая высота ступней].
## walk  — путь по навмеши от точки до второй точки (земля, пандусы, крыши);
## fits  — тело стоя помещается и стоит на полу (узкие стены, спрыгивание);
## mantle — забирание вперёд (второй аргумент — направление взгляда);
## blink — рывок из точки в прицел (второй аргумент — точка прицела), исход «встать»;
## blink_hang — рывок, исход «вис» на краю, откуда игрок поднимается на верх уступа (ожидаемая высота —
##   верх уступа).: рывок поднимает ступни не выше blink.max_rise (5 м) над стартом, поэтому на крыши
##   выше 5 м с земли он больше не ставит, а вешает на край; маршрут проходит так же, через подъём из виса;
## crawl — в точке помещается только присевшее тело.
const ROUTES := {
	"ground_servants_gate": [
		["walk", Vector3(-4, 0, 45), Vector3(1.5, 0, 20), 0.0],
		["walk", Vector3(1.5, 0, 20), Vector3(20, 0, -21), 0.0],
		["walk", Vector3(20, 0, -21), Vector3(28.5, 0, -32.5), 0.0],
		["walk", Vector3(28.5, 0, -32.5), Vector3(22, 0, -32.5), 0.0],
		["walk", Vector3(22, 0, -32.5), Vector3(11.5, 0, -29), 0.0],
		["walk", Vector3(11.5, 0, -29), Vector3(4, 4.5, -46.6), 4.5],
	],
	"east_roofs": [
		["walk", Vector3(-4, 0, 45), Vector3(15, 0, 32.5), 0.0],
		["blink_hang", Vector3(15, 0, 32.5), Vector3(15, 5.3, 30), 6.0],  # подъём 6 м > 5 м — через вис
		["blink", Vector3(17, 6, 16.6), Vector3(17, 8.3, 8), 9.0],
		["walk", Vector3(17, 9, 7), Vector3(20, 9, -16), 9.0],
		["blink", Vector3(20, 9, -16.6), Vector3(20, 4.5, -24.5), 4.5],
		["fits", Vector3(25.5, 4.5, -24.5), Vector3.ZERO, 4.5],
		["fits", Vector3(25.5, 4.5, -32.5), Vector3.ZERO, 4.5],
		["fits", Vector3(25.5, 4.5, -44), Vector3.ZERO, 4.5],
		["mantle", Vector3(25.5, 4.5, -52), Vector3.LEFT, 6.0],
		["blink", Vector3(16.6, 6, -50), Vector3(13, 9.8, -50), 10.5],
		["fits", Vector3(0, 10.5, -48.6), Vector3.ZERO, 10.5],
		["fits", Vector3(0, 7.5, -47.2), Vector3.ZERO, 7.5],
		["fits", Vector3(0, 4.5, -45.2), Vector3.ZERO, 4.5],
	],
	"crane_gantry": [
		["walk", Vector3(1.5, 0, 12), Vector3(22.2, 0, 15.2), 0.0],
		["mantle", Vector3(21.9, 0, 15.2), Vector3.LEFT, 1.2],
		["mantle", Vector3(20.75, 1.2, 14.9), Vector3.FORWARD, 2.4],
		["mantle", Vector3(20.75, 2.4, 13.4), Vector3.FORWARD, 3.5],
		["blink_hang", Vector3(17, 3.5, 12), Vector3(17, 8.4, 8), 9.0],  # подъём 5,5 м > 5 м — через вис
	],
	"canal_sluice": [
		["fits", Vector3(-7, -3, 42), Vector3.ZERO, -3.0],
		["walk", Vector3(-7, -3, 42), Vector3(-31, -3, 22), -3.0],
		["walk", Vector3(-31, -3, 22), Vector3(-31, -3, -34.5), -3.0],
		["crawl", Vector3(-26.5, -3, -34.5), Vector3.ZERO, -3.0],
		["fits", Vector3(-22, -3, -33), Vector3.ZERO, -3.0],
		["mantle", Vector3(-19.2, -3, -31.25), Vector3.RIGHT, -1.5],
		["mantle", Vector3(-17.4, -1.5, -31.25), Vector3.RIGHT, 0.0],
		["walk", Vector3(-16, 0, -31), Vector3(-12.6, 0, -46.25), 0.0],
		["mantle", Vector3(-12.4, 0, -46.25), Vector3.RIGHT, 1.2],
		["mantle", Vector3(-10.9, 1.2, -46.25), Vector3.RIGHT, 2.6],
		["mantle", Vector3(-9.4, 2.6, -46.25), Vector3.RIGHT, 4.5],
	],
	"canal_climb_out": [
		["mantle", Vector3(-29.2, -3, -5.25), Vector3.RIGHT, -1.5],
		["mantle", Vector3(-27.4, -1.5, -5.25), Vector3.RIGHT, 0.0],
		["walk", Vector3(-16, -3, 37.25), Vector3(-7, 0, 37.25), 0.0],
	],
	"west_roofs": [
		["walk", Vector3(-4, 0, 45), Vector3(-15, 0, 32.5), 0.0],
		["blink_hang", Vector3(-15, 0, 32.5), Vector3(-15, 5.3, 30), 6.0],  # подъём 6 м > 5 м — через вис
		["blink", Vector3(-15, 6, 16.6), Vector3(-15, 8.3, 12), 9.0],
		["blink", Vector3(-15, 9, -3.6), Vector3(-15, 6, -11), 6.0],
		["blink", Vector3(-14, 6, -13.6), Vector3(-14, 3, -18.5), 3.0],
		["blink", Vector3(-14, 3, -19.6), Vector3(-14, 4.2, -24), 4.5],
		["fits", Vector3(-26.5, 4.5, -26), Vector3.ZERO, 4.5],
		["fits", Vector3(-26.5, 4.5, -28.8), Vector3.ZERO, 4.5],
		["fits", Vector3(-24, 4.0, -31), Vector3.ZERO, 4.0],
		["fits", Vector3(-13.6, 0, -37.5), Vector3.ZERO, 0.0],
	],
	"loud_front_gate": [
		["walk", Vector3(-4, 0, 45), Vector3(0, 0, -22), 0.0],
		["walk", Vector3(0, 0, -22), Vector3(0, 0, -28), 0.0],
		["walk", Vector3(0, 0, -28), Vector3(11.5, 4.5, -46), 4.5],
	],
}

var _failures: Array[String] = []
var _passed: int = 0
var _test_name: String = ""
var _test_failed: bool = false
var _log := HarborLogCounter.new()
## Какой вариант оформления включать при загрузке; -1 — оставить вариант по умолчанию.
var _variant: int = -1
var _variant_name: String = ""


## Считает ошибки и предупреждения движка и скриптов, пока идут тесты.
class HarborLogCounter extends Logger:
	var errors: PackedStringArray = []
	var _mutex := Mutex.new()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String,
			_editor_notify: bool, error_type: int, _script_backtraces: Array[ScriptBacktrace]) -> void:
		var kind := "WARNING" if error_type == Logger.ERROR_TYPE_WARNING else "ERROR"
		_mutex.lock()
		errors.append("%s: %s %s (%s:%d %s)" % [kind, code, rationale, file, line, function])
		_mutex.unlock()

	func _log_message(_message: String, _error: bool) -> void:
		pass

	func take() -> PackedStringArray:
		_mutex.lock()
		var result := errors.duplicate()
		errors.clear()
		_mutex.unlock()
		return result


func _initialize() -> void:
	OS.add_logger(_log)
	_run_all.call_deferred()


func _run_all() -> void:
	var variants := _requested_variants()
	for variant in variants:
		_variant = variant
		_variant_name = ""
		print("\n== вариант оформления %d" % variant)
		await _run_suite()
	OS.remove_logger(_log)
	print("\n%d passed, %d failed (вариантов: %d)" % [_passed, _failures.size(), variants.size()])
	for failure in _failures:
		print("  - ", failure)
	quit(1 if not _failures.is_empty() else 0)


## Варианты из аргумента --variant=N или все варианты уровня.
func _requested_variants() -> Array[int]:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--variant="):
			return [int(arg.trim_prefix("--variant="))]
	var level := ((load(SCENE) as PackedScene).instantiate() as Main)
	var count := 1
	var level_scene := level.level_scene.instantiate()
	var switcher := level_scene.get_node_or_null(^"ArtVariants") as ArtVariantSwitcher
	if switcher != null:
		count = switcher.variants.size()
	level_scene.free()
	level.free()
	var result: Array[int] = []
	for i in count:
		result.append(i)
	return result


func _run_suite() -> void:
	var tests: Array[Callable] = [
		test_level_boots_with_all_guards,
		test_player_spawn_stands_on_floor,
		test_target_visible_from_spawn,
		test_patrol_routes_have_navigation,
		test_guards_walk_their_routes,
		test_declared_routes_are_traversable,
		test_guard_visual_is_animated_and_falls,
		test_mission_by_takedown_and_extraction,
		test_quiet_run_has_no_errors,
	]
	for test in tests:
		_test_name = test.get_method()
		_test_failed = false
		var completed: Variant = await test.call()
		if completed != true:
			_check(false, "тест прервался ошибкой выполнения")
		await _teardown()
		if _test_failed:
			print("  FAIL ", _test_name)
		else:
			_passed += 1
			print("  ok   ", _test_name)


# --- Тесты ---------------------------------------------------------------------------------------

func test_level_boots_with_all_guards() -> bool:
	var main := await _boot()
	_check(main.level.name == &"HarborDistrict", "загружен уровень гавани, а не %s" % main.level.name)
	_check(main.context.guards.size() == GUARD_COUNT, "на уровне %d персонажей, найдено %d" % [GUARD_COUNT, main.context.guards.size()])
	_check(main.context.stealth.sensor_count() == GUARD_COUNT, "все датчики зарегистрированы: %d" % main.context.stealth.sensor_count())
	var targets := main.context.guards.filter(func(g: Guard) -> bool: return g.is_mission_target)
	_check(targets.size() == 1, "ровно одна цель миссии")
	return true


func test_player_spawn_stands_on_floor() -> bool:
	var main := await _boot()
	var spawn := main.level.player_spawn.global_position
	var floor_y := _floor_below(main, spawn)
	_check(absf(floor_y - spawn.y) < HEIGHT_TOLERANCE, "точка появления на полу: пол %.2f, точка %.2f" % [floor_y, spawn.y])
	var player := main.context.player
	_check(main.context.traversal.body_fits(player, spawn, false, player.exclusions()), "тело игрока помещается в точке появления")
	await _frames(30)
	_check(player.is_on_floor(), "через полсекунды игрок стоит на полу")
	_check(player.global_position.distance_to(spawn) < 0.3, "игрок не провалился и не съехал: %s" % player.global_position)
	return true


## «Цель видна со старта» (О4): от глаз игрока в точке появления до головы цели в точках вдоль
## её открытого пути (_forward_path, каждые SIGHTLINE_SAMPLE_STEP м) пускается луч по геометрии
## уровня. Голова должна быть видна не меньше чем из SIGHTLINE_MIN_VISIBLE_FRACTION точек и хотя бы
## из одной точки в каждой из SIGHTLINE_SEGMENTS равных по длине частей пути.
func test_target_visible_from_spawn() -> bool:
	var main := await _boot()
	var eye := main.level.player_spawn.global_position + Vector3(0, _stand_eye_height(main), 0)
	var target := _guard(main, SIGHTLINE_TARGET)
	var route := PackedVector3Array()
	for point in target.patrol_route.points():
		route.append(point.global_position)
	var samples := _sample_path(_forward_path(route), SIGHTLINE_SAMPLE_STEP)
	_check(samples.size() >= SIGHTLINE_SEGMENTS, "у %s путь не короче %d точек выборки, есть %d"
			% [SIGHTLINE_TARGET, SIGHTLINE_SEGMENTS, samples.size()])
	if samples.size() < SIGHTLINE_SEGMENTS:
		return true
	var space := main.context.player.get_world_3d().direct_space_state
	var seen := 0
	var seen_by_segment: Array[int] = []
	seen_by_segment.resize(SIGHTLINE_SEGMENTS)
	seen_by_segment.fill(0)
	for i in samples.size():
		var head := samples[i] + Vector3(0, SIGHTLINE_HEAD_HEIGHT, 0)
		var query := PhysicsRayQueryParameters3D.create(eye, head, PhysicsLayers.WORLD)
		if space.intersect_ray(query).is_empty():
			seen += 1
			# Точки идут через равный шаг, поэтому доля пути до точки — i / (n − 1); последняя точка
			# лежит на границе и уходит в последнюю часть.
			var part := int(float(i) * SIGHTLINE_SEGMENTS / (samples.size() - 1))
			seen_by_segment[mini(part, SIGHTLINE_SEGMENTS - 1)] += 1
	var fraction := float(seen) / samples.size()
	print("    [%s] О4: голова цели видна из %d из %d точек (%.0f %%), по частям пути: %s"
			% [_variant_name, seen, samples.size(), fraction * 100.0, seen_by_segment])
	_check(fraction >= SIGHTLINE_MIN_VISIBLE_FRACTION, "голова цели видна из %.0f %% точек пути, нужно не меньше %.0f %%"
			% [fraction * 100.0, SIGHTLINE_MIN_VISIBLE_FRACTION * 100.0])
	for part in SIGHTLINE_SEGMENTS:
		_check(seen_by_segment[part] > 0, "в части %d из %d пути цели голова не видна ни из одной точки"
				% [part + 1, SIGHTLINE_SEGMENTS])
	return true


func test_patrol_routes_have_navigation() -> bool:
	var main := await _boot()
	for guard in main.context.guards:
		var points := guard.patrol_route.points()
		_check(points.size() >= 2, "у %s в маршруте хотя бы две точки" % guard.name)
		for i in points.size():
			var from := points[i].global_position
			var to := points[(i + 1) % points.size()].global_position
			_check(_has_path(guard, from, to), "у %s есть путь %s → %s" % [guard.name, from, to])
	return true


func test_guards_walk_their_routes() -> bool:
	var main := await _boot()
	var starts := {}
	for guard in main.context.guards:
		starts[guard.name] = guard.global_position
	await _frames(60 * 8)
	for guard in main.context.guards:
		if guard.name == &"GateSentry" or guard.name == &"Harbourmaster":
			continue  # стоят по 6 с в начальной точке
		var moved := guard.global_position.distance_to(starts[guard.name] as Vector3)
		_check(moved > 1.0, "%s пошёл по маршруту (сдвиг %.1f м)" % [guard.name, moved])
	return true


func test_declared_routes_are_traversable() -> bool:
	var main := await _boot()
	for route_name: String in ROUTES:
		var steps: Array = ROUTES[route_name]
		for i in steps.size():
			var step: Array = steps[i]
			var verdict := _check_step(main, step)
			_check(verdict.is_empty(), "%s, шаг %d (%s): %s" % [route_name, i, step[0], verdict])
	return true


func test_guard_visual_is_animated_and_falls() -> bool:
	var main := await _boot()
	var guard := _guard(main, "StreetPatrol")
	var visual := guard.get_node(^"Visual") as GuardVisual
	var skeleton := visual.skeleton
	var head_parts := skeleton.get_children().filter(func(n: Node) -> bool: return n.has_meta(&"head_part"))
	_check(head_parts.size() >= 3, "к костюму прикреплены голова, глаза и брови: %d" % head_parts.size())
	var head_mesh := (head_parts.filter(func(n: Node) -> bool: return String(n.name).begins_with("SuperHero"))[0] as MeshInstance3D).mesh
	var lowest := _lowest_used_vertex(head_mesh)
	_check(lowest > 1.2, "от тела осталась только голова с шеей: низ на %.2f м" % lowest)
	_check(visual.animation_tree.active, "AnimationTree включён")
	var hips := skeleton.find_bone("pelvis")
	var hips_before := skeleton.get_bone_pose_position(hips)
	await _frames(60)
	_check(skeleton.get_bone_pose_position(hips).distance_to(hips_before) > 0.001, "кости двигаются: анимация играет")

	var torso := guard.get_node(^"Visual/BodyTarget/Torso") as Node3D
	guard.receive_takedown()
	await _frames(60 * 3)
	var lying := torso.global_position.y - guard.global_position.y
	_check(lying < 0.6, "после устранения точка тела у земли: %.2f м" % lying)
	return true


func test_mission_by_takedown_and_extraction() -> bool:
	var main := await _boot()
	var mission: MissionDirector = main.get_node("%Mission")
	var target := _guard(main, "Harbourmaster")
	_check(mission.current_objective().title_key == &"HUD_OBJECTIVE_ELIMINATE_HARBOR", "задача миссии — из harbor_mission.tres")
	_place_player(main, target.global_position + target.global_basis.z * 1.2)
	await _frames(2)
	_check(target.can_be_taken_down_from(main.context.player.global_position), "цель можно устранить со спины")
	var player := main.context.player
	player.start_takedown(target, player.global_position, target.global_position - player.global_position)
	await _frames(SETTLE_FRAMES)
	_check(target.is_incapacitated(), "цель устранена")
	_check(mission.current_objective().kind == ObjectiveDefinition.Kind.REACH_EXTRACTION, "следующая задача — эвакуация")
	await _frames(60 * 2)
	_place_player(main, main.level.extraction_zone.global_position)
	var done := await _wait_for(func() -> bool: return mission.is_finished(), 60)
	_check(done, "у пирса миссия завершается")
	return true


func test_quiet_run_has_no_errors() -> bool:
	_log.take()
	var main := await _boot()
	await _frames(QUIET_FRAMES)
	_check(not main.get_node("%Mission").is_finished(), "игрок у пирса не пойман за %d кадров" % QUIET_FRAMES)
	for line in _log.take():
		_check(false, line)
	return true


# --- Шаги маршрутов ------------------------------------------------------------------------------

## Пустая строка — шаг проходим, иначе причина.
func _check_step(main: Main, step: Array) -> String:
	var kind: String = step[0]
	var feet: Vector3 = step[1]
	var arg: Vector3 = step[2]
	var expected: float = step[3]
	var player := main.context.player
	var traversal := main.context.traversal
	var skip := player.exclusions()
	match kind:
		"walk":
			var map := player.get_world_3d().navigation_map
			var path := NavigationServer3D.map_get_path(map, feet, arg, true)
			if path.size() < 2 or path[path.size() - 1].distance_to(arg) > PATH_END_TOLERANCE:
				return "нет пути по навмеши (конец %s)" % (path[path.size() - 1] if not path.is_empty() else Vector3.INF)
		"fits":
			if not traversal.body_fits(player, feet, false, skip):
				return "тело не помещается"
			var floor_y := _floor_below(main, feet)
			if absf(floor_y - expected) > HEIGHT_TOLERANCE:
				return "пол на %.2f, ждали %.2f" % [floor_y, expected]
		"crawl":
			if not traversal.body_fits(player, feet, true, skip):
				return "присевшее тело не пролезает"
			if traversal.body_fits(player, feet, false, skip):
				return "пролезает и стоя — это не лаз"
		"mantle":
			var ledge := traversal.find_mantle(player, feet, arg, 0.0, skip)
			if ledge == null:
				return "забраться некуда"
			if absf(ledge.top_feet.y - expected) > HEIGHT_TOLERANCE:
				return "верх на %.2f, ждали %.2f" % [ledge.top_feet.y, expected]
		"blink":
			var eye := feet + Vector3(0.0, _stand_eye_height(main), 0.0)
			var plan := traversal.plan_blink(player, feet, eye, (arg - eye).normalized(), skip)
			if plan == null:
				return "рывок невозможен"
			if plan.outcome != TraversalSolver.OUTCOME_STAND:
				return "исход %d вместо «встать»" % plan.outcome
			if absf(plan.feet.y - expected) > HEIGHT_TOLERANCE:
				return "встаёт на %.2f, ждали %.2f" % [plan.feet.y, expected]
		"blink_hang":
			var eye := feet + Vector3(0.0, _stand_eye_height(main), 0.0)
			var plan := traversal.plan_blink(player, feet, eye, (arg - eye).normalized(), skip)
			if plan == null:
				return "рывок невозможен"
			if plan.outcome != TraversalSolver.OUTCOME_HANG or plan.ledge == null:
				return "исход %d вместо «вис»" % plan.outcome
			if absf(plan.ledge.top_feet.y - expected) > HEIGHT_TOLERANCE:
				return "верх уступа на %.2f, ждали %.2f" % [plan.ledge.top_feet.y, expected]
		_:
			return "неизвестный шаг"
	return ""


## Нижняя точка среди вершин, на которые ссылаются треугольники (в покое, без анимации).
func _lowest_used_vertex(mesh: Mesh) -> float:
	var lowest := INF
	for surface in mesh.get_surface_count():
		var arrays := mesh.surface_get_arrays(surface)
		var vertices: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
		var indices: PackedInt32Array = arrays[Mesh.ARRAY_INDEX]
		for index in indices:
			lowest = minf(lowest, vertices[index].y)
	return lowest


func _has_path(guard: Guard, from: Vector3, to: Vector3) -> bool:
	var path := NavigationServer3D.map_get_path(guard.get_world_3d().navigation_map, from, to, true)
	return path.size() >= 2 and path[path.size() - 1].distance_to(to) <= PATH_END_TOLERANCE


## Открытый путь патруля для линии взгляда: от первой точки маршрута до последней.
## Охрана обходит маршрут по кругу (GuardBrain: route_index = (route_index + 1) % len). Если круг —
## ход «туда-обратно» (вторая половина повторяет первую в обратном порядке; маршрут из двух точек
## всегда такой), берётся только ход туда: обратный ход прошёл бы те же места и удвоил их вес.
func _forward_path(route: PackedVector3Array) -> PackedVector3Array:
	@warning_ignore("integer_division")
	var turn := route.size() / 2  # дальняя точка хода «туда-обратно»
	for j in range(1, route.size() - turn):
		if not route[turn + j].is_equal_approx(route[turn - j]):
			return route
	return route.slice(0, turn + 1)


## Точки через каждые step метров вдоль открытой ломаной, начиная с первой вершины. Последняя
## вершина попадает в выборку, если длина пути кратна шагу.
func _sample_path(path: PackedVector3Array, step: float) -> PackedVector3Array:
	const LENGTH_EPSILON := 0.001  # погрешность накопленной длины, м
	assert(step > LENGTH_EPSILON, "шаг выборки должен быть больше нуля")
	var samples := PackedVector3Array()
	if path.is_empty():
		return samples
	samples.append(path[0])
	var offset := step  # где на текущем отрезке лежит следующая точка выборки
	for i in range(1, path.size()):
		var from := path[i - 1]
		var length := from.distance_to(path[i])
		while offset <= length + LENGTH_EPSILON:
			samples.append(from.lerp(path[i], minf(offset / length, 1.0)))
			offset += step
		offset -= length
	return samples


func _floor_below(main: Main, feet: Vector3) -> float:
	var space := main.context.player.get_world_3d().direct_space_state
	var query := PhysicsRayQueryParameters3D.create(feet + Vector3.UP * 0.5, feet + Vector3.DOWN * 1.0, PhysicsLayers.WORLD)
	query.exclude = main.context.player.exclusions()
	var hit := space.intersect_ray(query)
	return (hit[&"position"] as Vector3).y if not hit.is_empty() else -INF


# --- Помощники -----------------------------------------------------------------------------------

func _boot() -> Main:
	var main := (load(SCENE) as PackedScene).instantiate() as Main
	root.add_child(main)
	await _frames(SETTLE_FRAMES)
	# Карта навигации синхронизируется асинхронно: ждём, пока по ней строится путь вдоль улицы.
	var map := main.level.get_world_3d().navigation_map
	await _wait_for(func() -> bool: return NavigationServer3D.map_get_path(map, NAV_PROBE[0], NAV_PROBE[1], true).size() >= 2, 180)
	var switcher := main.level.get_node_or_null(^"ArtVariants") as ArtVariantSwitcher
	if switcher != null and _variant >= 0 and switcher.current_index() != _variant:
		switcher.select(_variant)
		await _frames(SETTLE_FRAMES)
	if switcher != null:
		_variant_name = switcher.current_name()
	return main


func _teardown() -> void:
	for child in root.get_children():
		if child is Main:
			child.queue_free()
	await process_frame
	await process_frame


func _guard(main: Main, guard_name: String) -> Guard:
	return main.level.get_node("Actors/" + guard_name) as Guard


func _place_player(main: Main, feet: Vector3) -> void:
	var player := main.context.player
	player.global_position = feet
	player.velocity = Vector3.ZERO


func _frames(count: int) -> void:
	for i in count:
		await physics_frame


func _wait_for(condition: Callable, max_frames: int) -> bool:
	for i in max_frames:
		if condition.call():
			return true
		await physics_frame
	return bool(condition.call())


func _check(condition: bool, message: String) -> void:
	if condition:
		return
	_test_failed = true
	_failures.append("[%s] %s: %s" % [_variant_name, _test_name, message])


func _stand_eye_height(main: Main) -> float:
	return main.context.config.value(STAND_EYE_HEIGHT_PATH)
