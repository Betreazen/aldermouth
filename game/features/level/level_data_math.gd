class_name LevelDataMath
extends RefCounted
## Чистые функции над словарём данных уровня (`LevelData.to_dictionary()`): точки, прямоугольники
## плана, слои навигации ключей. Ими пользуются и игра (`PopulationSpawner`), и сборщик уровня, и
## проверки — поэтому они в `features/`, а не в `tools/` (игра не зависит от инструментов).

## Общий слой навигации: всё, кроме запертых дверей.
const GENERAL_LAYER := 1


## Точка `[x, y, z]` данных.
static func point(data: Array) -> Vector3:
	return Vector3(float(data[0]), float(data[1]), float(data[2]))


## Прямоугольник плана `[x, z]` из словаря данных `{min, max}`.
static func plan_rect(data: Dictionary) -> Rect2:
	var lo: Array = data["min"]
	var hi: Array = data["max"]
	return Rect2(float(lo[0]), float(lo[1]), float(hi[0]) - float(lo[0]), float(hi[1]) - float(lo[1]))


## Бит слоя навигации ключа `key_id`: по порядку `[[keys]]`, бит 1 — общий слой, поэтому ключ i —
## бит i + 2 (ключей не больше 31 — правило проверки данных). 0 и ошибка в лог — нет такого ключа
## (проверка данных в ядре такого не пропускает).
static func key_layer(data: Dictionary, key_id: String) -> int:
	var keys: Array = (data["placement"] as Dictionary)["keys"]
	for i in keys.size():
		if (keys[i] as Dictionary)["id"] == key_id:
			return 1 << (i + 1)
	push_error("нет ключа «%s» в placement.toml [[keys]]" % key_id)
	return 0
