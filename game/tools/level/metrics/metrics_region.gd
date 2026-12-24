class_name MetricsRegion
extends RefCounted
## Регион метрик (`level_metrics.gd --region=…`): прямоугольник на плане XZ, края входят. Весь
## уровень — регион без границ (`whole_level()`): с ним метрики считаются как без ключа.
##
## Как каждая метрика ограничивается регионом — `RULES` (строка «Регион» отчёта). Охранник в регионе,
## если внутри любая точка его пути, в том числе на отрезке между узлами (пост — его точка); такой
## охранник считается целиком.

## Правило региона по метрикам: что из уровня идёт в метрику.
const RULES := {
	"m1": "навмеш, обрезанный по региону",
	"m2": "навмеш, обрезанный по региону",
	"m3": "грани поверхности внутри",
	"m4": "грани поверхности внутри",
	"m5": "здания, чья середина пятна внутри",
	"m6": "здания, чья середина пятна внутри",
	"m7": "здания, чья середина пятна внутри",
	"m8": "уступы, чья нижняя грань внутри",
	"m9": "крыши, чья середина внутри; соседняя крыша — любая на уровне",
	"m10": "крыши, чья середина внутри; опора — любая крыша на уровне",
	"m11": "не ограничивается регионом: метрика не считается",
	"m12": "не ограничивается регионом: метрика не считается",
	"m13": "охрана региона (любая точка пути внутри, отрезки между узлами тоже)",
	"m14": "охрана региона (целиком) на навмеш, обрезанный по региону; на малом регионе длинные патрули завышают плотность",
	"m15": "охрана региона (целиком; «в комнате» — по данным) к крытой доле навмеша, обрезанного по региону; на малом регионе длинные патрули искажают отношение",
	"m16": "патрули региона, маршрут целиком",
	"m17": "охрана региона",
	"m18": "патрули региона, маршрут целиком; точка подхода — любой вход уровня",
	"m19": "глаза внутри (посты и точки патрулей региона), клетки навмеша внутри; глаза снаружи у границы не учитываются — у края видимая доля занижена",
	"m20": "клетки навмеша внутри, глаза внутри; глаза снаружи у границы не учитываются — у края тёмные карманы завышены",
	"m21": "грани навмеша внутри",
	"m22": "патрули региона, маршрут целиком",
	"m23": "охрана региона",
	"m24": "места патрулей региона, маршрут целиком; засада — любая грань у маршрута",
}

## Прямоугольник плана: `position` — (x, z) наименьшие, `end` — наибольшие.
var rect: Rect2
## Имя зоны `outdoor.toml`, если регион задан ею; иначе пусто.
var zone := ""
## Весь уровень: границ нет.
var whole := true


static func whole_level() -> MetricsRegion:
	return MetricsRegion.new()


## Регион по двум углам плана (x, z) в любом порядке.
static func from_corners(a: Vector2, b: Vector2) -> MetricsRegion:
	var r := MetricsRegion.new()
	r.rect = Rect2(a.min(b), (a - b).abs())
	r.whole = false
	return r


## Значение ключа `--region`: `x0,z0,x1,z1` (углы в любом порядке) или имя зоны `outdoor.toml` (её
## прямоугольник). `data` — `LevelData.to_dictionary()`. Возвращает `{region, error}`: при ошибке
## `region` — null, `error` — что не так.
static func parse(value: String, data: Dictionary) -> Dictionary:
	var region: MetricsRegion = null
	if value.contains(","):
		region = _parse_corners(value)
		if region == null:
			return _error("регион «%s»: нужно четыре конечных числа x0,z0,x1,z1" % value)
	else:
		region = _zone(value.strip_edges(), data)
		if region == null:
			return _error("регион «%s»: нет такой зоны в outdoor.toml (или нужно x0,z0,x1,z1)" % value)
	if region.rect.size.x <= 0.0 or region.rect.size.y <= 0.0:
		return _error("регион «%s»: у прямоугольника нулевая ширина или длина" % value)
	# Только касание границы уровня — тоже «вне»: в регионе не было бы ни метра уровня.
	if not region.rect.intersects(LevelDataMath.plan_rect((data["level"] as Dictionary)["bounds"])):
		return _error("регион «%s» вне границ уровня" % value)
	return {"region": region, "error": ""}


## Точка `p` внутри (по плану, края входят).
func has(p: Vector3) -> bool:
	return whole or (p.x >= rect.position.x and p.x <= rect.end.x and p.z >= rect.position.y and p.z <= rect.end.y)


## Охранник в регионе: внутри любая точка его пути — узел или точка отрезка между узлами, включая
## отрезок от последнего узла к первому (патруль ходит по кругу). Пост — его точка.
func has_guard(guard: Dictionary) -> bool:
	var points: Array = guard["points"]
	var n := points.size()
	for i in n:
		var a := LevelDataMath.point((points[i] as Dictionary)["position"])
		var b := LevelDataMath.point((points[(i + 1) % n] as Dictionary)["position"])
		if crosses(a, b):
			return true
	return false


