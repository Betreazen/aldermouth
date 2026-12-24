class_name FacadeLayout
extends RefCounted
## Проёмы фасада здания — одна функция для оболочки и для видимой стены.
##
## Сборщик оболочки берёт записи со входом (`entrance_id` не пуст) и прорезает коллизию; будущий
## `FacadeSurfaceBuilder` возьмёт все записи и прорежет видимую стену — совпадение по построению.
## Пока стилей фасада нет, декоративных окон тоже нет: записи только по входам из данных.

## Стороны-стены; у входов на `top`/`bottom` прямоугольник — на плане `[x, z]`.
const WALL_SIDES: Array[String] = ["north", "south", "east", "west"]


## Проёмы здания `building` (словарь здания из `LevelData.to_dictionary()`) при стиле `style`
## (словарь стиля из `facade_styles.json`, пока пустой). Запись: `{side, level, rect_min, rect_max,
## insert, entrance_id}`. У стены прямоугольник — в плоскости стены: x — координата вдоль стороны
## (мировой x у north/south, мировой z у east/west), y — высота. У `top`/`bottom` — `[x, z]` плана.
static func openings(building: Dictionary, _style: Dictionary) -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	for entrance: Dictionary in building["entrances"]:
		out.append(_entrance_opening(entrance))
	return out


## Записи `openings` на стороне `side` этажа `level`.
static func on_wall(all: Array[Dictionary], side: String, level: int) -> Array[Dictionary]:
	return all.filter(func(o: Dictionary) -> bool: return o["side"] == side and o["level"] == level)


## Координата вдоль стороны `side` для мировой точки `p`: x у north/south, z у east/west.
static func along(side: String, p: Vector3) -> float:
	return p.x if side == "north" or side == "south" else p.z


static func _entrance_opening(entrance: Dictionary) -> Dictionary:
	var side: String = entrance["side"]
	var base: Array = entrance["base"]
	var size: Array = entrance["size"]
	var half := float(size[0]) * 0.5
	var lo: Vector2
	var hi: Vector2
	if side in WALL_SIDES:
		var u := along(side, Vector3(float(base[0]), float(base[1]), float(base[2])))
		lo = Vector2(u - half, float(base[1]))
		hi = Vector2(u + half, float(base[1]) + float(size[1]))
	else:
		# Люк или выход на крышу: квадрат проёма на плане вокруг середины.
		lo = Vector2(float(base[0]) - half, float(base[2]) - float(size[1]) * 0.5)
		hi = Vector2(float(base[0]) + half, float(base[2]) + float(size[1]) * 0.5)
	return {
		"side": side,
		"level": int(entrance["level"]),
		"rect_min": lo,
		"rect_max": hi,
		"insert": StringName(entrance["kind"]),
		"entrance_id": String(entrance["id"]),
	}
