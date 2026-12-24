extends RefCounted
## Строит сцены вариантов оформления «Солёной гавани» (levels/harbor_district/art/*.tscn).
##
## Все варианты одевают одни и те же габариты зданий из harbor_layout.gd. Геймплей (коробки Block,
## навмешь, охрана, маршруты) не трогается. Модульные детали ставятся через KitAssembler:
## в сцену пишутся только пути к деталям и трансформы, меши берутся из glTF при загрузке.
##
## Правила подгонки:
## - модули идут по сетке кита (Poly Haven — 3 × 3 м, MegaKit — 2 × 3 м); число модулей на грани
##   округляется, остаток раздаётся растяжением по ширине (не больше ±17 %), поэтому щелей нет;
## - плоскость стены модуля совпадает с гранью коробки, откосы окон уходят внутрь; здания с модулями
##   получают свою «оболочку», утопленную на SHELL_INSET под одетыми гранями, а коробки уровня
##   скрываются (коллизия на месте);
## - наружу деталь выступает не больше MAX_OUTWARD: глубокие детали сжимаются по нормали.

const Layout := preload("res://levels/harbor_district/tools/harbor_layout.gd")
const Lighting := preload("res://levels/harbor_district/tools/harbor_lighting.gd")
const KitOriginalDresser := preload("res://levels/harbor_district/tools/kit_original_dresser.gd")

const ART := "res://levels/harbor_district/art/"
const MESHES := ART + "meshes/"
const MATERIALS := "res://levels/harbor_district/materials/"
const THIRD_PARTY := "res://assets/third_party/"
const MEGAKIT := THIRD_PARTY + "quaternius/medieval_village_megakit/glTF/"
const V2 := THIRD_PARTY + "polyhaven_v2/"
const FACTORY := V2 + "modular_factory_facade/modular_factory_facade_2k.gltf"
const APARTMENTS := V2 + "modular_urban_apartments_facade/modular_urban_apartments_facade_2k.gltf"
const GUTTER := V2 + "modular_metal_gutter/modular_metal_gutter_2k.gltf"
const PIPES := V2 + "modular_industrial_pipes_01/modular_industrial_pipes_01_2k.gltf"
## Наши пропы, сгенерированные ИИ через Higgsfield (README в каждой папке).
const HIGGSFIELD := "res://assets/generated/higgsfield/"

## Порядок вариантов = порядок в переключателе. [id, имя для показа, скрывать коробки уровня].
const VARIANTS: Array[Array] = [
	["boxes_pbr", "A · коробки + PBR (база)", false],
	["quaternius_village", "B · Quaternius Medieval Village", true],
	["polyhaven_factory", "C · Poly Haven: фабричный фасад", true],
	["polyhaven_apartments", "D · Poly Haven: доходный дом", true],
	["polyhaven_mix", "E · Poly Haven: смесь + металл", true],
	["polyhaven_higgsfield", "G · E + ИИ-пропы Higgsfield", true],
	["kit_original", "F · наш кит kit_original (Blender)", true],
]
## Вариант G — это вариант E плюс сгенерированные пропы: фасады строятся тем же кодом и тем же
## зерном случайности, что и у E, поэтому совпадают с ним деталь в деталь.
const HIGGSFIELD_VARIANT := "polyhaven_higgsfield"
const HIGGSFIELD_BASE := "polyhaven_mix"
## Вариант F — наш оригинальный фасадный кит (kit_original_dresser.gd).
const KIT_ORIGINAL_VARIANT := "kit_original"

