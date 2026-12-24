class_name MetricsSurface
extends RefCounted
## Метрики по собранной геометрии: сетка с шагом `isovist_step` по границам уровня, в
## каждой клетке лучом сверху собираются все верхние грани коробок `Block` (пол улицы, плиты, крыши,
## верх стен и ящиков). Грань «годна», если над ней хватает места телу в приседе.
##
## Считает М3 (только для игрока — грань без навмеша охраны), М4 (перепад высот p5–p95), М8 (уступы),
## М21 (укрытия), М22 (разрыв укрытий вдоль патрулей), М24 (засада сверху над патрулём); грани нужны
## и крышам (`MetricsRoofs`: М9, М10) и изовистам. Пороги — из `metrics.toml [params]` и настроек.

const SLOPE_PATH := "guards.navigation.agent_max_slope_deg"
const STEP_PATH := "player.steps.max_height"
const CROUCH_HEIGHT_PATH := "player.body.crouch_height"
const STAND_HEIGHT_PATH := "player.body.stand_height"
const CROUCH_EYE_PATH := "player.body.crouch_eye_height"
const STAND_EYE_PATH := "player.body.stand_eye_height"
const MANTLE_MIN_PATH := "abilities.mantle.min_height"
const MANTLE_LOW_PATH := "abilities.mantle.low_max_height"
const MANTLE_MAX_PATH := "abilities.mantle.max_height"
const HANG_REACH_PATH := "abilities.ledge.hang_reach"
const SKIN_PATH := "abilities.ledge.surface_skin"
## Направления лучей укрытия: по сторонам и диагоналям.
const COVER_DIRECTIONS: Array[Vector3] = [
	Vector3(1, 0, 0), Vector3(-1, 0, 0), Vector3(0, 0, 1), Vector3(0, 0, -1),
	Vector3(0.7071, 0, 0.7071), Vector3(0.7071, 0, -0.7071), Vector3(-0.7071, 0, 0.7071), Vector3(-0.7071, 0, -0.7071),
]

## Грани: `cell` (Vector2i), `p` (точка грани), `sky` (над ней открытое небо), `guard` (на навмеше
## охраны). Только годные грани.
var samples: Array[Dictionary] = []
## Клетка → индексы граней в `samples`.
var columns: Dictionary = {}
var step: float
var origin: Vector2
## Регион метрик: грани собираются по всему уровню (соседи уступов, засады, крыши, лучи), а М3, М4,
## М8 и М21 и клетки изовистов берут только грани внутри (`region_samples`).
var region: MetricsRegion
## Точек патруля, под которыми `floor_under` не нашёл пола (с начала последнего `m22`).
var floor_misses := 0

var _space: PhysicsDirectSpaceState3D
var _map: RID
var _data: Dictionary
var _config: GameConfig
## Высота над всеми коробками уровня: оттуда лучи сверху вниз.
var sky_y: float
var _base_y: float
var _skin: float


func _init(world: Node3D, map: RID, data: Dictionary, config: GameConfig, metrics_region: MetricsRegion = null) -> void:
	region = metrics_region if metrics_region != null else MetricsRegion.whole_level()
	_space = world.get_world_3d().direct_space_state
	_map = map
	_data = data
	_config = config
	var metrics: Dictionary = data["metrics"]
	step = float(metrics["isovist_step"])
	var level: Dictionary = data["level"]
	var bounds: Dictionary = level["bounds"]
	origin = Vector2(float(bounds["min"][0]), float(bounds["min"][1]))
	_base_y = float(level["base_y"])
	_skin = config.value(SKIN_PATH)
	sky_y = _highest(data) + float(config.value(STAND_HEIGHT_PATH))


## Собирает годные грани по всей сетке уровня.
func scan() -> void:
	var bounds: Dictionary = (_data["level"] as Dictionary)["bounds"]
	var size := Vector2(float(bounds["max"][0]), float(bounds["max"][1])) - origin
	var nx := floori(size.x / step)
	var nz := floori(size.y / step)
	var min_normal := cos(deg_to_rad(float(_config.value(SLOPE_PATH))))
	var headroom: float = _config.value(CROUCH_HEIGHT_PATH)
	var tolerance := float(((_data["metrics"] as Dictionary)["checks"] as Dictionary)["navmesh_distance"])
	for i in nx:
		for j in nz:
			var cell := Vector2i(i, j)
			var c := centre(cell)
			for hit in _column(c, min_normal):
				var p: Vector3 = hit
				if _solid_at(p + Vector3.UP * _skin) or not _ray(p + Vector3.UP * _skin, p + Vector3.UP * headroom).is_empty():
					continue
				var sky := _ray(p + Vector3.UP * _skin, Vector3(p.x, sky_y, p.z)).is_empty()
				var guard := NavigationServer3D.map_get_closest_point(_map, p).distance_to(p) <= tolerance
				if not columns.has(cell):
					columns[cell] = []
				(columns[cell] as Array).append(samples.size())
				samples.append({"cell": cell, "p": p, "sky": sky, "guard": guard})


