class_name MetricsReport
extends RefCounted
## Отчёт метрик уровня: записи метрик, сравнение с коридорами `metrics.toml` и вывод в
## `reports/levels/<id>_metrics.json` и `.md`. Метрики вне коридора — повод посмотреть, а не ошибка.

const REPORTS_DIR := "res://reports/levels/"
## Названия метрик и единицы.
const NAMES := {
	"m1": ["Проходимая для охраны площадь", "м²"],
	"m2": ["Доля площади выше улицы", "доля"],
	"m3": ["Доля поверхностей только для игрока", "доля"],
	"m4": ["Перепад высот (p5–p95)", "м"],
	"m5": ["Этажей во входимом здании (медиана)", "этажей"],
	"m6": ["Входов на здание (медиана)", "входов"],
	"m7": ["Типов входов на здание (наименьшее)", "типов"],
	"m8": ["Высота уступа (медиана)", "м"],
	"m9": ["Разрыв между крышами одной высоты (медиана)", "м"],
	"m10": ["Шаг опор телепорта на крышах (наибольший, по plan_blink)", "м"],
	"m11": ["Независимых подходов к цели", "подходов"],
	"m12": ["Развилок на 100 м пути", "развилок"],
	"m13": ["Охрана на старте", "охранников"],
	"m14": ["Плотность охраны", "на 1000 м²"],
	"m15": ["Охрана под крышей к крытой доле площади", "отношение"],
	"m16": ["Длина патрульного маршрута (медиана)", "м"],
	"m17": ["Доля постов", "доля"],
	"m18": ["Окно патруля (медиана)", "с"],
	"m19": ["Видимая доля площади (герой стоит; посты и патрули)", "доля"],
	"m20": ["Тёмный карман (медиана)", "м²"],
	"m21": ["Доля площади у полного укрытия", "доля"],
	"m22": ["Наибольший разрыв укрытий вдоль патрулей", "м"],
	"m23": ["Охранников, смотрящих в спину, в одной зоне (наибольшее)", "охранников"],
	"m24": ["Доля зон с патрулём, где есть засада сверху", "доля"],
}
## Метрики, которые скрипт не считает (граф зон — не).
const ZONE_GRAPH_NOTE := "не считается: граф зон не входит в скрипт; к приёмке нужен — отдельным шагом"
const NOT_COMPUTED := {"m11": ZONE_GRAPH_NOTE, "m12": ZONE_GRAPH_NOTE}
## Ключ подробностей: метрика не определена до конца (например, крыша без опоры у М10) — коридор не
## пройден, каким бы ни было значение.
const CORRIDOR_FAIL := "corridor_fail"


## Запись метрики: id, значение (NAN — нечего считать), подробности.
static func entry(id: String, value: float, details: Dictionary) -> Dictionary:
	return {"id": id, "value": value, "details": details}


## Записи «не считается» для `NOT_COMPUTED`.
static func not_computed() -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	for id: String in NOT_COMPUTED:
		out.append({"id": id, "value": NAN, "details": {"note": NOT_COMPUTED[id]}})
	return out


## Записи по порядку М1…М24 с названием, единицей, коридором и признаком «в коридоре».
static func with_corridors(entries: Array[Dictionary], metrics: Dictionary) -> Array[Dictionary]:
	var corridors := {}
	for c: Dictionary in metrics["corridors"]:
		corridors[c["metric"]] = [float(c["min"]), float(c["max"])]
	var by_id := {}
	for e in entries:
		by_id[e["id"]] = e
	var out: Array[Dictionary] = []
	for id: String in NAMES:
		var e: Dictionary = by_id.get(id, entry(id, NAN, {"note": "не посчитано"})).duplicate()
		e["name"] = NAMES[id][0]
		e["unit"] = NAMES[id][1]
		e["in_corridor"] = null
		if corridors.has(id):
			var c: Array = corridors[id]
			e["corridor"] = c
			if (e["details"] as Dictionary).has(CORRIDOR_FAIL):
				e["in_corridor"] = false
			elif not is_nan(float(e["value"])):
				e["in_corridor"] = float(e["value"]) >= c[0] and float(e["value"]) <= c[1]
		out.append(e)
	return out


## Пишет `<id>_metrics.json` и `.md` в `dir`; возвращает код ошибки записи. С регионом — файлы
## `<id>_metrics<суффикс региона>` (полный отчёт не перезаписывается) и регион в обоих.
static func write(level_id: String, rows: Array[Dictionary], dir: String = REPORTS_DIR, region: MetricsRegion = null) -> Error:
	DirAccess.make_dir_recursive_absolute(dir)
	var stem := dir + level_id + "_metrics" + (region.suffix() if region != null else "")
	var json := FileAccess.open(stem + ".json", FileAccess.WRITE)
	if json == null:
		return FileAccess.get_open_error()
	var plain: Array = []
	for row in rows:
		plain.append(plain_json(row))
	var report := {"level_id": level_id}
	if region != null and not region.whole:
		report["region"] = plain_json(region.to_dictionary())
	report["metrics"] = plain
	json.store_string(JSON.stringify(report, "  ", false) + "\n")
	json.close()
	var md := FileAccess.open(stem + ".md", FileAccess.WRITE)
	if md == null:
		return FileAccess.get_open_error()
	md.store_string(markdown(level_id, rows, region))
	md.close()
	return OK


## Таблица «метрика — значение — коридор — в коридоре или нет»; с регионом — и как метрика им
## ограничена (`region_rule`).
static func markdown(level_id: String, rows: Array[Dictionary], region: MetricsRegion = null) -> String:
	var scoped := region != null and not region.whole
	var lines: Array[String] = ["# Метрики уровня %s" % level_id, ""]
	if scoped:
		lines.append_array(["Регион: %s." % region.describe(), ""])
	lines.append_array([
		"| # | Метрика | Значение | Коридор | В коридоре |" + (" Регион |" if scoped else ""),
		"|---|---|---|---|---|" + ("---|" if scoped else ""),
	])
	for row in rows:
		var value := "—" if is_nan(float(row["value"])) else "%s %s" % [_number(float(row["value"])), row["unit"]]
		var corridor := "нет"
		if row.has("corridor"):
			corridor = "%s–%s" % [_number(float(row["corridor"][0])), _number(float(row["corridor"][1]))]
		var verdict := "—"
		if row["in_corridor"] != null:
			verdict = "да" if row["in_corridor"] else "**нет**"
		var note: String = (row["details"] as Dictionary).get("note", "")
		var line := "| %s | %s%s | %s | %s | %s |" % [String(row["id"]).to_upper().replace("M", "М"), row["name"], " (%s)" % note if note != "" else "", value, corridor, verdict]
		if scoped:
			line += " %s |" % row.get("region_rule", "")
		lines.append(line)
	return "\n".join(lines) + "\n"


static func _number(x: float) -> String:
	return str(snappedf(x, 0.01))


## Значение для JSON: числа округлены до тысячных, NAN и бесконечность — `null` (в JSON их нет),
## словари и списки — рекурсивно.
static func plain_json(value: Variant) -> Variant:
	match typeof(value):
		TYPE_FLOAT:
			var x := float(value)
			return null if is_nan(x) or is_inf(x) else snappedf(x, 0.001)
		TYPE_DICTIONARY:
			var out := {}
			for key: Variant in value:
				out[key] = plain_json(value[key])
			return out
		TYPE_ARRAY:
			var out: Array = []
			for item: Variant in value:
				out.append(plain_json(item))
			return out
	return value