## Пропы варианта G: [ассет, точка основания, поворот вокруг вертикали в градусах]. Только визуал
## без коллизии. Стоят у стен и кромок вне маршрутов, линий рывков и кромок забирания
## (см. ROUTES в tests/harbor_level_tests.gd): кромка набережной z ≈ 35.5, стена двора крана,
## угол каретного сарая, коньки крыш задников над каналом (туда маршруты не ведут).
const HIGGSFIELD_PROPS: Array[Array] = [
	["gas_lamp", Vector3(-21, 0, 33), 0.0],
	["gas_lamp", Vector3(22.5, 0, 34.4), 0.0],
	["bollard", Vector3(7, 0, 35.45), 0.0],
	["bollard", Vector3(-17.5, 0, 35.45), 30.0],
	["bollard", Vector3(-26.55, 0, 33), 0.0],
	["hand_cart", Vector3(24, 0, 31.6), 90.0],
	["crates", Vector3(13, 0, 9.15), 180.0],
	["barrels", Vector3(23.5, 0, -46.6), 20.0],
	# Конёк двускатной крыши задника: высота здания + 4.48 м, труба утоплена на 0.5 м.
	["chimney", Vector3(-42, 12.98, 30), 90.0],
	["chimney", Vector3(-42, 12.98, 20), 90.0],
	["chimney", Vector3(-42, 15.98, 6), 90.0],
	["chimney", Vector3(-42, 15.98, -4), 90.0],
	["chimney", Vector3(-42, 12.98, -18), 90.0],
	["chimney", Vector3(-42, 12.98, -32), 90.0],
]

const POLYHAVEN_MODULE := 3.0
const MEGAKIT_MODULE := 2.0
const MAX_OUTWARD := 0.25
const SHELL_INSET := 0.32
const MEGAKIT_SHELL_INSET := 0.42
## «Шапка» оболочки утоплена под одетыми гранями на 2 см: за плоскостью стены, перед телом карниза.
const CAP_INSET := 0.02
## Внешняя плоскость стены MegaKit лежит на local z = 0.09: ставим её на 2 см перед гранью.
const MEGAKIT_FACE_OFFSET := 0.07
const LIT_BY_KIND := {&"house": 0.35, &"warehouse": 0.15}

## Вариант A: окна, подоконники, тяги и карнизы из простых коробок.
const BOX_WINDOW_SPACING := 2.6
const BOX_WINDOW_SIZE := Vector2(1.0, 1.9)
const BOX_PANE_OFFSET := 0.03

var _materials: Dictionary[StringName, Material]
var _rng := RandomNumberGenerator.new()
var _pieces: Dictionary = {}
var _root: Node3D
var _lit_glass: Material
var _scene_cache: Dictionary[String, PackedScene] = {}


func _init(materials: Dictionary[StringName, Material]) -> void:
	_materials = materials
	_lit_glass = materials[&"window_lit"]


## Строит все варианты; возвращает пути сцен в порядке VARIANTS.
func build_all() -> PackedStringArray:
	DirAccess.make_dir_recursive_absolute(MESHES)
	_build_meshes()
	var paths := PackedStringArray()
	for row in VARIANTS:
		paths.append(_build_variant(row[0] as String, row[1] as String, row[2] as bool))
	return paths


## Простые меши для варианта A, перил и обрамления: сохраняются ресурсами, на них ссылаются KitPiece.
func _build_meshes() -> void:
	for id: StringName in [&"window_lit", &"window_dark"]:
		var pane := QuadMesh.new()
		pane.size = BOX_WINDOW_SIZE
		pane.material = _materials[id]
		_save_mesh("pane_" + String(id).trim_prefix("window_"), pane)
	for id: StringName in [&"stone", &"brick", &"rust"]:
		var box := BoxMesh.new()
		box.material = _materials[id]
		_save_mesh("unit_" + String(id), box)


func _save_mesh(mesh_name: String, mesh: Mesh) -> void:
	var path := MESHES + mesh_name + ".tres"
	ResourceSaver.save(mesh, path)