## Годные грани внутри региона (весь уровень — все).
func region_samples() -> Array[Dictionary]:
	if region.whole:
		return samples
	var out: Array[Dictionary] = []
	for s in samples:
		if region.has(s["p"]):
			out.append(s)
	return out


## Середина клетки на плане.
func centre(cell: Vector2i) -> Vector2:
	return origin + (Vector2(cell) + Vector2(0.5, 0.5)) * step


## Клетка точки.
func cell_of(p: Vector3) -> Vector2i:
	return Vector2i(floori((p.x - origin.x) / step), floori((p.z - origin.y) / step))


## М3: доля годных граней без навмеша охраны.
func m3() -> Dictionary:
	var faces := region_samples()
	var player_only := faces.filter(func(s: Dictionary) -> bool: return not s["guard"]).size()
	return MetricsReport.entry("m3", float(player_only) / faces.size() if not faces.is_empty() else NAN, {"faces": faces.size()})


## М4: перепад высот годных граней, p95 − p5.
func m4() -> Dictionary:
	var heights: Array[float] = []
	for s in region_samples():
		heights.append((s["p"] as Vector3).y)
	var p5 := MetricsMath.percentile(heights, 0.05)
	var p95 := MetricsMath.percentile(heights, 0.95)
	return MetricsReport.entry("m4", p95 - p5, {"p5": p5, "p95": p95})


## М8: высоты уступов — пары соседних граней с перепадом от наименьшего подъёма до края виса;
## медиана; подробно — доли «низкий» (перемахнуть) и «до подъёма руками».
func m8() -> Dictionary:
	var lo: float = _config.value(MANTLE_MIN_PATH)
	var hi: float = _config.value(HANG_REACH_PATH)
	var ledges: Array[float] = []
	for s in region_samples():
		var cell: Vector2i = s["cell"]
		var y := (s["p"] as Vector3).y
		for d: Vector2i in [Vector2i.LEFT, Vector2i.RIGHT, Vector2i.UP, Vector2i.DOWN]:
			for k: int in columns.get(cell + d, []):
				var rise := (samples[k]["p"] as Vector3).y - y
				if rise >= lo and rise <= hi:
					ledges.append(rise)
	var low_share := _share(ledges, float(_config.value(MANTLE_LOW_PATH)))
	var mantle_share := _share(ledges, float(_config.value(MANTLE_MAX_PATH)))
	return MetricsReport.entry("m8", MetricsMath.median(ledges), {"pairs": ledges.size(), "low_share": low_share, "mantle_share": mantle_share})


## М21: доля граней навмеша охраны у полного укрытия; подробно — у низкого, полное внутри и снаружи
## зданий.
func m21() -> Dictionary:
	var total := [0, 0]
	var full := [0, 0]
	var low := 0
	for s in region_samples():
		if not s["guard"]:
			continue
		var p: Vector3 = s["p"]
		var inside := 1 if _inside(p) else 0
		total[inside] += 1
		var kind := cover_at(p)
		if kind == 2:
			full[inside] += 1
		elif kind == 1:
			low += 1
	var all := int(total[0]) + int(total[1])
	return MetricsReport.entry("m21", float(int(full[0]) + int(full[1])) / all if all > 0 else NAN, {
		"low_share": float(low) / all if all > 0 else NAN,
		"full_outside": float(full[0]) / int(total[0]) if int(total[0]) > 0 else NAN,
		"full_inside": float(full[1]) / int(total[1]) if int(total[1]) > 0 else NAN,
	})


