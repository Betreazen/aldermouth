extends RefCounted
## Вариант F «kit_original»: здания из нашего фасадного кита (assets/kit_original).
##
## Сетка кита 2 × 3 м. Лицо модуля смотрит в −Z, тело стены уходит в +Z (0…0.4), origin — нижний
## «левый» угол (меньший X модуля) на плоскости стены. Снаружи +X модуля идёт справа налево, поэтому
## грань обходится от её правого (для зрителя) края, а базис модуля — (−right, up, −normal).
##
## Правила подгонки те же, что у вариантов C–E (art_variant_builder.gd):
## - плоскость стены — грань коробки уровня, тело стены и откосы уходят внутрь; оболочка утоплена
##   на SHELL_INSET; число модулей на грани округляется, остаток раздаётся растяжением по ширине;
## - наружу деталь выступает не больше MAX_OUTWARD, глубокие детали (карнизы, ступень двери)
##   сжимаются по нормали; эркеры, балконы, выносы этажей, кран-балки, мостики и трубы стоят только на
##   скатных задниках и на гранях из DEEP_SIDES, куда не ведут маршруты, и не ниже HEAD_CLEARANCE;
## - плоские кровли маршрутов остаются плоскими: карниз стоит вровень с кровлей, этажи сжимаются
##   под него, щель между карнизом и оболочкой закрывает «шапка» оболочки (cap_height);
## - скатные задники (дома над каналом, восточные склады) режутся на «лэнды» по 6 м: у каждого
##   фронтон на фасаде, шиферная кровля с коньком поперёк фасада и трубы на коньке.

const Layout := preload("res://levels/harbor_district/tools/harbor_layout.gd")

const KIT := "res://assets/kit_original/kit_original.glb"
const MODULE := 2.0
const STOREY := 3.0
## Ширина фронтона кита и «лэнда» задника (три модуля).
const LAND := 6.0
const CELLS_PER_LAND := 3
const SHELL_INSET := 0.42
const MAX_OUTWARD := 0.25
## Верх карниза на 1 см ниже кровли (иначе мерцает с «шапкой»). «Шапка» оболочки — от кровли вниз до
## верха стены и ещё на CAP_OVERLAP ниже, чтобы не было щели.
const CORNICE_GAP := 0.01
const CAP_OVERLAP := 0.02
## Конёк над верхом стены (kit_params: plate_h + half_span · tan 55°) и опора трубы на щипце.
const RIDGE := 4.43
const CROWSTEP_CHIMNEY := 4.1
const CHIMNEY_SINK := 0.6
const CHIMNEY_HALF_WIDTH := 0.8
const CHIMNEY_HALF_DEPTH := 0.36
## Низ эркера (консоли) и балкона не ниже этой высоты: под ними проходят охрана и игрок.
const HEAD_CLEARANCE := 2.2
## Чугунная колонна стоит перед стеной на 0.48 м: утапливаем её в стену (пилястра).
const COLUMN_SETBACK := 0.23
## Высота верха водосточной воронки под карнизом или свесом.
const HOPPER_DROP := 0.5
## Труба на складах идёт чуть ниже линии этого этажа.
const PIPE_LEVEL := 1
const PIPE_DROP := 0.15
## Восточные склады: мостики на уровне третьего этажа между погрузочными дверями этих лэндов.
const CATWALK_LANDS: Array[int] = [2, 7, 12]
const CATWALK_LEVEL := 2

## Грани плоских зданий, где разрешены глубокие детали: туда не ведут маршруты, рывки и кромки
## забирания (ROUTES в tests/harbor_level_tests.gd). Скатные задники разрешены целиком.
const DEEP_SIDES := {
	"Tenement": ["west"], # набережная канала, внизу только патруль
	"Mansion": ["west"], # над двором лодочного сарая, выше 7 м
	"FishWarehouse": ["east"], # переулок у крана
	"BondedWarehouse": ["east"], # переулок, кран-балка на высоте 9 м
}
## Парадная дверь посередине грани (у особняка в раскладке doors = 0).
const MAIN_DOORS := {"Mansion": "south"}