func _build_variant(id: String, title: String, hides_blocks: bool) -> String:
	_rng.seed = hash(HIGGSFIELD_BASE if id == HIGGSFIELD_VARIANT else id)
	_root = Node3D.new()
	_root.set_script(load("res://features/level_kit/art_variant.gd"))
	_root.name = id.to_pascal_case()
	_root.set(&"display_name", title)
	_root.set(&"hides_replaceable_blocks", hides_blocks)
	var kit_original: KitOriginalDresser = KitOriginalDresser.new(_rng, _lit_glass, _put, _is_lit) if id == KIT_ORIGINAL_VARIANT else null
	for building in Layout.BUILDINGS:
		var group := _group(_root, building["name"] as String)
		_pieces = {}
		match id:
			"boxes_pbr":
				_dress_boxes(building)
			"quaternius_village":
				_dress_megakit(building, group)
			"polyhaven_factory":
				_dress_polyhaven(building, group, FACTORY)
			"polyhaven_apartments":
				_dress_polyhaven(building, group, APARTMENTS)
			KIT_ORIGINAL_VARIANT:
				_shell(building, group, KitOriginalDresser.SHELL_INSET, KitOriginalDresser.cap_height(building))
				kit_original.dress(building)
			_:
				_dress_polyhaven(building, group, FACTORY if building["kind"] == &"warehouse" else APARTMENTS)
				_dress_metalwork(building)
		_flush(group)
	if id == HIGGSFIELD_BASE or id == HIGGSFIELD_VARIANT:
		_mix_landmarks()
	if id == HIGGSFIELD_VARIANT:
		_higgsfield_props()
	if id == KIT_ORIGINAL_VARIANT:
		_door_lantern(_group(_root, "Landmarks"))
	var path := ART + id + ".tscn"
	var packed := PackedScene.new()
	packed.pack(_root)
	ResourceSaver.save(packed, path)
	_root.free()
	return path


# --- Вариант A: коробки и PBR ---------------------------------------------------------------------

func _dress_boxes(building: Dictionary) -> void:
	var trim := MESHES + ("unit_brick.tres" if building["material"] == &"plaster" else "unit_stone.tres")
	for side: String in building["sides"]:
		var frame := Layout.side_frame(building, side)
		var start: Vector3 = frame[0]
		var right: Vector3 = frame[1]
		var length: float = frame[2]
		var outward := Layout.side_normal(side)
		var facing := Basis(right, Vector3.UP, outward)
		var base: float = (building["low"] as Vector3).y
		var top: float = (building["high"] as Vector3).y
		var floors := maxi(1, roundi((top - base) / Layout.FLOOR_HEIGHT))
		var count := int(floor((length - 0.8) / BOX_WINDOW_SPACING))
		var margin := (length - count * BOX_WINDOW_SPACING) * 0.5
		var middle := start + right * (length * 0.5)
		for level in floors:
			var floor_y := base + level * Layout.FLOOR_HEIGHT
			for i in count:
				var at := start + right * (margin + BOX_WINDOW_SPACING * (i + 0.5))
				at.y = floor_y
				_box_opening(building, at, outward, facing, trim, level == 0 and base == 0.0 and _is_door(building, i))
			if level > 0:
				_put(trim, &"", _trim_box(facing, Vector3(middle.x, floor_y - 0.08, middle.z), outward, Vector3(length + 0.1, 0.16, 0.1)))
		_put(trim, &"", _trim_box(facing, Vector3(middle.x, top - 0.4, middle.z), outward, Vector3(length + 0.3, 0.4, 0.3)))
		if base == 0.0:
			_put(trim, &"", _trim_box(facing, Vector3(middle.x, 0.0, middle.z), outward, Vector3(length + 0.1, 0.6, 0.06)))


func _box_opening(building: Dictionary, at: Vector3, outward: Vector3, facing: Basis, trim: String, is_door: bool) -> void:
	if is_door:
		var door := Transform3D(facing * Basis.from_scale(Vector3(1.3, 2.5 / BOX_WINDOW_SIZE.y, 1)), at + outward * BOX_PANE_OFFSET + Vector3(0, 1.25, 0))
		_put(MESHES + "pane_dark.tres", &"", door, false)
		_put(trim, &"", _trim_box(facing, at + Vector3(0, 2.62, 0), outward, Vector3(1.7, 0.24, 0.16)))
		return
	var pane := Transform3D(facing, at + outward * BOX_PANE_OFFSET + Vector3(0, 1.0 + BOX_WINDOW_SIZE.y * 0.5, 0))
	_put(MESHES + ("pane_lit.tres" if _is_lit(building) else "pane_dark.tres"), &"", pane, false)
	_put(trim, &"", _trim_box(facing, at + Vector3(0, 0.95, 0), outward, Vector3(1.3, 0.1, 0.24)))
	_put(trim, &"", _trim_box(facing, at + Vector3(0, 1.0 + BOX_WINDOW_SIZE.y + 0.11, 0), outward, Vector3(1.3, 0.22, 0.16)))


