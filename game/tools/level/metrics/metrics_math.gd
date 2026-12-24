class_name MetricsMath
extends RefCounted
## Счёт для скрипта метрик: медиана, перцентиль, связные области сетки.


## Медиана; пустой список — NAN.
static func median(values: Array[float]) -> float:
	return percentile(values, 0.5)


## Перцентиль `q` в [0, 1] с линейной интерполяцией; пустой список — NAN.
static func percentile(values: Array[float], q: float) -> float:
	if values.is_empty():
		return NAN
	var sorted := values.duplicate()
	sorted.sort()
	var at := q * (sorted.size() - 1)
	var lo := floori(at)
	var hi := mini(lo + 1, sorted.size() - 1)
	return lerpf(sorted[lo], sorted[hi], at - lo)


static func min_of(values: Array[float]) -> float:
	return values.min() if not values.is_empty() else NAN


static func max_of(values: Array[float]) -> float:
	return values.max() if not values.is_empty() else NAN


## Связные области граней сетки: `columns` — клетка `Vector2i` → высоты граней в ней (Array of float),
## `step_height` — наибольший перепад между соседями одной области (соседи — по четырём сторонам, в
## клетке может быть несколько граней: этажи). Возвращает области — списки `Vector3i(x, z, k)`, где
## k — номер грани в клетке; порядок обхода повторяем.
static func components(columns: Dictionary, step_height: float) -> Array[Array]:
	var out: Array[Array] = []
	var seen := {}
	var keys := columns.keys()
	keys.sort()
	for cell: Vector2i in keys:
		for k in (columns[cell] as Array).size():
			var start := Vector3i(cell.x, cell.y, k)
			if seen.has(start):
				continue
			var area: Array[Vector3i] = []
			var stack: Array[Vector3i] = [start]
			seen[start] = true
			while not stack.is_empty():
				var c: Vector3i = stack.pop_back()
				area.append(c)
				var h := float(columns[Vector2i(c.x, c.y)][c.z])
				for d: Vector2i in [Vector2i.LEFT, Vector2i.RIGHT, Vector2i.UP, Vector2i.DOWN]:
					var n := Vector2i(c.x, c.y) + d
					var heights: Array = columns.get(n, [])
					for kk in heights.size():
						var key := Vector3i(n.x, n.y, kk)
						if not seen.has(key) and absf(float(heights[kk]) - h) <= step_height:
							seen[key] = true
							stack.append(key)
			out.append(area)
	return out
