class_name LevelRouteChecks
extends RefCounted
## Проверки уровня 7–9 по правилам игрока: пути `routes.toml`, достижимость входов,
## укрытие цели. Перемещения — решатель ядра (`TraversalSolver`: `find_mantle`, `plan_blink`,
## `body_fits`); ходьба — навмеш общего слоя (игрок ходит везде, где охрана, и ключей у него нет).
##
## Упрощение: «достижимо от старта» — навмеш от старта плюс концы прошедших путей `routes.toml`,
## чьё начало достижимо. Полного перебора перемещений игрока нет: пути, которых нет в данных, не
## ищутся — недостающий путь к входу дальше добавляет в `routes.toml`.

## Число высот в прыжке (вис) и прицелов телепорта — `metrics.toml [checks]` (hang_samples,
## blink_aim_steps). Прицел телепорта — как игрок целится в край: в точку прибытия и ниже неё по
## грани, с шагом в долю роста глаз.


## 8. Пути `routes.toml` проходимы, линии взгляда выполнены.
static func routes_pass(w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	var routes: Dictionary = w.data["routes"]
	for r: Dictionary in routes["routes"]:
		var at := LevelDataMath.point(r["from"])
		var steps: Array = r["steps"]
		for i in steps.size():
			var step: Dictionary = steps[i]
			var to := LevelDataMath.point(step["to"])
			var problem := step_problem(w, String(step["kind"]), at, to)
			if not problem.is_empty():
				out.append("путь %s, шаг %d (%s %s → %s): %s" % [r["id"], i, step["kind"], at, to, problem])
			at = to
	for s: Dictionary in routes["sightlines"]:
		var from := LevelDataMath.point(s["from"])
		var to := LevelDataMath.point(s["to"])
		var seen := w.ray(from, to).is_empty()
		if seen != bool(s["visible"]):
			out.append("линия взгляда %s → %s: %s, а должна быть %s" % [from, to, "видна" if seen else "закрыта", "видна" if s["visible"] else "закрыта"])
	return out


## Почему шаг пути не проходится; пустая строка — проходится.
static func step_problem(w: LevelCheckWorld, kind: String, at: Vector3, to: Vector3) -> String:
	var flat := Vector3(to.x - at.x, 0.0, to.z - at.z)
	match kind:
		"walk":
			return "" if w.reaches(at, to, LevelDataMath.GENERAL_LAYER) else "нет пути по навмешу"
		"mantle":
			return _ledge_problem(w, w.traversal.find_mantle(w.world, at, flat, 0.0, []), to)
		"jump":
			# Прыжок берёт край не выше вершины прыжка (player.toml: jump_velocity, gravity).
			if to.y - at.y > w.jump_apex:
				return "край на %.2f м выше вершины прыжка %.2f м" % [to.y - at.y, w.jump_apex]
			return _ledge_problem(w, w.traversal.find_mantle(w.world, at, flat, 0.0, []), to)
		"hang":
			for i in range(1, w.hang_samples + 1):
				var lifted := at + Vector3.UP * w.jump_apex * i / w.hang_samples
				var ledge := w.traversal.find_mantle(w.world, lifted, flat, 0.0, [])
				if _ledge_problem(w, ledge, to).is_empty():
					return ""
			return "в прыжке край не ловится"
		"blink":
			return _blink_problem(w, at, to)
		"drop":
			if to.y >= at.y:
				return "спуск не вниз"
			return "" if w.fits(to, true) and not is_nan(w.floor_below(to + Vector3.UP * w.route_reach, 2.0 * w.route_reach)) else "внизу не встать"
		"crawl":
			return "" if w.fits(to, true) and w.fits((at + to) * 0.5, true) else "в приседе не пролезть"
		"ladder":
			return _ladder_problem(w, at, to)
	return "неизвестный вид шага"


## 7. Каждый вход достижим по правилам игрока из точки, достижимой от старта.
static func entrances_reachable(w: LevelCheckWorld) -> Array[String]:
	var places := reachable_places(w)
	var out: Array[String] = []
	for b: Dictionary in w.data["buildings"]:
		for e: Dictionary in b["entrances"]:
			if not entrance_reachable(w, b, e, places):
				out.append("вход %s (%s) недостижим" % [e["id"], e["kind"]])
	return out


## 9. Укрытие цели: путь цели с её ключом до комнаты укрытия и не меньше двух путей игрока внутрь.
static func refuges_sound(w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	var placement: Dictionary = w.data["placement"]
	var places := reachable_places(w)
	for refuge: Dictionary in placement["refuges"]:
		var room := w.room(refuge["room"])
		var inside := _room_point(room)
		for g: Dictionary in placement["guards"]:
			if g.get("refuge", "") != refuge["id"]:
				continue
			var layers := LevelDataMath.GENERAL_LAYER
			if g.has("carries_key"):
				layers |= LevelDataMath.key_layer(w.data, g["carries_key"])
			var post := LevelDataMath.point(((g["points"] as Array)[0] as Dictionary)["position"])
			if not w.reaches(post, inside, layers):
				out.append("укрытие %s: у цели %s нет пути с ключом" % [refuge["id"], g["id"]])
		var b := w.building(room["building"])
		var ways := 0
		for e: Dictionary in b["entrances"]:
			if e["id"] in (refuge["entrances"] as Array) and entrance_reachable(w, b, e, places):
				ways += 1
		for door in w.doors():
			if door.content_id == refuge["door"] and _door_outside_reachable(w, door, LevelDataMath.plan_rect(room["rect"])):
				ways += 1
		if ways < 2:
			out.append("укрытие %s: путей игрока внутрь %d, нужно не меньше двух" % [refuge["id"], ways])
	return out


## Концы прошедших путей, чьё начало достижимо от старта (навмешем или концом другого такого пути).
static func reachable_places(w: LevelCheckWorld) -> Array[Vector3]:
	var places: Array[Vector3] = []
	var routes: Array = (w.data["routes"] as Dictionary)["routes"]
	var done := {}
	var changed := true
	while changed:
		changed = false
		for r: Dictionary in routes:
			if done.has(r["id"]):
				continue
			var from := LevelDataMath.point(r["from"])
			if not (w.reaches(w.start_position(), from, LevelDataMath.GENERAL_LAYER) or _near_any(from, places, w.route_reach)):
				continue
			done[r["id"]] = true
			changed = true
			var at := from
			for step: Dictionary in r["steps"]:
				var to := LevelDataMath.point(step["to"])
				if not step_problem(w, String(step["kind"]), at, to).is_empty():
					break
				places.append(to)
				at = to
	return places


## Вход достижим: конец пути у порога или подход с пола снаружи или изнутри по правилам игрока.
static func entrance_reachable(w: LevelCheckWorld, b: Dictionary, e: Dictionary, places: Array[Vector3]) -> bool:
	var out_dir := LevelShells.outward(e["side"])
	var t := float((b["shell"] as Dictionary)["wall_thickness"])
	var base := LevelDataMath.point(e["base"])
	var threshold := base - out_dir * t * 0.5
	if _near_any(threshold, places, w.route_reach):
		return true
	if out_dir == Vector3.ZERO:
		return false  # люки и выходы на крышу — только путями routes.toml
	var crouch: bool = e["kind"] in ["window", "crawl"]
	if not w.fits(threshold, crouch, w.door_rids()):
		return false
	var reach := t * 0.5 + 2.0 * w.body_radius
	for dir: Vector3 in [out_dir, -out_dir]:
		var approach := threshold + dir * reach
		var depth := base.y - float((w.data["level"] as Dictionary)["base_y"]) + w.route_reach
		var floor_y := w.floor_below(approach + Vector3.UP * w.route_reach, depth)
		if is_nan(floor_y):
			continue
		var feet := Vector3(approach.x, floor_y, approach.z)
		if not (w.reaches(w.start_position(), feet, LevelDataMath.GENERAL_LAYER) or _near_any(feet, places, w.route_reach)):
			continue
		if absf(base.y - floor_y) <= w.route_reach:
			return true
		var ledge := w.traversal.find_mantle(w.world, feet, -dir, 0.0, [])
		if ledge != null and absf(ledge.top_feet.y - base.y) <= w.route_reach:
			return true
	return false


## Телепорт приводит в `to` (стоя или висом на краю с подъёмом туда) хотя бы при одном прицеле:
## в саму точку или ниже по грани — так игрок целится в край уступа или подоконника.
static func _blink_problem(w: LevelCheckWorld, at: Vector3, to: Vector3) -> String:
	var eye := at + Vector3.UP * w.eye_height
	var landed := "телепорт невозможен"
	for i in w.blink_aim_steps + 1:
		var aim := to - Vector3.UP * w.eye_height * i / w.blink_aim_steps
		var plan := w.traversal.plan_blink(w.world, at, eye, (aim - eye).normalized(), w.door_rids())
		if plan == null:
			continue
		if plan.feet.distance_to(to) <= w.route_reach:
			return ""
		if plan.ledge != null and plan.ledge.top_feet.distance_to(to) <= w.route_reach:
			return ""
		landed = "телепорт приводит в %s" % plan.feet
	return landed


static func _ledge_problem(w: LevelCheckWorld, ledge: LedgeView, to: Vector3) -> String:
	if ledge == null:
		return "края нет"
	if ledge.top_feet.distance_to(to) > w.route_reach:
		return "край приводит в %s" % ledge.top_feet
	return ""


## Лестница руками, у которой один конец у начала шага, другой — на высоте конца, и наверху/внизу
## можно встать.
static func _ladder_problem(w: LevelCheckWorld, at: Vector3, to: Vector3) -> String:
	for ladder in w.ladders():
		for ends: Array in [[ladder.bottom, ladder.top], [ladder.top, ladder.bottom]]:
			var near: Vector3 = ends[0]
			var far: Vector3 = ends[1]
			if near.distance_to(at) <= w.route_reach and absf(far.y - to.y) <= w.route_reach and Vector2(far.x - to.x, far.z - to.z).length() <= w.route_reach:
				return "" if w.fits(to, true) else "у конца лестницы не встать"
	return "нет лестницы между концами шага"


static func _door_outside_reachable(w: LevelCheckWorld, door: Door, room_rect: Rect2) -> bool:
	var link := door.get_node(^"Link") as NavigationLink3D
	for end: Vector3 in [link.start_position, link.end_position]:
		if not room_rect.has_point(Vector2(end.x, end.z)):
			return w.reaches(w.start_position(), end, LevelDataMath.GENERAL_LAYER)
	return false


static func _room_point(room: Dictionary) -> Vector3:
	var c := LevelDataMath.plan_rect(room["rect"]).get_center()
	return Vector3(c.x, float(room["floor_y"]), c.y)


static func _near_any(p: Vector3, places: Array[Vector3], reach: float) -> bool:
	return places.any(func(q: Vector3) -> bool: return q.distance_to(p) <= reach)
