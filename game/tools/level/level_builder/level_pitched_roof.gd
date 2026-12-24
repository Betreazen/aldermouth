class_name LevelPitchedRoof
extends RefCounted
## Скатная крыша и люкарны (`[[dormers]]`). Конёк — вдоль длинной стороны пятна на
## `roof.height`, карниз — на отметке верхнего этажа (чердака). Скаты — плиты толщиной стены, в
## скате под люкарной — проём. Люкарна — коробка вокруг окна-входа: лоб с проёмом окна (тот же
## `FacadeLayout`), щёки, верх и задняя стенка над скатом; вынос `depth` внутрь от грани пятна.
## Упрощение: фронтоны — прямоугольники до конька (у тестового киоска их видно над скатами).
##
## Коробки не входят друг в друга (правило `LevelShells`): у входимого здания скат кончается у
## внутренней грани фронтона; у люкарны верх лежит на всю коробку, лоб — на всю ширину под верхом,
## щёки и задняя стенка — за лбом и под верхом.

const G := preload("res://tools/level/level_builder/level_geometry.gd")


## Карниз: отметка верхнего этажа.
static func eave(b: Dictionary) -> float:
	var top := LevelShells.top_index(b)
	for storey: Dictionary in b["levels"]:
		if int(storey["index"]) == top:
			return float(storey["elevation"])
	return float(b["ground"])


## Конёк — `roof.height`.
static func ridge(b: Dictionary) -> float:
	return float((b["roof"] as Dictionary)["height"])


## Конёк вдоль x (пятно не уже по x, чем по z).
static func ridge_along_x(b: Dictionary) -> bool:
	var plan := LevelDataMath.plan_rect(b["footprint"])
	return plan.size.x >= plan.size.y


## Сторона под скатом (карнизная), а не фронтон.
static func is_eave_side(b: Dictionary, side: String) -> bool:
	return (side == "north" or side == "south") == ridge_along_x(b)


static func build(b: Dictionary, openings: Array[Dictionary], parent: Node3D, owner: Node) -> void:
	var t := float((b["shell"] as Dictionary)["wall_thickness"])
	var sides: Array[String] = ["north", "south"]
	if not ridge_along_x(b):
		sides = ["west", "east"]
	var dormers := {}
	for d: Dictionary in b["dormers"]:
		dormers[d["entrance"]] = d
	for side in sides:
		var holes: Array[Rect2] = []
		for e: Dictionary in b["entrances"]:
			if e["side"] == side and dormers.has(e["id"]):
				holes.append(_dormer(b, e, dormers[e["id"]], openings, t, parent, owner))
		_slope(b, side, holes, t, parent, owner)


## Скат стороны `side` без проёмов `holes` (в осях ската: x — вдоль конька, y — по скату от карниза).
static func _slope(b: Dictionary, side: String, holes: Array[Rect2], t: float, parent: Node3D, owner: Node) -> void:
	var plan := LevelDataMath.plan_rect(b["footprint"])
	var along_x := ridge_along_x(b)
	# Фронтоны есть у входимого здания (стены верхнего этажа): скат — между ними.
	var inset := t if b["enterable"] else 0.0
	var u0 := (plan.position.x if along_x else plan.position.y) + inset
	var u1 := (plan.end.x if along_x else plan.end.y) - inset
	var length := _slope_length(b)
	var i := 0
	for piece in G.rect_minus(Rect2(u0, 0.0, u1 - u0, length), holes):
		var u := piece.get_center().x
		var bottom := _on_slope(b, side, u, piece.position.y)
		var top := _on_slope(b, side, u, piece.end.y)
		var block := G.add_slope(parent, "Slope_%s%d" % [side, i], bottom, top, piece.size.x, t, owner)
		G.paint(block, G.KIND_ROOF, (b["roof"] as Dictionary)["surface"])
		i += 1