const QUOINS := &"KO_corner_quoins_outer_3"
const PILASTER := &"KO_corner_pilaster_outer_3"
const TOWNHOUSE_DOOR := &"KO_door_townhouse_stucco_2x3"
const CART_DOOR := &"KO_door_cart_brick_yellow_4x3"
const LOADING_DOOR := &"KO_door_loading_brick_yellow_2x3"

const CORBEL := {"run": &"KO_cornice_corbel_2", "corner": &"KO_cornice_corbel_corner"}
const CLASSIC := {"run": &"KO_cornice_classic_2", "corner": &"KO_cornice_classic_corner"}

## Стиль по материалу коробки (brick / plaster / patch) для жилых домов.
const HOUSES := {
	&"brick": {"wall": &"KO_wall_brick_red_2x3", "window": &"KO_window_sash_brick_red_2x3",
		"gable": &"KO_gable_plain_brick_red", "cornice": CORBEL, "corner": QUOINS,
		"oriel": 0.0, "balcony": 0.25, "jetty": 0.0},
	&"plaster": {"wall": &"KO_wall_harl_2x3", "window": &"KO_window_tenement_harl_2x3",
		"gable": &"KO_gable_crowstep_rubble", "cornice": CLASSIC, "corner": QUOINS,
		"oriel": 0.3, "balcony": 0.1, "jetty": 0.3},
	# Окна в буте кит не даёт: окно доходного дома в харле с каменным обрамлением (пробел кита).
	&"patch": {"wall": &"KO_wall_rubble_2x3", "window": &"KO_window_tenement_harl_2x3",
		"gable": &"KO_gable_crowstep_rubble", "cornice": CORBEL, "corner": QUOINS,
		"oriel": 0.35, "balcony": 0.0, "jetty": 0.0},
}
## Особняк: рустованный штукатурный цоколь, высокие окна, классический карниз, пилястры.
const MANSION := {"wall": &"KO_wall_rusticated_stucco_2x3", "window": &"KO_window_sash_stucco_2x3",
	"cornice": CLASSIC, "corner": PILASTER, "oriel": 0.0, "balcony": 0.5, "jetty": 0.0}
const WAREHOUSE := {"wall": &"KO_wall_brick_yellow_2x3", "window": &"KO_window_arched_brick_yellow_2x3",
	"gable": &"KO_gable_plain_brick_yellow", "cornice": CORBEL, "corner": &"",
	"oriel": 0.0, "balcony": 0.0, "jetty": 0.0}
## Доля глухих простенков на складах.
const WAREHOUSE_BLANK := 0.2


## Грань здания в осях кита: всё, что нужно, чтобы ставить модули по клеткам и этажам.
class Face:
	var side: String
	## Правый (для зрителя снаружи) край грани на уровне y = 0: origin первого модуля.
	var origin: Vector3
	## +X модуля: вдоль грани справа налево.
	var along: Vector3
	var normal: Vector3
	var length: float
	## Глубина здания от грани внутрь.
	var depth: float
	var count: int
	var sx: float
	var base: float
	var wall_top: float
	var floors: int
	var storey: float
	var sy: float
	## Разрешены ли глубокие детали.
	var deep: bool

	func u(cell: int) -> float:
		return cell * MODULE * sx

	func y(level: int) -> float:
		return base + level * storey

	## Трансформ детали: `at` — смещение вдоль грани, `height` — мировая высота, `inward` — внутрь.
	func place(at: float, height: float, scale: Vector3, inward: float = 0.0) -> Transform3D:
		var basis := Basis(along * scale.x, Vector3.UP * scale.y, -normal * scale.z)
		return Transform3D(basis, origin + along * at + Vector3.UP * height - normal * inward)


var _rng: RandomNumberGenerator
var _lit_glass: Material
var _put: Callable
var _is_lit: Callable


## `put(source, node, transform, shadows, glass)` и `is_lit(building)` — из ArtVariantBuilder.
func _init(rng: RandomNumberGenerator, lit_glass: Material, put: Callable, is_lit: Callable) -> void:
	_rng = rng
	_lit_glass = lit_glass
	_put = put
	_is_lit = is_lit


## Высота «шапки» оболочки над карнизом плоской кровли; 0 — у скатных задников.
static func cap_height(building: Dictionary) -> float:
	if building["roof"] != &"flat":
		return 0.0
	return _cornice_height(_style(building)) + CORNICE_GAP + CAP_OVERLAP


