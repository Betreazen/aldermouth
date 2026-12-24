class_name LevelChecks
extends RefCounted
## Проверки уровня 1–6 и 10. Каждая возвращает список нарушений (пусто — проверка
## прошла), чтобы её можно было проверить и на испорченной копии уровня. Проверки 7–9 (правила
## игрока) — `LevelRouteChecks`. Допуски — из `metrics.toml [checks]` уровня (`LevelCheckWorld`).

## Узлы, которых не должно быть в сцене интерьера: их ставит сборщик или расстановка.
const FORBIDDEN_IN_INTERIOR: Array[String] = [
	"Light3D", "NavigationRegion3D", "NavigationLink3D", "Door", "Ladder", "Guard", "PatrolRoute", "PatrolPoint",
]

## Пустота до крыши: луч ищет перекрытие над ней с этой высоты над кровлей, м.
const VOID_RAY_ABOVE_ROOF := 1.0


## 1. Данные проходят `LevelData.load` без ошибок, материалы-заготовки `[block_materials]` есть.
static func data_loads(dir: String, config: GameConfig) -> Array[String]:
	var level := LevelData.load(dir, config)
	var out: Array[String] = []
	for error in level.errors():
		out.append(error)
	if not level.ok() and out.is_empty():
		out.append("данные не загрузились")
	if level.ok():
		out.append_array(_block_materials_exist(level.to_dictionary()))
	return out


## Материалы-заготовки таблицы `level.toml [block_materials]` есть в `LevelGeometry.BLOCKOUT_DIR`:
## ядро путей Godot не знает, имена файлов проверяются здесь.
static func _block_materials_exist(data: Dictionary) -> Array[String]:
	var out: Array[String] = []
	var table: Dictionary = (data["level"] as Dictionary).get("block_materials", {})
	for kind: String in table:
		var path := LevelGeometry.blockout_path(String(table[kind]))
		if not ResourceLoader.exists(path) or not (load(path) is ShaderMaterial):
			out.append("level.toml: block_materials.%s: нет материала-заготовки (ShaderMaterial) %s" % [kind, path])
	return out


## 2. Хеш входов равен хешу в `build_report.json` собранного уровня.
static func build_is_fresh(w: LevelCheckWorld) -> Array[String]:
	var report := LevelReport.read(w.level_id)
	if report.is_empty():
		return ["нет отчёта сборки %s" % LevelReport.generated_dir(w.level_id)]
	var inputs := LevelReport.inputs(w.level_id, w.data, w.data_dir)
	var actual := LevelReport.input_hash(w.level_id, inputs, w.data_dir)
	if report.get("input_hash", "") != actual:
		return ["сборка устарела: хеш входов %s, в отчёте %s — пересоберите уровень" % [actual.left(12), String(report.get("input_hash", "")).left(12)]]
	return []