## Брусок, прижатый к грани: `bottom` — середина нижней кромки на плоскости грани.
func _trim_box(facing: Basis, bottom: Vector3, outward: Vector3, size: Vector3) -> Transform3D:
	return Transform3D(facing * Basis.from_scale(size), bottom + Vector3(0, size.y * 0.5, 0) + outward * (size.z * 0.5))


# --- Вариант B: Quaternius Medieval Village MegaKit ------------------------------------------------

func _dress_megakit(building: Dictionary, group: Node3D) -> void:
	_shell(building, group, MEGAKIT_SHELL_INSET)
	var style := "Plaster" if building["material"] == &"plaster" else "UnevenBrick"
	for side: String in building["sides"]:
		_grid_face(building, side, MEGAKIT_MODULE, func(cell: Dictionary) -> void: _megakit_cell(building, style, cell))
	if building["roof"] != &"flat":
		_megakit_roof(building)


func _megakit_cell(building: Dictionary, style: String, cell: Dictionary) -> void:
	var basis: Basis = cell["basis"]
	var origin: Vector3 = cell["center"] - (cell["normal"] as Vector3) * MEGAKIT_FACE_OFFSET
	var placed := Transform3D(basis, origin)
	if cell["ground"] and _is_door(building, cell["i"] as int):
		_put(MEGAKIT + "Wall_%s_Door_%s.gltf" % [style, "Flat" if style == "Plaster" else "Round"], &"", placed)
		var leaf := Transform3D(basis, origin - basis.x.normalized() * 0.53 * (cell["sx"] as float))
		_put(MEGAKIT + ("Door_1_Flat.gltf" if style == "Plaster" else "Door_1_Round.gltf"), &"", leaf)
		return
	var roll := _rng.randf()
	if roll < 0.15:
		_put(MEGAKIT + "Wall_%s_Straight.gltf" % style, &"", placed)
		return
	var wide := roll < 0.6
	var shape := "Wide_Flat" if style == "Plaster" and wide else ("Wide_Round" if wide else "Thin_Round")
	_put(MEGAKIT + "Wall_%s_Window_%s.gltf" % [style, shape], &"", placed)
	var lit := _is_lit(building)
	var fill := MEGAKIT + "Window_%s1.gltf" % shape
	_put(fill, &"", _clamped(fill, &"", placed), true, _lit_glass if lit else null)
	if not lit and _rng.randf() < 0.35:
		_put(MEGAKIT + "WindowShutters_%s_Open.gltf" % shape, &"", _clamped(MEGAKIT + "WindowShutters_%s_Open.gltf" % shape, &"", placed))


## Черепичная крыша MegaKit на задниках: несколько скатов вдоль длинной стороны, чтобы не тянуть
## текстуру в разы. По ним маршруты не ходят, поэтому коллизия не нужна.
func _megakit_roof(building: Dictionary) -> void:
	var source := MEGAKIT + "Roof_RoundTiles_8x12.gltf"
	var bounds := _mesh_bounds(source, &"")
	var low: Vector3 = building["low"]
	var high: Vector3 = building["high"]
	var width := high.x - low.x
	var depth := high.z - low.z
	var count := maxi(1, roundi(depth / (bounds.size.z * 1.4)))
	var step := depth / count
	var scale := Vector3(width / bounds.size.x, minf(width / bounds.size.x, 1.3), step / bounds.size.z)
	for i in count:
		var center := Vector3((low.x + high.x) * 0.5, high.y - bounds.position.y * scale.y * 0.0, low.z + step * (i + 0.5))
		var offset := -(bounds.position + bounds.size * 0.5) * scale
		offset.y = 0.0
		_put(source, &"", Transform3D(Basis.from_scale(scale), center + offset))
		_put(MEGAKIT + "Prop_Chimney.gltf", &"", Transform3D(Basis.IDENTITY, Vector3(low.x + width * 0.3, high.y + 1.0, center.z)))