func dress(building: Dictionary) -> void:
	var style := _style(building)
	var gabled: bool = building["roof"] != &"flat"
	for side: String in building["sides"]:
		var face := _face(building, side, style, gabled)
		var doors := _ground_doors(building, style, face, gabled)
		if gabled:
			_dress_lands(building, style, face, doors)
		else:
			_dress_flat(building, style, face, doors)
		_bands(style, face, doors, gabled)
		if style == WAREHOUSE:
			_warehouse_metal(face, doors, gabled)
		else:
			_drainpipes(face, gabled)


# --- Грань, стиль, двери -------------------------------------------------------------------------

static func _style(building: Dictionary) -> Dictionary:
	if building["name"] == "Mansion":
		return MANSION
	if building["kind"] == &"warehouse":
		return WAREHOUSE
	return HOUSES[building["material"]]


static func _cornice_height(style: Dictionary) -> float:
	return _bounds((style["cornice"] as Dictionary)["run"] as StringName).end.y


static func _bounds(node: StringName) -> AABB:
	var entry := KitAssembler._mesh_for(KIT, node)
	assert(not entry.is_empty(), "нет детали %s#%s" % [KIT, node])
	return (entry[0] as Mesh).get_aabb()


## Во сколько раз сжать деталь по нормали, чтобы она выступала не больше MAX_OUTWARD. Угловые детали
## выступают ещё и за соседнюю грань (по −X), их сжимаем по обеим осям.
static func _depth_scale(node: StringName) -> float:
	var bounds := _bounds(node)
	var outward := maxf(-bounds.position.z, -bounds.position.x if node.contains("corner") else 0.0)
	return 1.0 if outward <= MAX_OUTWARD else MAX_OUTWARD / outward


func _face(building: Dictionary, side: String, style: Dictionary, gabled: bool) -> Face:
	var frame := Layout.side_frame(building, side)
	var right: Vector3 = frame[1]
	var low: Vector3 = building["low"]
	var high: Vector3 = building["high"]
	var face := Face.new()
	face.side = side
	face.length = frame[2]
	face.origin = (frame[0] as Vector3) + right * face.length
	face.origin.y = 0.0
	face.along = -right
	face.normal = Layout.side_normal(side)
	var size := high - low
	face.depth = absf(face.normal.x) * size.x + absf(face.normal.z) * size.z
	if gabled:
		face.count = maxi(1, roundi(face.length / LAND)) * CELLS_PER_LAND
	else:
		face.count = maxi(1, roundi(face.length / MODULE))
	face.sx = face.length / (face.count * MODULE)
	face.base = low.y
	face.wall_top = high.y if gabled else high.y - _cornice_height(style) - CORNICE_GAP
	face.floors = maxi(1, roundi((face.wall_top - face.base) / STOREY))
	face.storey = (face.wall_top - face.base) / face.floors
	face.sy = face.storey / STOREY
	face.deep = gabled or (DEEP_SIDES.get(building["name"], []) as Array).has(side)
	return face


## Двери первого этажа: клетка → модуль; вторая клетка 4-метровых ворот — пустое имя.
func _ground_doors(building: Dictionary, style: Dictionary, face: Face, gabled: bool) -> Dictionary:
	var doors := {}
	if MAIN_DOORS.get(building["name"], "") == face.side:
		doors[floori(face.count / 2.0)] = TOWNHOUSE_DOOR
		return doors
	if face.base != 0.0:
		return doors
	var warehouse := style == WAREHOUSE
	if warehouse and gabled:
		# Восточные склады: колонна погрузочных дверей посередине каждого лэнда, от земли до верха.
		for i in range(1, face.count, CELLS_PER_LAND):
			doors[i] = LOADING_DOOR
		return doors
	# Клетка здесь 2 м против 3 м у Poly Haven: двери реже вдвое, иначе на грани их по две-три.
	var every: int = building["doors"] * 2
	if every == 0:
		return doors
	var i := floori(every / 2.0)
	while i < face.count:
		if not warehouse:
			doors[i] = TOWNHOUSE_DOOR
		elif i + 1 < face.count:
			doors[i] = CART_DOOR
			doors[i + 1] = &""
		i += every
	return doors


