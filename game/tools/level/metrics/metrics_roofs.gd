class_name MetricsRoofs
extends RefCounted
## М9 и М10 — крыши (решений механики). Крыша — связная область годных граней под
## открытым небом выше улицы на `above_street` (перепад между соседями не больше ступени игрока).
## Разрыв двух крыш — расстояние между их охватывающими прямоугольниками: наши крыши — коробки.
##
## - М9 — медиана разрыва до ближайшей крыши той же высоты (± `same_height`); подробно — доли разрывов
##   не шире `roof_gap_near` и шире `roof_gap_far` (коридор).
## - М10 — наибольший шаг опор: для каждой крыши — разрыв до ближайшей крыши, куда телепорт
##   долетает (`plan_blink` решателя ядра: дальность и подъём из настроек); крыши без такой опоры —
##   в подробностях.

const STEP_PATH := "player.steps.max_height"
const STAND_EYE_PATH := "player.body.stand_eye_height"

## Крыши: `rect` (Rect2 плана), `y` (средняя высота).
var roofs: Array[Dictionary] = []

var _surface: MetricsSurface
var _world: Node3D
var _data: Dictionary
var _config: GameConfig
var _traversal: TraversalSolver


func _init(surface: MetricsSurface, world: Node3D, data: Dictionary, config: GameConfig) -> void:
	_surface = surface
	_world = world
	_data = data
	_config = config
	_traversal = TraversalSolver.create(config, PhysicsLayers.TRAVERSAL_GEOMETRY, PhysicsLayers.TRAVERSAL_BODY)
	roofs = find_roofs()


## Крыши из граней поверхности.
func find_roofs() -> Array[Dictionary]:
	var limit := float((_data["level"] as Dictionary)["ground"]) + float(_params()["above_street"])
	var cells := {}
	for s in _surface.samples:
		if s["sky"] and (s["p"] as Vector3).y > limit:
			cells[s["cell"]] = [(s["p"] as Vector3).y]
	var out: Array[Dictionary] = []
	for area in MetricsMath.components(cells, float(_config.value(STEP_PATH))):
		var first: Vector3i = area[0]
		var rect := Rect2(_surface.centre(Vector2i(first.x, first.y)), Vector2.ZERO)
		var sum := 0.0
		for c: Vector3i in area:
			rect = rect.expand(_surface.centre(Vector2i(c.x, c.y)))
			sum += float(cells[Vector2i(c.x, c.y)][c.z])
		out.append({"rect": rect.grow(_surface.step * 0.5), "y": sum / area.size()})
	return out


## Индексы крыш, которые меряются: середина в регионе (`MetricsSurface.region`; весь уровень — все).
## Соседей и опоры крыша ищет среди всех крыш уровня.
func measured() -> Array[int]:
	var out: Array[int] = []
	for i in roofs.size():
		var c: Vector2 = (roofs[i]["rect"] as Rect2).get_center()
		if _surface.region.has(Vector3(c.x, 0.0, c.y)):
			out.append(i)
	return out


## М9: разрывы до ближайшей крыши той же высоты.
func m9() -> Dictionary:
	var params := _params()
	var gaps: Array[float] = []
	for i in measured():
		var nearest := INF
		for j in roofs.size():
			if i != j and absf(float(roofs[i]["y"]) - float(roofs[j]["y"])) <= float(params["same_height"]):
				nearest = minf(nearest, rect_gap(roofs[i]["rect"], roofs[j]["rect"]))
		if nearest < INF:
			gaps.append(nearest)
	var near := float(params["roof_gap_near"])
	var far := float(params["roof_gap_far"])
	var near_share := NAN
	var far_share := NAN
	if not gaps.is_empty():
		near_share = float(gaps.filter(func(g: float) -> bool: return g <= near).size()) / gaps.size()
		far_share = float(gaps.filter(func(g: float) -> bool: return g > far).size()) / gaps.size()
	return MetricsReport.entry("m9", MetricsMath.median(gaps), {
		"roofs": measured().size(), "pairs": gaps.size(), "max": MetricsMath.max_of(gaps),
		"near_share": near_share, "far_share": far_share,
	})


