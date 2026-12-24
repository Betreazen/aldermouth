extends GutTest
## Ступни модели охранника стоят на полу, а не под ним. Клипы Universal Animation Library задают таз
## абсолютной высотой своего манекена (таз в покое на 0,917 м), а у костюма таз в покое на 0,958 м:
## без поправки высоты дорожек (`Skeleton3D.motion_scale`, см. `GuardVisual.HIPS_BONE`) в покое носки
## уходили под пол на 4–5 см, подошва сапог — на 7 см.
##
## Мера — нижняя кость ступней (`foot_*`, `ball_*`, `ball_leaf_*`) против пола под телом, по кадрам
## окна: стоя обе ступни на полу ±2 см. Подошва меша ниже кости носка на 2,3 см (так в позе покоя
## самого ассета: подошва на −1,1 см), поэтому тест ловит именно утопание кости, а подошва после
## поправки — около −3 см. Ходьбу тест не проверяет: в шаге кончик носка уходит до −3,7 см (было
## −7,8) из-за разных пропорций стопы манекена и костюма; это уже не высота таза, а ретаргетинг стопы.

const POLYGON_POST := "yard_post"
const HARBOR_SCENE := "res://levels/harbor_district/harbor_district.tscn"
## Охранник гавани, расставленный в её сцене (файлы гавани не меняются, поправка — в `GuardVisual`).
const HARBOR_GUARD := "GateSentry"
const FOOT_BONES: Array[StringName] = [&"foot_l", &"ball_l", &"ball_leaf_l", &"foot_r", &"ball_r", &"ball_leaf_r"]
## Допуск «ступня на полу», м.
const FEET_TOLERANCE := 0.02
## Луч к полу: от тела вверх и вниз, м. Слой мира — 1 (маска тела охранника).
const FLOOR_PROBE_UP := 0.5
const FLOOR_PROBE_DOWN := 1.5
const WORLD_LAYER := 1
## Смешивание анимаций сходится (сглаживание скорости 10 1/с): кадров до замера.
const BLEND_SETTLE_FRAMES := 60
## Окно замера, физических кадров: целый цикл клипа Idle (2,5 с при 60 кадрах в секунду).
const SAMPLE_FRAMES := 150
## Ступени стенда: проступь шире капсулы (диаметр 0,7) — тело стоит на одной ступени, а не на рёбрах.
const STEP_COUNT := 3
const STEP_RISE := 0.25
const STEP_DEPTH := 1.2
## На какую ступень (с 1) ставится охранник; над ней — с запасом на падение.
const STEP_INDEX := 2
const DROP_HEIGHT := 0.3
const LAND_FRAMES := 60
const BODY_ON_FLOOR_TOLERANCE := 0.01

var session: MissionSession


func after_each() -> void:
	session = null
	await SceneHelpers.teardown(get_tree())


## Пост полигона стоит на ровном полу: обе ступни на полу.
func test_post_feet_on_polygon_floor() -> void:
	session = await MechanicsRig.boot(get_tree())
	var guard := MechanicsRig.guard(session, POLYGON_POST)
	await SceneHelpers.frames(get_tree(), BLEND_SETTLE_FRAMES)
	assert_true(guard.is_on_floor(), "пост на полу")
	_assert_feet_on_floor(await _gap_range(guard), "пост полигона")


## Охранник стоит на ступени лестницы: ступни на её проступи, а не в ней.
func test_feet_on_stair_step() -> void:
	session = await MechanicsRig.boot(get_tree())
	var origin := MechanicsRig.TEST_RIG_ORIGIN
	MechanicsRig.build_stairs(session, origin, STEP_COUNT, STEP_RISE, STEP_DEPTH)
	var step_top := Vector3(origin.x, STEP_RISE * STEP_INDEX, origin.z - (STEP_INDEX - 0.5) * STEP_DEPTH)
	var guard := MechanicsRig.guard(session, POLYGON_POST)
	await _land(guard, step_top + Vector3.UP * DROP_HEIGHT)
	assert_true(guard.is_on_floor(), "охранник стоит на ступени")
	assert_almost_eq(guard.global_position.y, step_top.y, BODY_ON_FLOOR_TOLERANCE, "тело на проступи ступени")
	await SceneHelpers.frames(get_tree(), BLEND_SETTLE_FRAMES)
	_assert_feet_on_floor(await _gap_range(guard), "охранник на ступени")


## Охранник гавани, расставленный сценой: та же поправка без правки файлов гавани.
func test_harbor_scene_guard_feet_on_floor() -> void:
	session = await SceneHelpers.boot_scene(get_tree(), HARBOR_SCENE, MechanicsRig.SETTLE_FRAMES)
	var guard := SceneHelpers.guard(session, HARBOR_GUARD)
	await _land(guard, guard.global_position)
	assert_true(guard.is_on_floor(), "охранник гавани на полу")
	await SceneHelpers.frames(get_tree(), BLEND_SETTLE_FRAMES)
	_assert_feet_on_floor(await _gap_range(guard), "охранник гавани")


func _assert_feet_on_floor(gap: Vector2, who: String) -> void:
	assert_almost_eq(gap.x, 0.0, FEET_TOLERANCE, "%s: нижняя ступня не под полом (зазор %.3f м)" % [who, gap.x])
	assert_almost_eq(gap.y, 0.0, FEET_TOLERANCE, "%s: и не над ним (зазор %.3f м)" % [who, gap.y])


## Без решений ядра: тело с места `from` падает само и стоит (своя скорость — ноль).
func _land(guard: Guard, from: Vector3) -> void:
	guard.set_physics_process(false)
	guard.global_position = from
	guard.velocity = Vector3.ZERO
	for i in LAND_FRAMES:
		await get_tree().physics_frame
		if not guard.is_on_floor():
			guard.velocity += guard.get_gravity() * get_physics_process_delta_time()
		guard.move_and_slide()
	guard.velocity = Vector3.ZERO


## Зазор «нижняя кость ступней − пол под телом», м, по кадрам окна: (наименьший, наибольший).
func _gap_range(guard: Guard) -> Vector2:
	var skeleton := (guard.get_node(^"%Visual") as GuardVisual).skeleton
	assert_false(is_nan(_floor_y(guard)), "под охранником есть пол")
	var low := INF
	var high := -INF
	for i in SAMPLE_FRAMES:
		await get_tree().physics_frame
		var gap := _lowest_foot_y(skeleton) - _floor_y(guard)
		low = minf(low, gap)
		high = maxf(high, gap)
	return Vector2(low, high)


static func _lowest_foot_y(skeleton: Skeleton3D) -> float:
	var lowest := INF
	for bone_name in FOOT_BONES:
		var bone := skeleton.find_bone(bone_name)
		lowest = minf(lowest, (skeleton.global_transform * skeleton.get_bone_global_pose(bone)).origin.y)
	return lowest


## Высота пола под телом охранника (луч сверху вниз по слою мира).
static func _floor_y(guard: Guard) -> float:
	var at := guard.global_position
	var query := PhysicsRayQueryParameters3D.create(at + Vector3.UP * FLOOR_PROBE_UP,
		at + Vector3.DOWN * FLOOR_PROBE_DOWN, WORLD_LAYER, [guard.get_rid()])
	var hit := guard.get_world_3d().direct_space_state.intersect_ray(query)
	return (hit["position"] as Vector3).y if not hit.is_empty() else NAN
