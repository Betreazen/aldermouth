class_name MetricsData
extends RefCounted
## Метрики по данным уровня: М5–М7 (этажи и входы зданий), М13, М16–М18 (охрана,
## посты, длины и окна патрулей), М23 (охранники, смотрящие друг другу за спину). Без физики и
## навмеша: только словарь `LevelData.to_dictionary()` и настройки. Для региона охрана в словаре уже
## отобрана (`MetricsRegion.scope`); здания М5–М7 отбирает `region`.
##
## Каждая функция возвращает запись метрики `MetricsReport.entry(...)`.

const BEHAVIOUR_PATH := "guards.behaviours"
const ARCHETYPES_PATH := "guards.archetypes"
const VISION_PATH := "perception.profiles"


## М5: этажей во входимом здании — медиана; подробно — наименьшее и наибольшее.
static func m5(data: Dictionary, region: MetricsRegion = null) -> Dictionary:
	var counts: Array[float] = []
	for b: Dictionary in _enterable(data, region):
		counts.append(float((b["levels"] as Array).size()))
	return MetricsReport.entry("m5", MetricsMath.median(counts), {"min": MetricsMath.min_of(counts), "max": MetricsMath.max_of(counts)})


## М6: входов на здание — медиана; подробно — по зданиям.
static func m6(data: Dictionary, region: MetricsRegion = null) -> Dictionary:
	var counts: Array[float] = []
	var by_building := {}
	for b: Dictionary in _enterable(data, region):
		var n := (b["entrances"] as Array).size()
		counts.append(float(n))
		by_building[b["id"]] = n
	return MetricsReport.entry("m6", MetricsMath.median(counts), {"buildings": by_building})


## М7: типов входов на здание — наименьшее по зданиям; подробно — доля входов с дверью.
static func m7(data: Dictionary, region: MetricsRegion = null) -> Dictionary:
	var kinds: Array[float] = []
	var total := 0
	var with_door := 0
	for b: Dictionary in _enterable(data, region):
		var seen := {}
		for e: Dictionary in b["entrances"]:
			seen[e["kind"]] = true
			total += 1
			if e.has("door"):
				with_door += 1
		kinds.append(float(seen.size()))
	var door_share := float(with_door) / total if total > 0 else NAN
	return MetricsReport.entry("m7", MetricsMath.min_of(kinds), {"door_share": door_share})


## М13: охрана на старте.
static func m13(data: Dictionary) -> Dictionary:
	return MetricsReport.entry("m13", float(_guards(data).size()), {})


## М16: длина патрульного маршрута, м — медиана. Считается так же, как в разборе оригиналов: ломаная по
## точкам маршрута в порядке данных, без отрезка от последней точки к первой. Маршрут из двух точек,
## стоящих в 16 м, — 16 м, хотя за цикл охранник проходит 32. Подробно — по охранникам, и там же
## полный круг (`loops`), чтобы было видно, сколько охранник проходит за цикл.
static func m16(data: Dictionary) -> Dictionary:
	var lengths: Array[float] = []
	var by_guard := {}
	var loops := {}
	for g: Dictionary in _patrols(data):
		var length := route_length(g)
		lengths.append(length)
		by_guard[g["id"]] = snappedf(length, 0.01)
		loops[g["id"]] = snappedf(loop_length(g), 0.01)
	return MetricsReport.entry("m16", MetricsMath.median(lengths), {"guards": by_guard, "loops": loops, "max": MetricsMath.max_of(lengths)})


## М17: доля постов среди охраны.
static func m17(data: Dictionary) -> Dictionary:
	var guards := _guards(data)
	var posts := guards.filter(func(g: Dictionary) -> bool: return g["kind"] == "post").size()
	return MetricsReport.entry("m17", float(posts) / guards.size() if not guards.is_empty() else NAN, {})


