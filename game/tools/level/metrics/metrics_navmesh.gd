class_name MetricsNavmesh
extends RefCounted
## Метрики по запечённому навмешу охраны: М1 (площадь), М2 (доля выше улицы), М14
## (плотность охраны и отношение внутри / снаружи), М15 (охрана под крышей к крытой доле площади).
## «Внутри» — середина многоугольника навмеша в пятне здания.

## Многоугольники навмеша: площадь (проекция на план), середина. С регионом — куски, обрезанные по
## нему (`MetricsRegion.clip`); многоугольники за регионом выпадают.
static func polygons(navmesh: NavigationMesh, region: MetricsRegion = null) -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	var vertices := navmesh.get_vertices()
	for i in navmesh.get_polygon_count():
		var poly := PackedVector3Array()
		for index in navmesh.get_polygon(i):
			poly.append(vertices[index])
		if region != null:
			poly = region.clip(poly)
		if poly.size() < 3:
			continue
		var area := 0.0
		var centre := Vector3.ZERO
		for j in poly.size():
			centre += poly[j]
		centre /= poly.size()
		for j in range(1, poly.size() - 1):
			var a := poly[0]
			var b := poly[j]
			var c := poly[j + 1]
			area += absf((b.x - a.x) * (c.z - a.z) - (c.x - a.x) * (b.z - a.z)) * 0.5
		if area <= 0.0 and region != null and not region.whole:
			continue  # только касается края региона
		out.append({"area": area, "centre": centre})
	return out


## М1: площадь навмеша, м².
static func m1(polys: Array[Dictionary]) -> Dictionary:
	return MetricsReport.entry("m1", _area(polys), {"polygons": polys.size()})


## М2: доля площади навмеша выше `ground + above_street`.
static func m2(polys: Array[Dictionary], data: Dictionary) -> Dictionary:
	var limit := float((data["level"] as Dictionary)["ground"]) + float(_params(data)["above_street"])
	var above := _area(polys.filter(func(p: Dictionary) -> bool: return (p["centre"] as Vector3).y > limit))
	var total := _area(polys)
	return MetricsReport.entry("m2", above / total if total > 0.0 else NAN, {})


## М14: охраны на 1000 м² навмеша; подробно — плотность внутри к плотности снаружи.
static func m14(polys: Array[Dictionary], data: Dictionary) -> Dictionary:
	var total := _area(polys)
	var inside_area := _area(polys.filter(func(p: Dictionary) -> bool: return _inside(data, p["centre"])))
	var guards: Array = (data["placement"] as Dictionary)["guards"]
	var inside := guards.filter(func(g: Dictionary) -> bool: return g.has("room")).size()
	var outside := guards.size() - inside
	var outside_area := total - inside_area
	var ratio := NAN
	if inside_area > 0.0 and outside_area > 0.0 and outside > 0:
		ratio = (inside / inside_area) / (outside / outside_area)
	var density := guards.size() / total * 1000.0 if total > 0.0 else NAN
	return MetricsReport.entry("m14", density, {"inside_to_outside": ratio})


## М15: доля охраны под крышей (в комнатах) к крытой доле площади навмеша.
static func m15(polys: Array[Dictionary], data: Dictionary) -> Dictionary:
	var total := _area(polys)
	var covered := _area(polys.filter(func(p: Dictionary) -> bool: return _inside(data, p["centre"]))) / total if total > 0.0 else NAN
	var guards: Array = (data["placement"] as Dictionary)["guards"]
	var indoor := float(guards.filter(func(g: Dictionary) -> bool: return g.has("room")).size()) / guards.size() if not guards.is_empty() else NAN
	var ratio := indoor / covered if covered > 0.0 else NAN
	return MetricsReport.entry("m15", ratio, {"guards_indoor": indoor, "covered_share": covered})


## Точка в пятне какого-нибудь здания.
static func _inside(data: Dictionary, p: Vector3) -> bool:
	for b: Dictionary in data["buildings"]:
		if LevelDataMath.plan_rect(b["footprint"]).has_point(Vector2(p.x, p.z)):
			return true
	return false


static func _area(polys: Array) -> float:
	var sum := 0.0
	for p: Dictionary in polys:
		sum += float(p["area"])
	return sum


static func _params(data: Dictionary) -> Dictionary:
	return (data["metrics"] as Dictionary)["params"]