## Укрытие у точки пола: 2 — полное (луч на высоте глаз стоя упирается в препятствие ближе
## `cover_reach`), 1 — низкое (упирается на высоте глаз в приседе, а на высоте глаз стоя — нет), 0 —
## нет. Укрытие — отдельное препятствие: стены во всю высоту (`is_full_height`) не считаются.
func cover_at(p: Vector3) -> int:
	var reach := float(((_data["metrics"] as Dictionary)["params"] as Dictionary)["cover_reach"])
	var crouch_eye: float = _config.value(CROUCH_EYE_PATH)
	var stand_eye: float = _config.value(STAND_EYE_PATH)
	var best := 0
	for d in COVER_DIRECTIONS:
		var stand := _ray(p + Vector3.UP * stand_eye, p + Vector3.UP * stand_eye + d * reach)
		if not stand.is_empty():
			if not is_full_height(stand, p):
				return 2
			continue
		var crouch := _ray(p + Vector3.UP * crouch_eye, p + Vector3.UP * crouch_eye + d * reach)
		if not crouch.is_empty() and not is_full_height(crouch, p):
			best = 1
	return best


## Попадание луча — стена во всю высоту: оболочка здания (группа `LevelShells.SHELL_GROUP`), не коробка
## (дверь и т. п.) или коробка, чей верх доходит до потолка над точкой `p`.
func is_full_height(hit: Dictionary, p: Vector3) -> bool:
	var collider := hit["collider"] as Node3D
	if collider == null or collider.get_script() != LevelGeometry.BLOCK_SCRIPT:
		return true
	if collider.get_parent() != null and collider.get_parent().name == LevelShells.SHELL_GROUP:
		return true
	var ceiling := _ray(p + Vector3.UP * _skin, Vector3(p.x, sky_y, p.z))
	if ceiling.is_empty():
		return false
	var top := collider.global_position.y + (collider.get(&"size") as Vector3).y
	return top >= (ceiling["position"] as Vector3).y - _skin


## М22: наибольший отрезок патруля без укрытия рядом, м: точки по замкнутому кругу маршрута, длина
## — по расстоянию между соседними точками.
func m22() -> Dictionary:
	floor_misses = 0
	var worst := 0.0
	var by_guard := {}
	for g: Dictionary in _patrols():
		var path := patrol_samples(g)
		var covered: Array[bool] = []
		for p in path:
			covered.append(cover_at(p) > 0)
		var longest := longest_open_run(path, covered)
		by_guard[g["id"]] = longest
		worst = maxf(worst, longest)
	var details := {"guards": by_guard}
	if floor_misses > 0:
		# Без пола под точкой лучи укрытия идут от навмеша, выше, чем надо: значение под вопросом.
		details["floor_misses"] = floor_misses
		details["note"] = "точек патруля без пола под навмешем: %d" % floor_misses
	return MetricsReport.entry("m22", worst if not by_guard.is_empty() else NAN, details)


## Наибольшая длина замкнутого пути `path` подряд по точкам без укрытия (`covered` — у каждой точки);
## не больше длины круга.
static func longest_open_run(path: Array[Vector3], covered: Array[bool]) -> float:
	var n := path.size()
	var total := 0.0
	for k in n:
		total += path[k].distance_to(path[(k + 1) % n])
	var run := 0.0
	var longest := 0.0
	for k in 2 * n:
		if covered[k % n]:
			run = 0.0
			continue
		run += path[k % n].distance_to(path[(k + 1) % n])
		longest = maxf(longest, run)
	return minf(longest, total)


## М24: доля мест (зон и комнат) с патрулём, где над маршрутом есть засада: годная грань выше точки
## патруля на `ambush_height` и не дальше `ambush_reach` по горизонтали.
func m24() -> Dictionary:
	var params: Dictionary = (_data["metrics"] as Dictionary)["params"]
	var band: Array = params["ambush_height"]
	var reach := float(params["ambush_reach"])
	var places := {}
	for g: Dictionary in _patrols():
		var place: String = g.get("zone", g.get("room", ""))
		var found: bool = places.get(place, false)
		if not found:
			for p in patrol_samples(g):
				if _ambush_near(p, float(band[0]), float(band[1]), reach):
					found = true
					break
		places[place] = found
	var with_ambush := places.values().filter(func(v: bool) -> bool: return v).size()
	return MetricsReport.entry("m24", float(with_ambush) / places.size() if not places.is_empty() else NAN, {"places": places})


