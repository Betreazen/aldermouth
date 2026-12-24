extends GutTest
## Точки тела охранника: у цели восприятия `body` три метки — `Head`, `Torso`, `Legs`. После
## устранения каждая следует за своей костью: лежащее тело у земли, а точки — вдоль тела, иначе
## борт лодки или ящик закрывали бы тело всё сразу или никак.

const POLYGON_POST := "yard_post"
const BODY_POINTS: Array[StringName] = [&"Head", &"Torso", &"Legs"]
## Потолок ожидания, пока тело ляжет, кадров: анимация падения короче.
const COLLAPSE_MAX_FRAMES := 60 * 5
## Кадров, чтобы точки встали за костями стоящего охранника.
const STANDING_SETTLE_FRAMES := 10
## Точка лежащего тела (с подъёмом над костью 0,2 м) не выше этого над ступнями охранника, м — как у
## `Torso` в тестах гавани.
const LYING_MAX_HEIGHT := 0.6
## Голова и ноги лежащего тела разнесены по горизонтали не меньше чем на столько, м.
const LYING_MIN_SPREAD := 0.6

var session: MissionSession


func after_each() -> void:
	session = null
	await SceneHelpers.teardown(get_tree())


func test_lying_body_points_are_low_and_along_body() -> void:
	session = await MechanicsRig.boot(get_tree())
	var guard := MechanicsRig.guard(session, POLYGON_POST)
	var target := guard.get_node(^"Visual/BodyTarget") as PerceptionPoints
	var points: Array[Node3D] = []
	for point_name in BODY_POINTS:
		var point := target.get_node_or_null(NodePath(point_name)) as Node3D
		assert_not_null(point, "метка %s" % point_name)
		if point != null:
			points.append(point)
	# Стоя: голова выше туловища, туловище выше ног — кости не перепутаны и точки ведутся за ними.
	await SceneHelpers.frames(get_tree(), STANDING_SETTLE_FRAMES)
	var head_y := (target.get_node(^"Head") as Node3D).global_position.y
	var torso_y := (target.get_node(^"Torso") as Node3D).global_position.y
	var legs_y := (target.get_node(^"Legs") as Node3D).global_position.y
	assert_gt(head_y, torso_y, "стоя голова выше туловища")
	assert_gt(torso_y, legs_y, "стоя туловище выше ног")
	guard.receive_takedown()
	var lying := func() -> bool:
		return points.all(func(p: Node3D) -> bool:
			return p.global_position.y - guard.global_position.y < LYING_MAX_HEIGHT)
	assert_true(await SceneHelpers.wait_for(get_tree(), lying, COLLAPSE_MAX_FRAMES),
		"все точки тела у земли")
	var head := (target.get_node(^"Head") as Node3D).global_position
	var legs := (target.get_node(^"Legs") as Node3D).global_position
	var spread := Vector2(head.x - legs.x, head.z - legs.z).length()
	assert_gt(spread, LYING_MIN_SPREAD, "голова и ноги вдоль тела: %.2f м" % spread)