## Отрезок `a`–`b` на плане задевает регион (края входят); точка — `a == b`. Отсечение отрезка
## по четырём сторонам (Лян — Барски).
func crosses(a: Vector3, b: Vector3) -> bool:
	if whole or has(a) or has(b):
		return true
	var d := b - a
	var t0 := 0.0
	var t1 := 1.0
	# Стороны: x ≥ min, x ≤ max, z ≥ min, z ≤ max — как p·t ≤ q.
	for side: Array in [[-d.x, a.x - rect.position.x], [d.x, rect.end.x - a.x], [-d.z, a.z - rect.position.y], [d.z, rect.end.y - a.z]]:
		var p := float(side[0])
		var q := float(side[1])
		if is_zero_approx(p):
			if q < 0.0:
				return false
			continue
		var t := q / p
		if p < 0.0:
			t0 = maxf(t0, t)
		else:
			t1 = minf(t1, t)
		if t0 > t1:
			return false
	return true


## Здание в регионе: середина пятна внутри.
func has_building(building: Dictionary) -> bool:
	var c := LevelDataMath.plan_rect(building["footprint"]).get_center()
	return has(Vector3(c.x, 0.0, c.y))


## Данные уровня, где охрана — только охрана региона (копия; данные не меняются). Весь уровень — те
## же данные.
func scope(data: Dictionary) -> Dictionary:
	if whole:
		return data
	var placement := (data["placement"] as Dictionary).duplicate()
	placement["guards"] = (placement["guards"] as Array).filter(has_guard)
	var out := data.duplicate()
	out["placement"] = placement
	return out


## Многоугольник (вершины по кругу) обрезан по прямоугольнику на плане; высота на срезе — по ребру.
## Весь уровень — тот же многоугольник.
func clip(points: PackedVector3Array) -> PackedVector3Array:
	if whole:
		return points
	var out := points
	for side in 4:
		out = _clip_side(out, side)
	return out


## Суффикс имени отчёта: пусто для всего уровня, `_<зона>` или `_<x0>_<z0>_<x1>_<z1>`.
func suffix() -> String:
	if whole:
		return ""
	if zone != "":
		return "_" + zone
	return "_%s_%s_%s_%s" % [_num(rect.position.x), _num(rect.position.y), _num(rect.end.x), _num(rect.end.y)]


## Регион словами для отчёта: «зона yard: x −7.5…4, z −65.5…−53.5».
func describe() -> String:
	if whole:
		return "весь уровень"
	var box := "x %s…%s, z %s…%s" % [_minus(rect.position.x), _minus(rect.end.x), _minus(rect.position.y), _minus(rect.end.y)]
	return "зона %s: %s" % [zone, box] if zone != "" else box


## Регион для JSON: `{rect: [x0, z0, x1, z1], zone}`.
func to_dictionary() -> Dictionary:
	return {"rect": [rect.position.x, rect.position.y, rect.end.x, rect.end.y], "zone": zone}


## Строки отчёта с правилом региона (`region_rule`); весь уровень — те же строки.
static func with_rules(rows: Array[Dictionary], region: MetricsRegion) -> Array[Dictionary]:
	if region.whole:
		return rows
	var out: Array[Dictionary] = []
	for row in rows:
		var copy := row.duplicate()
		copy["region_rule"] = RULES.get(row["id"], "не ограничивается регионом")
		out.append(copy)
	return out


static func _parse_corners(value: String) -> MetricsRegion:
	var parts := value.split(",")
	if parts.size() != 4:
		return null
	var numbers: Array[float] = []
	for part in parts:
		var text := part.strip_edges()
		if not text.is_valid_float() or not is_finite(text.to_float()):
			return null
		numbers.append(text.to_float())
	return from_corners(Vector2(numbers[0], numbers[1]), Vector2(numbers[2], numbers[3]))


static func _zone(id: String, data: Dictionary) -> MetricsRegion:
	for z: Dictionary in (data.get("outdoor", {}) as Dictionary).get("zones", []):
		if z["id"] == id:
			var r := LevelDataMath.plan_rect(z["rect"])
			var region := from_corners(r.position, r.end)
			region.zone = id
			return region
	return null


static func _error(text: String) -> Dictionary:
	return {"region": null, "error": text}


## Отсечение по одной стороне (0 — x ≥ min, 1 — x ≤ max, 2 — z ≥ min, 3 — z ≤ max).
func _clip_side(points: PackedVector3Array, side: int) -> PackedVector3Array:
	var out := PackedVector3Array()
	var n := points.size()
	for i in n:
		var cur := points[i]
		var prev := points[(i + n - 1) % n]
		var dc := _inside_by(cur, side)
		var dp := _inside_by(prev, side)
		if dc * dp < 0.0:
			out.append(prev.lerp(cur, dp / (dp - dc)))
		if dc >= 0.0:
			out.append(cur)
	return out


## Насколько точка внутри по стороне `side` (≥ 0 — внутри).
func _inside_by(p: Vector3, side: int) -> float:
	match side:
		0:
			return p.x - rect.position.x
		1:
			return rect.end.x - p.x
		2:
			return p.z - rect.position.y
	return rect.end.y - p.z


static func _num(x: float) -> String:
	return str(int(x)) if is_equal_approx(x, roundf(x)) else str(snappedf(x, 0.01))


static func _minus(x: float) -> String:
	return _num(x).replace("-", "−")