# --- Плоские здания маршрутов --------------------------------------------------------------------

func _dress_flat(building: Dictionary, style: Dictionary, face: Face, doors: Dictionary) -> void:
	var features := _pick_features(style, face, doors)
	for level in face.floors:
		for i in face.count:
			if level == 0 and doors.has(i):
				if doors[i] != &"":
					_module(face, doors[i] as StringName, face.u(i), face.y(0))
				continue
			if style == WAREHOUSE:
				_warehouse_cell(building, face, doors, level, i)
			else:
				_house_cell(building, style, face, level, i, features.get(Vector2i(level, i), &"") as StringName)


func _house_cell(building: Dictionary, style: Dictionary, face: Face, level: int, i: int, feature: StringName) -> void:
	var at := face.u(i)
	var y := face.y(level)
	var blank := feature == &"oriel"
	if style == MANSION and level == 0:
		# Рустованный цоколь: окно через клетку, простенки по краям и у парадной двери.
		var middle := floori(face.count / 2.0)
		blank = i % 2 == 0 or absi(i - middle) <= 1
	if blank:
		_module(face, style["wall"] as StringName, at, y)
	else:
		_module(face, style["window"] as StringName, at, y, true, _lit_glass if _is_lit.call(building) else null)
	if feature == &"oriel":
		_feature(face, &"KO_oriel_2x3", at, y)
	elif feature == &"balcony":
		_feature(face, &"KO_balcony_iron_2", at, y)


func _warehouse_cell(building: Dictionary, face: Face, doors: Dictionary, level: int, i: int) -> void:
	var at := face.u(i)
	var y := face.y(level)
	if doors.get(i, &"") == CART_DOOR or doors.get(i, &"") == LOADING_DOOR:
		_module(face, LOADING_DOOR, at, y)
		if level == face.floors - 1 and face.deep:
			_feature(face, &"KO_hoist_beam", at, y)
	elif _rng.randf() < WAREHOUSE_BLANK:
		_module(face, WAREHOUSE["wall"] as StringName, at, y)
	else:
		_module(face, WAREHOUSE["window"] as StringName, at, y, true, _lit_glass if _is_lit.call(building) else null)


## Эркеры и балконы на глубоких гранях жилых домов: клетка (этаж, номер) → деталь.
func _pick_features(style: Dictionary, face: Face, doors: Dictionary) -> Dictionary:
	var features := {}
	if not face.deep or style == WAREHOUSE:
		return features
	for level in range(1, face.floors):
		for i in range(1, face.count - 1):
			if features.has(Vector2i(level, i - 1)) or doors.has(i):
				continue
			var roll := _rng.randf()
			if roll < (style["oriel"] as float) and _clears(face, level, &"KO_oriel_2x3"):
				features[Vector2i(level, i)] = &"oriel"
			elif roll < (style["oriel"] as float) + (style["balcony"] as float) and _clears(face, level, &"KO_balcony_iron_2"):
				features[Vector2i(level, i)] = &"balcony"
	return features


## Низ навесной детали на этаже `level` не ниже HEAD_CLEARANCE.
func _clears(face: Face, level: int, node: StringName) -> bool:
	return face.y(level) + _bounds(node).position.y * face.sy >= HEAD_CLEARANCE


# --- Скатные задники: лэнды с фронтонами ---------------------------------------------------------

func _dress_lands(building: Dictionary, style: Dictionary, face: Face, doors: Dictionary) -> void:
	for land in _land_count(face):
		var feature := _land_feature(style, face)
		var feature_level := _rng.randi_range(1, face.floors - 1)
		for level in face.floors:
			for c in CELLS_PER_LAND:
				var i := land * CELLS_PER_LAND + c
				var at := face.u(i)
				var y := face.y(level)
				if level == face.floors - 1 and feature == &"jetty":
					_feature(face, &"KO_jetty_harl_2x3", at, y)
				elif style == WAREHOUSE:
					_warehouse_cell(building, face, doors, level, i)
				elif level == 0 and doors.has(i):
					_module(face, doors[i] as StringName, at, y)
				else:
					var hangs := level == feature_level and (feature == &"balcony" or (feature == &"oriel" and c == 1)) \
							and _clears(face, level, &"KO_oriel_2x3" if feature == &"oriel" else &"KO_balcony_iron_2")
					_house_cell(building, style, face, level, i, feature if hangs else &"")
		var forward := -_bounds(&"KO_jetty_harl_2x3").position.z if feature == &"jetty" else 0.0
		_land_roof(style, face, land, forward)