## 3. Контракт интерьеров: нет запрещённых узлов, геометрия в пятне и не выше крыши, пол на `floor_y`
## комнат, над пустотами перекрытий нет.
static func interior_contract(w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	for b: Dictionary in w.data["buildings"]:
		if not b.has("interior"):
			continue
		var scene := load(String(b["interior"])) as PackedScene
		if scene == null:
			out.append("%s: нет сцены интерьера %s" % [b["id"], b["interior"]])
			continue
		var root := scene.instantiate() as Node3D
		out.append_array(_interior_nodes(b, root, w))
		root.free()
		out.append_array(_interior_floors(b, w))
	return out


## 4. Точки охраны, облавы, колоколов, разговоров и появления подкреплений — на навмеше.
static func points_on_navmesh(w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	for item: Array in _placement_points(w.data):
		var p: Vector3 = item[1]
		if not w.on_navmesh(p):
			var c := NavigationServer3D.map_get_closest_point(w.map, p)
			out.append("%s %s не на навмеше: ближайшая точка %s в %.2f м" % [item[0], p, c, c.distance_to(p)])
	return out


## 5. Соседние точки патруля связаны путём (со слоем ключа охранника); от подкрепления есть путь к
## задаче; связь запертой двери — только на слое её ключа, незапертой — на общем.
static func patrols_connected(w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	var placement: Dictionary = w.data["placement"]
	for g: Dictionary in placement["guards"]:
		var layers := LevelDataMath.GENERAL_LAYER
		if g.has("carries_key"):
			layers |= LevelDataMath.key_layer(w.data, g["carries_key"])
		var points: Array = g["points"]
		for i in points.size() if points.size() > 1 else 0:
			var a := LevelDataMath.point((points[i] as Dictionary)["position"])
			var b := LevelDataMath.point((points[(i + 1) % points.size()] as Dictionary)["position"])
			if not w.reaches(a, b, layers):
				out.append("охранник %s: нет пути от точки %d %s к следующей %s" % [g["id"], i, a, b])
	for bell: Dictionary in placement["bells"]:
		for r: Dictionary in bell["reinforcements"]:
			var spawn := LevelDataMath.point(r["spawn"])
			var goals: Array[Vector3] = [LevelDataMath.point(bell["position"])]
			if r["task"] == "search":
				goals.clear()
				for sp: Dictionary in placement["search_points"]:
					goals.append(LevelDataMath.point(sp["position"]))
			if not goals.any(func(goal: Vector3) -> bool: return w.reaches(spawn, goal, LevelDataMath.GENERAL_LAYER)):
				out.append("колокол %s: от подкрепления %s нет пути к задаче %s" % [bell["id"], spawn, r["task"]])
	for door in w.doors():
		var link := door.get_node(^"Link") as NavigationLink3D
		var expected := LevelDataMath.key_layer(w.data, door.key) if not door.key.is_empty() else LevelDataMath.GENERAL_LAYER
		if link.navigation_layers != expected:
			out.append("дверь %s: слои связи %d вместо %d" % [door.content_id, link.navigation_layers, expected])
	return out


## 6. Каждая дверь стоит в проёме стены: в проёме и с обеих сторон тело помещается, по бокам — стена.
static func doors_in_openings(w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	for door in w.doors():
		var link := door.get_node(^"Link") as NavigationLink3D
		var a := link.start_position
		var b := link.end_position
		var center := (a + b) * 0.5
		var facing := (b - a).normalized()
		var along := Vector3(facing.z, 0.0, -facing.x)
		var skip: Array[RID] = [door.get_rid()]
		if not w.fits(center, false, skip):
			out.append("дверь %s: в проёме %s тело не помещается — двери нет проёма" % [door.content_id, center])
		for side: Vector3 in [a, b]:
			if not w.fits(side, false, skip):
				out.append("дверь %s: со стороны %s не встать" % [door.content_id, side])
		for s: float in [-1.0, 1.0]:
			var jamb := center + along * s * (door.size.x * 0.5 + w.jamb_probe) + Vector3.UP * door.size.y * 0.5
			var query := PhysicsPointQueryParameters3D.new()
			query.position = jamb
			query.collision_mask = PhysicsLayers.WORLD
			query.exclude = skip
			if w.world.get_world_3d().direct_space_state.intersect_point(query, 1).is_empty():
				out.append("дверь %s: сбоку %s нет стены" % [door.content_id, jamb])
	return out


## Точки замера кадра (`metrics.toml [[perf_points]]`) не внутри сплошной геометрии: камера
## на высоте глаз не в коллизии мира, тело игрока стоя помещается в точке. Уникальность id и границы
## уровня проверяет ядро (проверка 1).
static func perf_points_clear(w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	var space := w.world.get_world_3d().direct_space_state
	for point: Dictionary in (w.data["metrics"] as Dictionary)["perf_points"]:
		var feet := LevelDataMath.point(point["position"])
		var eye := feet + Vector3.UP * w.eye_height
		var query := PhysicsPointQueryParameters3D.new()
		query.position = eye
		query.collision_mask = PhysicsLayers.WORLD
		if not space.intersect_point(query, 1).is_empty():
			out.append("точка замера %s: камера %s внутри геометрии" % [point["id"], eye])
		elif not w.fits(feet, false):
			out.append("точка замера %s: тело игрока не помещается в %s" % [point["id"], feet])
	return out


## 10. Навмеш не заходит в окна-входы, лазы, люки и воду: ближайшая к точкам сетки над запретным
## объёмом точка навмеша не лежит внутри него.
static func navmesh_avoids_openings(w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	for zone: Array in forbidden_boxes(w):
		var box: AABB = zone[1]
		var hit := Vector3.INF
		for fx in w.sample_fractions:
			for fz in w.sample_fractions:
				var probe := box.position + Vector3(box.size.x * fx, box.size.y * 0.5, box.size.z * fz)
				var c := NavigationServer3D.map_get_closest_point(w.map, probe)
				if box.has_point(c):
					hit = c
		if hit != Vector3.INF:
			out.append("навмеш заходит в %s у %s" % [zone[0], hit])
	return out


static func _interior_nodes(b: Dictionary, root: Node3D, w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	var plan := LevelDataMath.plan_rect(b["footprint"])
	var ground := float(b["ground"])
	var ceiling := float((b["roof"] as Dictionary)["height"])
	for storey: Dictionary in b["levels"]:
		ceiling = maxf(ceiling, float(storey["elevation"]) + float(storey["height"]))
	var bounds := AABB(Vector3(-w.floor_tolerance, -INF, -w.floor_tolerance), Vector3(plan.size.x, INF, plan.size.y) + Vector3.ONE * 2.0 * w.floor_tolerance)
	for node in root.find_children("*", "", true, false):
		for kind in FORBIDDEN_IN_INTERIOR:
			if node.is_class(kind) or (node.get_script() != null and (node.get_script() as Script).get_global_name() == kind):
				out.append("%s: в интерьере узел %s (%s)" % [b["id"], root.get_path_to(node), kind])
		var size: Variant = node.get(&"size")
		if node is StaticBody3D and size is Vector3:
			var box := _local_transform(node as Node3D, root) * AABB(Vector3(-size.x * 0.5, 0.0, -size.z * 0.5), size)
			var inside := box.position.x >= bounds.position.x and box.end.x <= bounds.end.x and box.position.z >= bounds.position.z and box.end.z <= bounds.end.z
			if not inside or box.end.y > ceiling - ground + w.floor_tolerance:
				out.append("%s: %s за пятном здания или выше крыши (%s)" % [b["id"], root.get_path_to(node), box])
	return out


## Пол комнат на `floor_y` (большинство точек сетки `sample_fractions` вне пустот) и пустоты без перекрытий.
static func _interior_floors(b: Dictionary, w: LevelCheckWorld) -> Array[String]:
	var out: Array[String] = []
	for r: Dictionary in b["rooms"]:
		var rect := LevelDataMath.plan_rect(r["rect"])
		var floor_y := float(r["floor_y"])
		var hits := 0
		var samples := 0
		for fx in w.sample_fractions:
			for fz in w.sample_fractions:
				var p := Vector3(rect.position.x + rect.size.x * fx, floor_y, rect.position.y + rect.size.y * fz)
				if _in_void(b, int(r["level"]), p):
					continue
				samples += 1
				var y := w.floor_below(p + Vector3.UP * w.navmesh_tolerance, 2.0 * w.navmesh_tolerance)
				hits += int(not is_nan(y) and absf(y - floor_y) <= w.floor_tolerance)
		if samples > 0 and hits * 2 < samples:
			out.append("%s: пол не на floor_y %.2f (%d из %d точек)" % [r["id"], floor_y, hits, samples])
	for v: Dictionary in b["voids"]:
		var c := LevelDataMath.plan_rect(v["rect"]).get_center()
		var from_floor := _storey_elevation(b, int(v["from_level"]))
		var start := _void_ray_start(b, int(v["to_level"]), w)
		if is_nan(start):
			var problem := "%s: to_level %d — нет такого этажа и это не крыша (верхний этаж %d)" % [v["id"], int(v["to_level"]), LevelShells.top_index(b)]
			push_error(problem)
			out.append(problem)
			continue
		var y := w.floor_below(Vector3(c.x, start, c.y), start - from_floor + w.navmesh_tolerance)
		if is_nan(y) or absf(y - from_floor) > w.floor_tolerance:
			out.append("%s: над пустотой первое перекрытие на %.2f, а не на полу этажа %d (%.2f)" % [v["id"], y, int(v["from_level"]), from_floor])
	return out


static func _in_void(b: Dictionary, level: int, p: Vector3) -> bool:
	for v: Dictionary in b["voids"]:
		if level > int(v["from_level"]) and level <= int(v["to_level"]) and LevelDataMath.plan_rect(v["rect"]).has_point(Vector2(p.x, p.z)):
			return true
	return false


## Высота, с которой луч ищет перекрытие над пустотой до этажа `to_level`: из-под плиты над этим
## этажом (плита не толще стены здания — контракт перекрытий `LevelOccluders`), под сплошной крышей — из-под крыши.
## Пустота до крыши (`to_level` — над верхним этажом) прорезает кровлю: луч идёт сверху. Другой
## `to_level` — ошибка данных: NAN.
static func _void_ray_start(b: Dictionary, to_level: int, w: LevelCheckWorld) -> float:
	for storey: Dictionary in b["levels"]:
		if int(storey["index"]) == to_level:
			var ceiling := float(storey["elevation"]) + float(storey["height"])
			return ceiling - float((b["shell"] as Dictionary)["wall_thickness"]) - w.floor_tolerance
	if to_level == LevelShells.top_index(b) + 1:
		return float((b["roof"] as Dictionary)["height"]) + VOID_RAY_ABOVE_ROOF
	return NAN


static func _storey_elevation(b: Dictionary, index: int) -> float:
	for storey: Dictionary in b["levels"]:
		if int(storey["index"]) == index:
			return float(storey["elevation"])
	return NAN


static func _local_transform(node: Node3D, root: Node3D) -> Transform3D:
	var xform := Transform3D.IDENTITY
	var current: Node = node
	while current != root and current is Node3D:
		xform = (current as Node3D).transform * xform
		current = current.get_parent()
	return xform


## Точки расстановки для проверки 4: [подпись, точка].
static func _placement_points(data: Dictionary) -> Array[Array]:
	var placement: Dictionary = data["placement"]
	var out: Array[Array] = []
	for g: Dictionary in placement["guards"]:
		for p: Dictionary in g["points"]:
			out.append(["охранник %s" % g["id"], LevelDataMath.point(p["position"])])
	for sp: Dictionary in placement["search_points"]:
		out.append(["точка облавы %s" % sp["id"], LevelDataMath.point(sp["position"])])
	for bell: Dictionary in placement["bells"]:
		out.append(["колокол %s" % bell["id"], LevelDataMath.point(bell["position"])])
		for r: Dictionary in bell["reinforcements"]:
			out.append(["подкрепление колокола %s" % bell["id"], LevelDataMath.point(r["spawn"])])
	for c: Dictionary in placement["conversations"]:
		out.append(["разговор %s" % c["id"], LevelDataMath.point(c["meet_point"])])
	return out


## Объёмы, куда навмеш заходить не должен: [подпись, AABB].
static func forbidden_boxes(w: LevelCheckWorld) -> Array[Array]:
	var out: Array[Array] = []
	var tol := w.navmesh_tolerance
	for b: Dictionary in w.data["buildings"]:
		var t := float((b["shell"] as Dictionary)["wall_thickness"])
		for e: Dictionary in b["entrances"]:
			if not e["kind"] in ["window", "crawl", "hatch"]:
				continue
			var base := LevelDataMath.point(e["base"])
			var size: Array = e["size"]
			var out_dir := LevelShells.outward(e["side"])
			var box: AABB
			if out_dir == Vector3.ZERO:
				box = AABB(base - Vector3(float(size[0]), tol, float(size[1])) * 0.5, Vector3(float(size[0]), 2.0 * tol, float(size[1])))
			else:
				# Ниша проёма: толщина стены внутрь от грани, от подоконника (с допуском вниз) до верха проёма.
				var along := Vector3(absf(out_dir.z), 0.0, absf(out_dir.x)) * float(size[0])
				box = AABB(base - along * 0.5 - out_dir * t - Vector3(0.0, tol, 0.0), Vector3.ZERO)
				box = box.expand(base + along * 0.5 + Vector3.UP * float(size[1]))
			out.append(["%s %s" % [e["kind"], e["id"]], box])
	var floors := {}
	for b: Dictionary in w.data["buildings"]:
		for r: Dictionary in b["rooms"]:
			floors[r["id"]] = float(r["floor_y"])
	for zone: Dictionary in (w.data["outdoor"] as Dictionary)["zones"]:
		floors[zone["id"]] = float(zone["elevation"])
	for h: Dictionary in (w.data["outdoor"] as Dictionary)["hatches"]:
		var p := LevelDataMath.point(h["position"])
		var size: Array = h["size"]
		var low := float(floors.get(h["leads_to"], p.y)) - tol
		out.append(["люк %s" % h["id"], AABB(Vector3(p.x - float(size[0]) * 0.5, low, p.z - float(size[1]) * 0.5), Vector3(float(size[0]), p.y + tol - low, float(size[1])))])
	for pool in LevelNavigation.all_water(w.data):
		var rect := LevelDataMath.plan_rect(pool["rect"])
		var bottom := float(pool["surface_y"]) - float(pool["depth"]) - tol
		out.append(["вода %s" % pool["id"], AABB(Vector3(rect.position.x, bottom, rect.position.y), Vector3(rect.size.x, float(pool["surface_y"]) + tol - bottom, rect.size.y))])
	return out