## Люкарна у окна `e`; возвращает проём в скате под ней (в осях ската).
static func _dormer(b: Dictionary, e: Dictionary, d: Dictionary, openings: Array[Dictionary], t: float, parent: Node3D, owner: Node) -> Rect2:
	var side: String = e["side"]
	var u_c := FacadeLayout.along(side, LevelDataMath.point(e["base"]))
	var half := float(d["width"]) * 0.5
	var depth := float(d["depth"])
	var y0 := eave(b)
	var y1 := y0 + float(d["height"])
	var name := "Dormer_" + String(d["id"]).replace(".", "_")
	# Стены люкарны — до низа верха.
	var wall_top := y1 - t
	# Лоб с проёмом окна — те же записи FacadeLayout, что у стен.
	var holes := LevelShells.wall_holes(openings, side, int(e["level"]))
	var i := 0
	for piece in G.rect_minus(Rect2(u_c - half, y0, 2.0 * half, wall_top - y0), holes):
		_box(b, side, piece.position.x, piece.end.x, 0.0, t, piece.position.y, piece.end.y, parent, "%s_front%d" % [name, i], owner)
		i += 1
	_box(b, side, u_c - half, u_c - half + t, t, depth, y0, wall_top, parent, name + "_cheek_a", owner)
	_box(b, side, u_c + half - t, u_c + half, t, depth, y0, wall_top, parent, name + "_cheek_b", owner)
	_box(b, side, u_c - half, u_c + half, 0.0, depth + t, wall_top, y1, parent, name + "_top", owner)
	var slope_y := y0 + depth * _rise_per_run(b)
	if slope_y < wall_top:
		# Задняя стенка — за выносом, над скатом: закрывает щель между верхом люкарны и скатом.
		_box(b, side, u_c - half, u_c + half, depth, depth + t, slope_y, wall_top, parent, name + "_back", owner)
	var along_slope := depth * _slope_length(b) / _half_span(b)
	return Rect2(u_c - half, 0.0, 2.0 * half, along_slope)


## Коробка в осях стороны: `u` — вдоль стороны, `n` — внутрь от грани пятна, `y` — высота.
static func _box(b: Dictionary, side: String, u0: float, u1: float, n0: float, n1: float, y0: float, y1: float, parent: Node3D, node_name: String, owner: Node) -> void:
	var plan := LevelDataMath.plan_rect(b["footprint"])
	var lo: Vector3
	var hi: Vector3
	match side:
		"north":
			lo = Vector3(u0, y0, plan.position.y + n0)
			hi = Vector3(u1, y1, plan.position.y + n1)
		"south":
			lo = Vector3(u0, y0, plan.end.y - n1)
			hi = Vector3(u1, y1, plan.end.y - n0)
		"west":
			lo = Vector3(plan.position.x + n0, y0, u0)
			hi = Vector3(plan.position.x + n1, y1, u1)
		_:
			lo = Vector3(plan.end.x - n1, y0, u0)
			hi = Vector3(plan.end.x - n0, y1, u1)
	G.paint(G.add_box(parent, node_name, lo, hi, owner), G.KIND_WALL, (b["shell"] as Dictionary)["material"])


## Точка ската стороны `side`: `u` вдоль конька, `s` — расстояние по скату от карниза.
static func _on_slope(b: Dictionary, side: String, u: float, s: float) -> Vector3:
	var plan := LevelDataMath.plan_rect(b["footprint"])
	var length := _slope_length(b)
	var run := s * _half_span(b) / length
	var y := eave(b) + s * (ridge(b) - eave(b)) / length
	match side:
		"north":
			return Vector3(u, y, plan.position.y + run)
		"south":
			return Vector3(u, y, plan.end.y - run)
		"west":
			return Vector3(plan.position.x + run, y, u)
	return Vector3(plan.end.x - run, y, u)


static func _half_span(b: Dictionary) -> float:
	var plan := LevelDataMath.plan_rect(b["footprint"])
	return (plan.size.y if ridge_along_x(b) else plan.size.x) * 0.5


static func _rise_per_run(b: Dictionary) -> float:
	return (ridge(b) - eave(b)) / _half_span(b)


static func _slope_length(b: Dictionary) -> float:
	return Vector2(_half_span(b), ridge(b) - eave(b)).length()