## М10: наибольший шаг до ближайшей опоры, подтверждённой телепортом.
func m10() -> Dictionary:
	var steps: Array[float] = []
	var unsupported := 0
	for i in measured():
		var order: Array[int] = []
		for j in roofs.size():
			if j != i:
				order.append(j)
		order.sort_custom(func(a: int, b: int) -> bool: return rect_gap(roofs[i]["rect"], roofs[a]["rect"]) < rect_gap(roofs[i]["rect"], roofs[b]["rect"]))
		var found := false
		for j in order:
			if blink_reaches(roofs[i], roofs[j]):
				steps.append(rect_gap(roofs[i]["rect"], roofs[j]["rect"]))
				found = true
				break
		if not found and not order.is_empty():
			unsupported += 1
	var details := {"roofs": measured().size(), "unsupported": unsupported}
	if unsupported > 0:
		# Крыша без опоры — провал коридора, даже если шаг остальных в нём (MetricsReport).
		details[MetricsReport.CORRIDOR_FAIL] = "крыш без опоры телепорта: %d" % unsupported
		details["note"] = details[MetricsReport.CORRIDOR_FAIL]
	return MetricsReport.entry("m10", MetricsMath.max_of(steps), details)


## Телепорт с края крыши `from` к ближайшему краю крыши `to` приземляет на неё (или на её край в вис):
## прицелы — в точку прибытия и ниже неё по грани, как у проверки путей (`blink_aim_steps`).
func blink_reaches(from: Dictionary, to: Dictionary) -> bool:
	var a: Rect2 = from["rect"]
	var b: Rect2 = to["rect"]
	var inset := _surface.step * 0.5
	var target2 := _clamp(a.get_center(), b.grow(-inset))
	var start2 := _clamp(target2, a.grow(-inset))
	var feet := Vector3(start2.x, float(from["y"]), start2.y)
	var target := Vector3(target2.x, float(to["y"]), target2.y)
	var eye_height: float = _config.value(STAND_EYE_PATH)
	var eye := feet + Vector3.UP * eye_height
	var steps := int(((_data["metrics"] as Dictionary)["checks"] as Dictionary)["blink_aim_steps"])
	for i in steps + 1:
		var aim := target - Vector3.UP * eye_height * i / steps
		var plan := _traversal.plan_blink(_world, feet, eye, (aim - eye).normalized(), [])
		if plan == null:
			continue
		if _lands_on(plan.feet, to) or (plan.ledge != null and _lands_on(plan.ledge.top_feet, to)):
			return true
	return false


## Расстояние между прямоугольниками плана (0 — касаются или пересекаются).
static func rect_gap(a: Rect2, b: Rect2) -> float:
	var dx := maxf(0.0, maxf(a.position.x - b.end.x, b.position.x - a.end.x))
	var dz := maxf(0.0, maxf(a.position.y - b.end.y, b.position.y - a.end.y))
	return Vector2(dx, dz).length()


func _lands_on(feet: Vector3, roof: Dictionary) -> bool:
	var rect: Rect2 = roof["rect"]
	var step_height: float = _config.value(STEP_PATH)
	return rect.grow(_surface.step).has_point(Vector2(feet.x, feet.z)) and absf(feet.y - float(roof["y"])) <= step_height


func _params() -> Dictionary:
	return (_data["metrics"] as Dictionary)["params"]


static func _clamp(p: Vector2, rect: Rect2) -> Vector2:
	if rect.size.x < 0.0 or rect.size.y < 0.0:
		return rect.get_center()
	return Vector2(clampf(p.x, rect.position.x, rect.end.x), clampf(p.y, rect.position.y, rect.end.y))