## М18: окно патруля (спина открыта), с — медиана по патрулям (решений механики). Окно —
## наибольшее непрерывное время за круг, когда точка подхода вне зрения охранника: дальше широкой
## периферии (`wide_half_angle_deg` профиля) от его взгляда. Точка подхода — ближайший к
## маршруту вход здания в пределах `wide_range`. Нет такой — наибольшее по отрезкам время прохода в
## сторону от начала отрезка плюс стоянка в конце лицом от него. Ход — со скоростью патруля
## архетипа, по шагам `isovist_step`; взгляд при ходьбе — по ходу, на стоянке — взгляд точки.
static func m18(data: Dictionary, config: GameConfig) -> Dictionary:
	var windows: Array[float] = []
	var by_guard := {}
	var step := float((data["metrics"] as Dictionary)["isovist_step"])
	for g: Dictionary in _patrols(data):
		var vision := vision_of(config, g["archetype"])
		var half := deg_to_rad(float(vision["wide_half_angle_deg"]))
		var speed := patrol_speed(config, g["archetype"])
		var approach: Variant = approach_point(data, g, float(vision["wide_range"]))
		var window := patrol_window(g, speed, half, approach, step)
		windows.append(window)
		by_guard[g["id"]] = {"window": snappedf(window, 0.01), "approach": approach != null}
	return MetricsReport.entry("m18", MetricsMath.median(windows), {"guards": by_guard})


## Ближайшее к точкам маршрута основание входа здания не дальше `reach` или null.
static func approach_point(data: Dictionary, guard: Dictionary, reach: float) -> Variant:
	var best: Variant = null
	var best_distance := reach
	for b: Dictionary in data["buildings"]:
		for e: Dictionary in b["entrances"]:
			var base := LevelDataMath.point(e["base"])
			for point: Dictionary in guard["points"]:
				var d := base.distance_to(LevelDataMath.point(point["position"]))
				if d <= best_distance:
					best_distance = d
					best = base
	return best


## Окно патруля `guard`, с (см. `m18`): `approach` — точка подхода (Vector3) или null.
static func patrol_window(guard: Dictionary, speed: float, half_angle: float, approach: Variant, step: float) -> float:
	var points: Array = guard["points"]
	var n := points.size()
	var timeline: Array[Array] = []  # [длительность, точка вне зрения]
	var best_fallback := 0.0
	for i in n:
		var a := LevelDataMath.point((points[i] as Dictionary)["position"])
		var end: Dictionary = points[(i + 1) % n]
		var b := LevelDataMath.point(end["position"])
		var flat := Vector3(b.x - a.x, 0.0, b.z - a.z)
		var heading := flat.normalized()
		var pieces := maxi(1, ceili(a.distance_to(b) / step))
		for k in pieces:
			var at := a.lerp(b, (k + 0.5) / pieces)
			timeline.append([a.distance_to(b) / pieces / speed, _out_of_view(heading, at, approach, half_angle)])
		var look := heading
		if end.has("facing"):
			var f: Array = end["facing"]
			look = Vector3(float(f[0]), 0.0, float(f[1])).normalized()
		timeline.append([float(end["wait"]), _out_of_view(look, b, approach, half_angle)])
		var away := a.distance_to(b) / speed
		if look.angle_to(Vector3(a.x - b.x, 0.0, a.z - b.z)) > half_angle:
			away += float(end["wait"])
		best_fallback = maxf(best_fallback, away)
	if approach == null:
		return best_fallback
	return _longest_out_run(timeline)


## Точка `approach` вне зрения охранника в `at`, смотрящего по `look`.
static func _out_of_view(look: Vector3, at: Vector3, approach: Variant, half_angle: float) -> bool:
	if approach == null or look.is_zero_approx():
		return false
	var to := (approach as Vector3) - at
	to.y = 0.0
	return not to.is_zero_approx() and look.angle_to(to) > half_angle


## Наибольшее непрерывное время «вне зрения» по кругу (замкнуто), не больше круга.
static func _longest_out_run(timeline: Array[Array]) -> float:
	var total := 0.0
	for piece in timeline:
		total += float(piece[0])
	var run := 0.0
	var longest := 0.0
	for k in 2 * timeline.size():
		var piece: Array = timeline[k % timeline.size()]
		if piece[1]:
			run += float(piece[0])
			longest = maxf(longest, run)
		else:
			run = 0.0
	return minf(longest, total)