static func _land_count(face: Face) -> int:
	return floori(float(face.count) / CELLS_PER_LAND)


## Что навесить на лэнд жилого задника: эркер, балкон по всей ширине этажа или вынос верхнего этажа.
func _land_feature(style: Dictionary, face: Face) -> StringName:
	if style == WAREHOUSE or face.floors < 2:
		return &""
	var roll := _rng.randf()
	var oriel: float = style["oriel"]
	var balcony: float = style["balcony"]
	if roll < oriel:
		return &"oriel"
	if roll < oriel + balcony:
		return &"balcony"
	if roll < oriel + balcony + (style["jetty"] as float):
		return &"jetty"
	return &""


## Кровля лэнда: два ската с коньком поперёк фасада, фронтоны спереди и сзади, труба на коньке.
## `forward` — на сколько выдвинут передний фронтон (над вынесенным этажом).
func _land_roof(style: Dictionary, face: Face, land: int, forward: float) -> void:
	var near := face.u(land * CELLS_PER_LAND)
	var far := face.u((land + 1) * CELLS_PER_LAND)
	var top := face.wall_top
	var along := face.along
	var normal := face.normal
	var rows := maxi(1, roundi(face.depth / MODULE))
	var run := face.depth / (rows * MODULE)
	var lift := Vector3.UP * top
	for row in rows:
		# Скат у ближнего края смотрит в −along, у дальнего — в +along; ряды идут вглубь здания.
		var near_eave := face.origin + along * near + lift - normal * (row + 1) * MODULE * run
		_kit(&"KO_roof_slate_2", Transform3D(Basis(normal * run, Vector3.UP, along * face.sx), near_eave))
		var far_eave := face.origin + along * far + lift - normal * row * MODULE * run
		_kit(&"KO_roof_slate_2", Transform3D(Basis(-normal * run, Vector3.UP, -along * face.sx), far_eave))
	var gable: StringName = style["gable"]
	_kit(gable, Transform3D(Basis(along * face.sx, Vector3.UP, -normal), face.origin + along * near + lift + normal * forward))
	_kit(gable, Transform3D(Basis(-along * face.sx, Vector3.UP, normal), face.origin + along * far + lift - normal * face.depth))
	if style == WAREHOUSE:
		return
	var middle := (near + far) * 0.5
	var stack_at := face.depth * _rng.randf_range(0.35, 0.75)
	var ridge := face.origin + along * (middle - CHIMNEY_HALF_DEPTH) + Vector3.UP * (top + RIDGE - CHIMNEY_SINK) - normal * stack_at
	_kit(&"KO_chimney_cluster", Transform3D(Basis(normal, Vector3.UP, along), ridge))
	if gable == &"KO_gable_crowstep_rubble" and _rng.randf() < 0.5:
		_kit(&"KO_chimney_cluster", face.place(middle - CHIMNEY_HALF_WIDTH, top + CROWSTEP_CHIMNEY, Vector3.ONE, -forward))


# --- Пояса, углы, металл -------------------------------------------------------------------------

## Цоколь, межэтажные тяги, карниз и угловые детали (на правом для зрителя углу грани).
func _bands(style: Dictionary, face: Face, doors: Dictionary, gabled: bool) -> void:
	var house := style != WAREHOUSE
	var cornice: Dictionary = style["cornice"]
	for i in face.count:
		if face.base == 0.0 and not doors.has(i):
			_band(face, &"KO_plinth_2", face.u(i), 0.0, false)
		if house:
			for level in range(1, face.floors):
				_band(face, &"KO_string_course_2", face.u(i), face.y(level), false)
			if gabled:
				_band(face, &"KO_string_course_2", face.u(i), face.wall_top, false)
		if not gabled:
			_band(face, cornice["run"] as StringName, face.u(i), face.wall_top, true)
	if gabled:
		return
	var corner: StringName = style["corner"]
	for level in face.floors:
		if corner != &"":
			_corner(face, corner, face.y(level), face.sy)
		if house and level > 0:
			_corner(face, &"KO_string_course_corner", face.y(level), 1.0)
	if face.base == 0.0:
		_corner(face, &"KO_plinth_corner", 0.0, 1.0)
	_corner(face, cornice["corner"] as StringName, face.wall_top, 1.0)