# --- Варианты C, D, E: модульные фасады Poly Haven ------------------------------------------------

func _dress_polyhaven(building: Dictionary, group: Node3D, kit: String) -> void:
	_shell(building, group, SHELL_INSET)
	for side: String in building["sides"]:
		_grid_face(building, side, POLYHAVEN_MODULE, func(cell: Dictionary) -> void: _polyhaven_cell(building, kit, cell))
		_polyhaven_bands(building, side, kit)
	_cap_roof(building, group)


## Одна клетка фасада: стена с проёмом и сам проём (окно или дверь). Деталь кита стоит опорой на
## правом краю клетки (local x от −3 до 0).
func _polyhaven_cell(building: Dictionary, kit: String, cell: Dictionary) -> void:
	var placed := Transform3D(cell["basis"] as Basis, cell["right_edge"] as Vector3)
	var level: int = cell["level"]
	var floors: int = cell["floors"]
	var factory := kit == FACTORY
	var opening: String
	if cell["ground"] and _is_door(building, cell["i"] as int):
		opening = "door_centered_large_01"
	elif cell["ground"] and factory:
		opening = "window_tall_large_01"
	else:
		var row := "01" if level == 0 else ("03" if level == floors - 1 and floors >= 3 else "02")
		var kinds: PackedStringArray = PackedStringArray(["large", "medium", "double"] if factory else ["large", "small", "double"])
		opening = "window_centered_%s_%s" % [kinds[_rng.randi_range(0, kinds.size() - 1)], row]
	_put(kit, StringName("wall_" + opening), _clamped(kit, StringName("wall_" + opening), placed))
	var glass := _lit_glass if opening.begins_with("window") and _is_lit(building) else null
	_put(kit, StringName(opening), _clamped(kit, StringName(opening), placed), true, glass)
	var pier := Transform3D((cell["basis"] as Basis).orthonormalized() * Basis.from_scale(Vector3(1, (cell["sy"] as float), 1)), cell["left_edge"] as Vector3)
	_put(kit, &"wall_pier_standard_01", _clamped(kit, &"wall_pier_standard_01", pier))
	if cell["i"] == cell["count"] - 1:
		pier.origin = cell["right_edge"]
		_put(kit, &"wall_pier_standard_01", _clamped(kit, &"wall_pier_standard_01", pier))


## Цоколь, тяги между этажами и венчающий карниз по всей ширине грани.
func _polyhaven_bands(building: Dictionary, side: String, kit: String) -> void:
	var factory := kit == FACTORY
	var base_piece := &"base_standard_standard_01" if factory else &"base_standard_01"
	var floor_piece := &"cornice03_standard_standard_01" if factory else &"cornice_standard_standard_01"
	var crown_piece := &"crown_standard_standard_01"
	var crown_height := 0.32 if factory else 0.75
	var frame := Layout.side_frame(building, side)
	var start: Vector3 = frame[0]
	var right: Vector3 = frame[1]
	var length: float = frame[2]
	var count := maxi(1, roundi(length / POLYHAVEN_MODULE))
	var sx := length / (count * POLYHAVEN_MODULE)
	var basis := Basis(right, Vector3.UP, Layout.side_normal(side)) * Basis.from_scale(Vector3(sx, 1, 1))
	var base: float = (building["low"] as Vector3).y
	var top: float = (building["high"] as Vector3).y
	var floors := maxi(1, roundi((top - base) / Layout.FLOOR_HEIGHT))
	var sy := (top - base) / (floors * Layout.FLOOR_HEIGHT)
	for i in count:
		var edge := start + right * ((i + 1) * POLYHAVEN_MODULE * sx)
		if base == 0.0:
			_put(kit, base_piece, _clamped(kit, base_piece, Transform3D(basis, edge)))
		for level in range(1, floors):
			_put(kit, floor_piece, _clamped(kit, floor_piece, Transform3D(basis, edge + Vector3(0, base + level * Layout.FLOOR_HEIGHT * sy, 0))))
		_put(kit, crown_piece, _clamped(kit, crown_piece, Transform3D(basis, edge + Vector3(0, top - crown_height, 0))))
		if factory:
			_put(kit, &"cornice01_standard_standard_01", _clamped(kit, &"cornice01_standard_standard_01", Transform3D(basis, edge + Vector3(0, top - 0.5, 0))))


