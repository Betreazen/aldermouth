class_name MetricsIsovists
extends RefCounted
## Изовисты (О8, решений механики): М19 (видимая доля площади) и М20 (тёмные
## карманы). Клетки — грани навмеша охраны из `MetricsSurface`. Глаза — посты (взгляд точки) и
## `probe_points` точек по кругу каждого патруля (взгляд по ходу), на высоте глаз стоя. С регионом
## (`MetricsSurface.region`) и клетки, и глаза — только внутри него.
##
## Клетка видна, если она в одном из конусов зрения архетипа (ближний, дальний, широкая периферия,
## `isovist_range` и `isovist_fov_deg` уровня могут их только сузить) и луч из глаза к голове
## героя ничего не задел. Основная строка М19 — герой стоит (голова на высоте глаз стоя), присед —
## в подробностях; карманы М20 — по стоящему.

const STAND_EYE_PATH := "player.body.stand_eye_height"
const CROUCH_EYE_PATH := "player.body.crouch_eye_height"
const STEP_PATH := "player.steps.max_height"
## Конусы зрения профиля: [поле дальности, поле полуугла].
const CONES: Array[Array] = [
	["near_range", "near_half_angle_deg"], ["far_range", "far_half_angle_deg"], ["wide_range", "wide_half_angle_deg"],
]

## Индексы видимых клеток: «stand» и «crouch» — со всех глаз, «posts» — только с постов (стоя).
var seen: Dictionary = {"stand": {}, "crouch": {}, "posts": {}}

var _surface: MetricsSurface
var _space: PhysicsDirectSpaceState3D
var _data: Dictionary
var _config: GameConfig
var _targets: Array[int] = []


func _init(surface: MetricsSurface, world: Node3D, data: Dictionary, config: GameConfig) -> void:
	_surface = surface
	_space = world.get_world_3d().direct_space_state
	_data = data
	_config = config
	for i in surface.samples.size():
		if surface.samples[i]["guard"] and surface.region.has(surface.samples[i]["p"]):
			_targets.append(i)


## Глаза охраны: `[точка ступней, взгляд на плане, пост ли, конусы [[дальность, полуугол, рад]]]`.
## С регионом — только глаза внутри: точки патруля по кругу берутся как без него, лишние отбрасываются.
func eyes() -> Array[Array]:
	var out: Array[Array] = []
	var region := _surface.region
	var probes := int((_data["metrics"] as Dictionary)["probe_points"])
	for g: Dictionary in (_data["placement"] as Dictionary)["guards"]:
		var cones := cones_of(_config, _data["metrics"], g["archetype"])
		if g["kind"] == "post":
			var post := LevelDataMath.point((g["points"][0] as Dictionary)["position"])
			if region.has(post):
				out.append([post, MetricsData.facing(g), true, cones])
			continue
		var path := _surface.patrol_samples(g)
		for k in probes:
			var i := int(float(k) / probes * path.size())
			if not region.has(path[i]):
				continue
			var next := path[(i + 1) % path.size()]
			var ahead := Vector3(next.x - path[i].x, 0.0, next.z - path[i].z)
			out.append([path[i], ahead.normalized(), false, cones])
	return out


## Конусы зрения архетипа агента (его профиль восприятия, не охранный), суженные пределами изовиста
## уровня `metrics`: [[дальность, полуугол в радианах]].
static func cones_of(config: GameConfig, metrics: Dictionary, archetype: String) -> Array[Array]:
	var max_range := float(metrics["isovist_range"])
	var max_half := deg_to_rad(float(metrics["isovist_fov_deg"])) * 0.5
	var vision := MetricsData.vision_of(config, archetype)
	var out: Array[Array] = []
	for cone in CONES:
		out.append([minf(float(vision[cone[0]]), max_range), minf(deg_to_rad(float(vision[cone[1]])), max_half)])
	return out


## Пускает лучи из всех глаз к голове стоящего и присевшего героя.
func cast() -> void:
	var eye_h: float = _config.value(STAND_EYE_PATH)
	var heads := {"stand": eye_h, "crouch": float(_config.value(CROUCH_EYE_PATH))}
	for eye in eyes():
		var from: Vector3 = (eye[0] as Vector3) + Vector3.UP * eye_h
		for i in _targets:
			var floor_point: Vector3 = _surface.samples[i]["p"]
			if not in_cones(from, eye[1], floor_point, eye[3]):
				continue
			for pose: String in heads:
				var marks: Dictionary = seen[pose]
				if marks.has(i) and (pose != "stand" or not eye[2] or (seen["posts"] as Dictionary).has(i)):
					continue
				var query := PhysicsRayQueryParameters3D.create(from, floor_point + Vector3.UP * float(heads[pose]), PhysicsLayers.WORLD)
				if not _space.intersect_ray(query).is_empty():
					continue
				marks[i] = true
				if pose == "stand" and eye[2]:
					(seen["posts"] as Dictionary)[i] = true


## Точка `target` в одном из конусов `cones` глаза в `from`, смотрящего по `look` (на плане).
static func in_cones(from: Vector3, look: Vector3, target: Vector3, cones: Array[Array]) -> bool:
	var flat := Vector3(target.x - from.x, 0.0, target.z - from.z)
	var distance := flat.length()
	var angle := 0.0 if flat.is_zero_approx() or look.is_zero_approx() else look.angle_to(flat)
	for cone in cones:
		if distance <= float(cone[0]) and angle <= float(cone[1]):
			return true
	return false


## М19: видимая доля стоящего героя со всех глаз; подробно — только с постов и для присевшего.
func m19() -> Dictionary:
	var n := _targets.size()
	if n == 0:
		return MetricsReport.entry("m19", NAN, {})
	return MetricsReport.entry("m19", float((seen["stand"] as Dictionary).size()) / n, {
		"posts_only": float((seen["posts"] as Dictionary).size()) / n,
		"crouched": float((seen["crouch"] as Dictionary).size()) / n,
		"cells": n,
	})


## М20: тёмные карманы — связные области клеток, где стоящего героя не видно (перепад между
## соседями не больше ступени); медиана площади, м²; подробно — число и наибольший.
func m20() -> Dictionary:
	var cells := {}
	var stand: Dictionary = seen["stand"]
	for i in _targets:
		if not stand.has(i):
			var cell: Vector2i = _surface.samples[i]["cell"]
			if not cells.has(cell):
				cells[cell] = []
			(cells[cell] as Array).append((_surface.samples[i]["p"] as Vector3).y)
	var areas: Array[float] = []
	var cell_area := _surface.step * _surface.step
	for area in MetricsMath.components(cells, float(_config.value(STEP_PATH))):
		areas.append(area.size() * cell_area)
	return MetricsReport.entry("m20", MetricsMath.median(areas), {"pockets": areas.size(), "max": MetricsMath.max_of(areas)})