## Водосточные трубы с воронками: у краёв плоских домов, на стыках лэндов у задников.
func _drainpipes(face: Face, gabled: bool) -> void:
	var spots: Array[float] = []
	if gabled:
		for land in range(1, _land_count(face)):
			spots.append(face.u(land * CELLS_PER_LAND))
	elif face.count >= 4:
		spots.assign([face.u(1), face.u(face.count - 1)])
	var hopper := face.wall_top - HOPPER_DROP
	for at in spots:
		for level in face.floors:
			var bottom := face.y(level)
			var height := minf(face.storey, hopper - bottom)
			if height > 0.0:
				_kit(&"KO_drainpipe_3", face.place(at, bottom, Vector3(1, height / STOREY, 1)), false)
		_kit(&"KO_drain_hopper", face.place(at, hopper, Vector3.ONE), false)


## Склады: анкерные шайбы на линиях этажей, утопленные чугунные колонны у проёмов первого этажа;
## на глубоких гранях — трубы под линией второго этажа и мостики между погрузочными дверями.
func _warehouse_metal(face: Face, doors: Dictionary, gabled: bool) -> void:
	for level in range(1, face.floors):
		for i in range(1, face.count, 2):
			var plate := &"KO_tie_plate_round" if level % 2 == 1 else &"KO_tie_plate_cross"
			_kit(plate, face.place(face.u(i), face.y(level), Vector3.ONE), false)
	for i: int in doors:
		if doors[i] == &"":
			continue
		var width := 2 if doors[i] == CART_DOOR else 1
		for edge: int in [i, i + width]:
			_kit(&"KO_column_cast_iron_3", face.place(face.u(edge), face.y(0), Vector3(1, face.sy, 1), COLUMN_SETBACK), false)
	if not face.deep or face.floors <= PIPE_LEVEL:
		return
	for i in face.count:
		if not doors.has(i):
			_kit(&"KO_pipe_iron_2", face.place(face.u(i), face.y(PIPE_LEVEL) - PIPE_DROP, Vector3(face.sx, 1, 1)), false)
	if not gabled or face.floors <= CATWALK_LEVEL:
		return
	for land in CATWALK_LANDS:
		var first := land * CELLS_PER_LAND + 1
		if first + CELLS_PER_LAND >= face.count:
			continue
		for i in range(first, first + CELLS_PER_LAND + 1):
			_feature(face, &"KO_catwalk_iron_2", face.u(i), face.y(CATWALK_LEVEL))


# --- Низкоуровневые помощники --------------------------------------------------------------------

## Модуль по клетке грани: растянут по ширине (sx) и высоте этажа (sy), сжат по нормали до MAX_OUTWARD.
func _module(face: Face, node: StringName, at: float, height: float, shadows: bool = true, glass: Material = null) -> void:
	_kit(node, face.place(at, height, Vector3(face.sx, face.sy, _depth_scale(node))), shadows, glass)


## Пояс (цоколь, тяга, карниз): растянут только по ширине, его высота от этажа не зависит.
func _band(face: Face, node: StringName, at: float, height: float, shadows: bool) -> void:
	_kit(node, face.place(at, height, Vector3(face.sx, 1, _depth_scale(node))), shadows)


## Навесная деталь глубокой грани: без сжатия по нормали.
func _feature(face: Face, node: StringName, at: float, height: float) -> void:
	assert(face.deep, "%s на грани маршрута" % node)
	_kit(node, face.place(at, height, Vector3(face.sx, face.sy, 1)))


## Угловая деталь (сделана для угла «фасад + левый торец»): сжата по обеим нормалям одинаково.
func _corner(face: Face, node: StringName, height: float, sy: float) -> void:
	var squeeze := _depth_scale(node)
	_kit(node, face.place(0.0, height, Vector3(squeeze, sy, squeeze)), false)


func _kit(node: StringName, placed: Transform3D, shadows: bool = true, glass: Material = null) -> void:
	_put.call(KIT, node, placed, shadows, glass)