# --- Вариант E: металл и ориентиры ----------------------------------------------------------------

## Водосточные трубы на углах жилых домов и фланцевые трубы на складах.
func _dress_metalwork(building: Dictionary) -> void:
	var base: float = (building["low"] as Vector3).y
	var top: float = (building["high"] as Vector3).y
	var warehouse: bool = building["kind"] == &"warehouse"
	for side: String in building["sides"]:
		var frame := Layout.side_frame(building, side)
		var start: Vector3 = frame[0]
		var right: Vector3 = frame[1]
		var length: float = frame[2]
		var outward := Layout.side_normal(side)
		var facing := Basis(right, Vector3.UP, outward)
		var spots := PackedFloat32Array([0.45, length - 0.45] if not warehouse else [length * 0.33, length * 0.71])
		for along in spots:
			var foot := start + right * along + outward * 0.12
			if warehouse:
				var segment := 1.95
				for k in int(floor((top - base) / segment)):
					_put(PIPES, &"modular_industrial_pipes_01_pipe02", Transform3D(facing, foot + Vector3(0, base + segment * (k + 0.5), 0)))
			else:
				for k in int(floor(top - base)):
					_put(GUTTER, &"modular_metal_gutter_section", Transform3D(facing, foot + Vector3(0, base + k, 0)))


## Пожарные лестницы, мостовой кран во дворе крана, люки на мостовой, тяжёлые двери особняка и
## каретного сарая. Всё без коллизий и вне маршрутов.
func _mix_landmarks() -> void:
	var extras := _group(_root, "Landmarks")
	var escape := V2 + "modular_fire_escape/modular_fire_escape_2k.gltf"
	_scene(extras, escape, Vector3(-22.85, 4.45, 4), -90.0)
	_scene(extras, escape, Vector3(30.15, 7.45, -5), -90.0)
	_scene(extras, escape, Vector3(30.15, 7.45, 20), -90.0)
	_scene(extras, V2 + "overhead_crane/overhead_crane_2k.gltf", Vector3(11, 11.1, 12), 90.0)
	for spot: Vector3 in [Vector3(0, 0.01, 8), Vector3(2.5, 0.01, -4), Vector3(6, 0.01, -19.5), Vector3(-4, 0.01, 32.5), Vector3(-24.5, 0.01, 4)]:
		_scene(extras, V2 + "water_manhole_cover/water_manhole_cover_2k.gltf", spot, 0.0)
	_scene(extras, V2 + "large_castle_door/large_castle_door_2k.gltf", Vector3(0, 4.5, -47.9), 0.0)
	_scene(extras, V2 + "large_castle_door/large_castle_door_2k.gltf", Vector3(20.5, 0, -47.9), 0.0)
	_door_lantern(extras)


## Фонарь у двери особняка (E, G, F): только светящееся стекло, свет на террасу даёт уровень.
func _door_lantern(parent: Node3D) -> void:
	var lantern := PropFixture.new()
	lantern.name = "DoorLantern"
	lantern.position = Vector3(1.4, 6.2, -47.85)
	lantern.model = _cached_scene(V2 + "Lantern_01/Lantern_01_2k.gltf")
	lantern.surface_materials = {"glass": _materials[&"lamp_glass"]}
	_add(parent, lantern)