## М23: охранников, смотрящих другому в спину, в одной зоне или комнате — наибольшее по зонам. A
## смотрит в спину B: B в дальнем конусе зрения A (профиль архетипа), A позади B.
static func m23(data: Dictionary, config: GameConfig) -> Dictionary:
	var by_place := {}
	for g: Dictionary in _guards(data):
		var place: String = g.get("zone", g.get("room", ""))
		if not by_place.has(place):
			by_place[place] = []
		(by_place[place] as Array).append(g)
	var worst := 0
	var places := {}
	for place: String in by_place:
		var watchers := 0
		for a: Dictionary in by_place[place]:
			for b: Dictionary in by_place[place]:
				if a != b and watches_back(a, b, config):
					watchers += 1
					break
		places[place] = watchers
		worst = maxi(worst, watchers)
	return MetricsReport.entry("m23", float(worst), {"places": places})


## Длина маршрута патруля, м: ломаная по точкам в порядке данных, без замыкающего отрезка (М16).
static func route_length(guard: Dictionary) -> float:
	var points: Array = guard["points"]
	var length := 0.0
	for i in range(1, points.size()):
		var a := LevelDataMath.point((points[i - 1] as Dictionary)["position"])
		var b := LevelDataMath.point((points[i] as Dictionary)["position"])
		length += a.distance_to(b)
	return length


## Длина круга точек патруля, м (две точки — туда и обратно): путь охранника за цикл, для окна М18.
static func loop_length(guard: Dictionary) -> float:
	var points: Array = guard["points"]
	var length := 0.0
	for i in points.size():
		var a := LevelDataMath.point((points[i] as Dictionary)["position"])
		var b := LevelDataMath.point((points[(i + 1) % points.size()] as Dictionary)["position"])
		length += a.distance_to(b)
	return length


## Скорость патруля архетипа, м/с.
static func patrol_speed(config: GameConfig, archetype: String) -> float:
	var behaviour: String = config.value("%s.%s.behaviour" % [ARCHETYPES_PATH, archetype])
	return float(config.value("%s.%s.patrol_speed" % [BEHAVIOUR_PATH, behaviour]))


## Куда охранник смотрит в первой точке: взгляд точки или направление к следующей точке.
static func facing(guard: Dictionary) -> Vector3:
	var points: Array = guard["points"]
	var first: Dictionary = points[0]
	if first.has("facing"):
		var f: Array = first["facing"]
		return Vector3(float(f[0]), 0.0, float(f[1])).normalized()
	if points.size() > 1:
		var d := LevelDataMath.point((points[1] as Dictionary)["position"]) - LevelDataMath.point(first["position"])
		return Vector3(d.x, 0.0, d.z).normalized()
	return Vector3.ZERO


## `a` видит `b` дальним конусом зрения своего архетипа и стоит у `b` за спиной.
static func watches_back(a: Dictionary, b: Dictionary, config: GameConfig) -> bool:
	var pa := LevelDataMath.point((a["points"][0] as Dictionary)["position"])
	var pb := LevelDataMath.point((b["points"][0] as Dictionary)["position"])
	var to_b := Vector3(pb.x - pa.x, 0.0, pb.z - pa.z)
	var vision := vision_of(config, a["archetype"])
	if to_b.length() > float(vision["far_range"]) or to_b.is_zero_approx():
		return false
	var fa := facing(a)
	if fa.is_zero_approx():
		return false
	var fb := facing(b)
	var in_cone := fa.angle_to(to_b) <= deg_to_rad(float(vision["far_half_angle_deg"]))
	var behind := fb.dot(-to_b) < 0.0
	return in_cone and behind


## Входимые здания; с регионом — те, чья середина пятна в нём.
static func _enterable(data: Dictionary, region: MetricsRegion = null) -> Array:
	return (data["buildings"] as Array).filter(func(b: Dictionary) -> bool: return b["enterable"] and (region == null or region.has_building(b)))


static func _guards(data: Dictionary) -> Array:
	return (data["placement"] as Dictionary)["guards"]


static func _patrols(data: Dictionary) -> Array:
	return _guards(data).filter(func(g: Dictionary) -> bool: return g["kind"] == "patrol")


## Зрение архетипа (`perception.toml [profiles.<профиль>.vision]`).
static func vision_of(config: GameConfig, archetype: String) -> Dictionary:
	var perception: String = config.value("%s.%s.perception" % [ARCHETYPES_PATH, archetype])
	return config.section("%s.%s.vision" % [VISION_PATH, perception])