## Точки патруля охранника по кругу через `step`, прижатые к навмешу и опущенные на пол
## (`floor_under`): от них идут лучи укрытия М22, засады М24 и глаза патрулей М19 и М20.
func patrol_samples(guard: Dictionary) -> Array[Vector3]:
	var out: Array[Vector3] = []
	var points: Array = guard["points"]
	for i in points.size():
		var a := LevelDataMath.point((points[i] as Dictionary)["position"])
		var b := LevelDataMath.point((points[(i + 1) % points.size()] as Dictionary)["position"])
		var n := maxi(1, ceili(a.distance_to(b) / step))
		for k in n:
			out.append(floor_under(NavigationServer3D.map_get_closest_point(_map, a.lerp(b, float(k) / n))))
	return out


## Пол под точкой навмеша. Навмеш печётся над полом (у собранного уровня — на ~0,5 м), а высоты
## укрытия, засады и глаз считаются от пола, как у граней `samples`. Луч вниз — не дальше
## `checks.navmesh_distance` (тот же допуск, по которому грань считается навмешем охраны); пола в
## этих пределах нет (или точка навмеша ниже поверхности больше чем на `_skin`) — точка как есть, и
## это считает `floor_misses` (М22 выводит его в подробностях и примечании). Луч надёжнее вычета `cell_height`: зазор зависит от запекания
## и бывает разным, а луч берёт настоящую поверхность.
func floor_under(p: Vector3) -> Vector3:
	var reach := float(((_data["metrics"] as Dictionary)["checks"] as Dictionary)["navmesh_distance"])
	var hit := _ray(p + Vector3.UP * _skin, p - Vector3.UP * reach)
	if hit.is_empty():
		floor_misses += 1
		return p
	return hit["position"]


func _ambush_near(p: Vector3, lo: float, hi: float, reach: float) -> bool:
	var r := ceili(reach / step)
	var c := cell_of(p)
	for i in range(-r, r + 1):
		for j in range(-r, r + 1):
			for k: int in columns.get(c + Vector2i(i, j), []):
				var q: Vector3 = samples[k]["p"]
				var rise := q.y - p.y
				if rise >= lo and rise <= hi and Vector2(q.x - p.x, q.z - p.z).length() <= reach:
					return true
	return false


## Верхние грани коробок `Block` в столбе над точкой плана, сверху вниз.
func _column(c: Vector2, min_normal: float) -> Array[Vector3]:
	var out: Array[Vector3] = []
	var exclude: Array[RID] = []
	var from := Vector3(c.x, sky_y, c.y)
	var to := Vector3(c.x, _base_y - 1.0, c.y)
	while true:
		var hit := _ray(from, to, exclude)
		if hit.is_empty():
			break
		exclude.append(hit["rid"])
		var collider: Object = hit["collider"]
		if collider != null and collider.get_script() == LevelGeometry.BLOCK_SCRIPT and (hit["normal"] as Vector3).y >= min_normal:
			out.append(hit["position"])
	return out


func _ray(from: Vector3, to: Vector3, exclude: Array[RID] = []) -> Dictionary:
	var query := PhysicsRayQueryParameters3D.create(from, to, PhysicsLayers.WORLD, exclude)
	return _space.intersect_ray(query)


func _inside(p: Vector3) -> bool:
	for b: Dictionary in _data["buildings"]:
		if LevelDataMath.plan_rect(b["footprint"]).has_point(Vector2(p.x, p.z)):
			return true
	return false


func _patrols() -> Array:
	return ((_data["placement"] as Dictionary)["guards"] as Array).filter(func(g: Dictionary) -> bool: return g["kind"] == "patrol")


## Самая высокая отметка уровня по данным: крыши и этажи зданий, блоки улицы.
static func _highest(data: Dictionary) -> float:
	var top := float((data["level"] as Dictionary)["ground"])
	for b: Dictionary in data["buildings"]:
		top = maxf(top, float((b["roof"] as Dictionary)["height"]))
		for storey: Dictionary in b["levels"]:
			top = maxf(top, float(storey["elevation"]) + float(storey["height"]))
	for block: Dictionary in (data["outdoor"] as Dictionary)["blocks"]:
		top = maxf(top, float(block["max"][1]))
	return top


static func _share(values: Array[float], limit: float) -> float:
	if values.is_empty():
		return NAN
	return float(values.filter(func(v: float) -> bool: return v <= limit).size()) / values.size()




## Точка внутри коллизии мира (например, пол под объёмом здания): там граней нет.
func _solid_at(p: Vector3) -> bool:
	var query := PhysicsPointQueryParameters3D.new()
	query.position = p
	query.collision_mask = PhysicsLayers.WORLD
	return not _space.intersect_point(query, 1).is_empty()