## Вариант G: наши ИИ-пропы (Higgsfield) поверх оформления E. Модели уже в метрах, +Y вверх,
## перед в −Z, опорная точка в центре основания, поэтому ставятся без подгонки. Материал каждого —
## осветлённый `hf_<ассет>` (harbor_lighting.gd, GENERATED_LOOK); газовые фонари светят своим светом.
func _higgsfield_props() -> void:
	var props := _group(_root, "HiggsfieldProps")
	var gas_lamp: LampPreset = load(Lighting.PRESET_DIR + "gas_lamp.tres")
	for row in HIGGSFIELD_PROPS:
		var asset := row[0] as String
		var fixture := PropFixture.new()
		fixture.name = "hf_" + asset
		fixture.transform = Transform3D(Basis(Vector3.UP, deg_to_rad(row[2] as float)), row[1] as Vector3)
		fixture.model = _cached_scene(HIGGSFIELD + "%s/hf_%s.glb" % [asset, asset])
		fixture.body_material = _materials[StringName("hf_" + asset)]
		if asset == "gas_lamp":
			fixture.lamp = gas_lamp
		_add(props, fixture)


# --- Общие части: оболочка, сетка, кровли ---------------------------------------------------------

## Оболочка здания: коробка с PBR-материалом, утопленная под одетыми гранями на `inset`.
## `cap` > 0: верхние `cap` метров — отдельная «шапка» почти во всю коробку (утоплена на CAP_INSET),
## чтобы плоская кровля доходила до карниза, стоящего вровень с ней.
func _shell(building: Dictionary, group: Node3D, inset: float, cap: float = 0.0) -> void:
	var low: Vector3 = building["low"]
	var high: Vector3 = building["high"]
	for side: String in building["sides"]:
		var normal := Layout.side_normal(side)
		if normal.x > 0.0:
			high.x -= inset
		elif normal.x < 0.0:
			low.x += inset
		elif normal.z > 0.0:
			high.z -= inset
		else:
			low.z += inset
	var material := _materials[building["material"] as StringName]
	_box_node(group, "Shell", low, high - Vector3(0, cap, 0), material)
	if cap > 0.0:
		var cap_low: Vector3 = building["low"]
		var cap_high: Vector3 = building["high"]
		for side: String in building["sides"]:
			var normal := Layout.side_normal(side)
			cap_low -= normal.min(Vector3.ZERO) * CAP_INSET
			cap_high -= normal.max(Vector3.ZERO) * CAP_INSET
		cap_low.y = cap_high.y - cap
		_box_node(group, "Cap", cap_low, cap_high, material)


func _box_node(group: Node3D, node_name: String, low: Vector3, high: Vector3, material: Material) -> void:
	var node := MeshInstance3D.new()
	node.name = node_name
	var box := BoxMesh.new()
	box.size = high - low
	node.mesh = box
	node.material_override = material
	node.position = (low + high) * 0.5
	_add(group, node)


## Обходит грань клетками сетки кита и вызывает `place` с данными клетки.
func _grid_face(building: Dictionary, side: String, module: float, place: Callable) -> void:
	var frame := Layout.side_frame(building, side)
	var start: Vector3 = frame[0]
	var right: Vector3 = frame[1]
	var length: float = frame[2]
	var normal := Layout.side_normal(side)
	var count := maxi(1, roundi(length / module))
	var sx := length / (count * module)
	var base: float = (building["low"] as Vector3).y
	var height: float = (building["high"] as Vector3).y - base
	var floors := maxi(1, roundi(height / Layout.FLOOR_HEIGHT))
	var sy := height / (floors * Layout.FLOOR_HEIGHT)
	var basis := Basis(right, Vector3.UP, normal) * Basis.from_scale(Vector3(sx, sy, 1))
	for level in floors:
		var y := base + level * Layout.FLOOR_HEIGHT * sy
		for i in count:
			var left_edge := start + right * (i * module * sx) + Vector3(0, y, 0)
			place.call({
				"basis": basis, "normal": normal, "sx": sx, "sy": sy, "i": i, "count": count,
				"level": level, "floors": floors, "ground": base == 0.0 and level == 0,
				"left_edge": left_edge, "right_edge": left_edge + right * (module * sx),
				"center": left_edge + right * (module * sx * 0.5),
			})


## Кровля без модулей кита: двускатная шиферная на жилых задниках, пилообразная металлическая на
## складских. Плоские кровли маршрутов остаются плоскими (их верх — шифер оболочки).
func _cap_roof(building: Dictionary, group: Node3D) -> void:
	var low: Vector3 = building["low"]
	var high: Vector3 = building["high"]
	var width := high.x - low.x
	var depth := high.z - low.z
	match building["roof"]:
		&"gable":
			_prism(group, Vector3(width + 0.5, minf(width * 0.32, 4.5), depth + 0.3), Vector3((low.x + high.x) * 0.5, high.y, (low.z + high.z) * 0.5), 0.0, 0.5, building["material"] as StringName)
		&"sawtooth":
			var teeth := roundi(depth / 6.0)
			var step := depth / teeth
			for i in teeth:
				_prism(group, Vector3(step, 2.6, width + 0.3), Vector3((low.x + high.x) * 0.5, high.y, low.z + step * (i + 0.5)), 90.0, 0.0, &"roof_metal")


func _prism(group: Node3D, size: Vector3, base_center: Vector3, yaw: float, apex: float, material: StringName) -> void:
	var roof := MeshInstance3D.new()
	roof.name = "Roof"
	var prism := PrismMesh.new()
	prism.size = size
	prism.left_to_right = apex
	roof.mesh = prism
	roof.material_override = _materials[material]
	roof.transform = Transform3D(Basis(Vector3.UP, deg_to_rad(yaw)), base_center + Vector3(0, size.y * 0.5, 0))
	_add(group, roof)


# --- Низкоуровневые помощники ----------------------------------------------------------------------

func _is_door(building: Dictionary, index: int) -> bool:
	var every: int = building["doors"]
	@warning_ignore("integer_division")
	return every > 0 and index % every == every / 2


func _is_lit(building: Dictionary) -> bool:
	var ratio: float = building.get("lit", LIT_BY_KIND[building["kind"]])
	return _rng.randf() < ratio


## Сжимает деталь по нормали, если она выступает наружу больше MAX_OUTWARD.
func _clamped(source: String, node_name: StringName, placed: Transform3D) -> Transform3D:
	var outward := _mesh_bounds(source, node_name).end.z
	if outward <= MAX_OUTWARD:
		return placed
	return Transform3D(placed.basis * Basis.from_scale(Vector3(1, 1, MAX_OUTWARD / outward)), placed.origin)


func _mesh_bounds(source: String, node_name: StringName) -> AABB:
	var entry := KitAssembler._mesh_for(source, node_name)
	assert(not entry.is_empty(), "нет детали %s#%s" % [source, node_name])
	return (entry[0] as Mesh).get_aabb()


func _put(source: String, node_name: StringName, placed: Transform3D, shadows: bool = true, glass: Material = null) -> void:
	var key := "%s#%s#%s#%s" % [source, node_name, shadows, glass != null]
	if not _pieces.has(key):
		var piece := KitPiece.new()
		piece.source = source
		piece.node = node_name
		piece.cast_shadows = shadows
		piece.glass_override = glass
		_pieces[key] = piece
	(_pieces[key] as KitPiece).transforms.append(placed)


## Сбрасывает накопленные детали здания в его KitAssembler.
func _flush(group: Node3D) -> void:
	if _pieces.is_empty():
		return
	var assembler := KitAssembler.new()
	assembler.name = "Kit"
	var list: Array[KitPiece] = []
	for piece: KitPiece in _pieces.values():
		list.append(piece)
	assembler.pieces = list
	_add(group, assembler)


func _cached_scene(path: String) -> PackedScene:
	if not _scene_cache.has(path):
		_scene_cache[path] = load(path)
	return _scene_cache[path]


func _scene(parent: Node3D, path: String, at: Vector3, yaw_deg: float) -> void:
	var instance := _cached_scene(path).instantiate() as Node3D
	instance.name = path.get_file().get_basename().trim_suffix("_2k")
	instance.transform = Transform3D(Basis(Vector3.UP, deg_to_rad(yaw_deg)), at)
	_add(parent, instance)


func _group(parent: Node, group_name: String) -> Node3D:
	var node := Node3D.new()
	node.name = group_name
	_add(parent, node)
	return node


func _add(parent: Node, child: Node) -> void:
	parent.add_child(child, true)
	child.owner = _root
