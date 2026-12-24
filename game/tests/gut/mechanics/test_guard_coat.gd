extends GutTest
## охрана выглядит одинаково во всех уровнях. Мундир архетипа — `res://materials/<архетип>_coat.tres`;
## его берёт сам `Guard`, если у узла `coat` не задан, — и у расставленной спавнером охраны полигона, и
## у охраны, расставленной в сцене (замороженная гавань). Образец цвета — охрана гавани: её
## костюм перекрашивал `outfit_tint` визуала `guard.tscn`, мундира у неё не было.

const GUARD_SCENE := "res://features/guard/guard.tscn"
const HARBOR_SCENE := "res://levels/harbor_district/harbor_district.tscn"
const GUARD_COAT := "res://materials/guard_coat.tres"
const NOBLE_COAT := "res://materials/noble_coat.tres"
## Пост во дворе полигона (`placement.toml`, архетип `guard`).
const POLYGON_POST := "yard_post"
## Охранник гавани, расставленный в сцене (архетип по умолчанию — `guard`, мундира нет).
const HARBOR_GUARD := "Actors/QuayPatrol"

var session: MissionSession


func after_each() -> void:
	session = null
	await SceneHelpers.teardown(get_tree())


## Мундир охраны даёт тот же цвет, что у охраны гавани давал `outfit_tint` визуала: вид гавани прежний.
func test_guard_coat_is_harbor_sample() -> void:
	var harbor_tint: Variant = _prop(GUARD_SCENE, "Visual", &"outfit_tint")
	assert_not_null(harbor_tint, "в guard.tscn у визуала записан outfit_tint")
	var harbor_state := (load(HARBOR_SCENE) as PackedScene).get_state()
	assert_gt(_node_index(harbor_state, HARBOR_GUARD), -1, "охранник гавани есть в сцене")
	assert_null(_prop(HARBOR_SCENE, HARBOR_GUARD, &"coat"), "у охранника гавани в сцене мундира нет")
	assert_eq(_coat_color(GUARD_COAT), harbor_tint, "guard_coat.tres — цвет охраны гавани")


## Охранник из сцены без `coat` берёт мундир своего архетипа; заданный в узле мундир главнее.
func test_scene_guard_without_coat_takes_archetype_coat() -> void:
	var guard := _scene_guard(&"guard", null)
	assert_not_null(guard.coat, "у охранника без мундира в узле мундир архетипа")
	if guard.coat != null:
		assert_eq(guard.coat.resource_path, GUARD_COAT, "архетип guard — guard_coat.tres")
	var noble := _scene_guard(&"noble", null)
	assert_not_null(noble.coat, "у цели без мундира в узле мундир архетипа")
	if noble.coat != null:
		assert_eq(noble.coat.resource_path, NOBLE_COAT, "архетип noble — noble_coat.tres")
	var own := load(NOBLE_COAT) as Material
	assert_eq(_scene_guard(&"guard", own).coat, own, "мундир, заданный в узле, не заменяется")


## Собранная охрана полигона и охранник гавани (архетип и мундир — из сцены гавани) одеты одинаково:
## один мундир и тот же итоговый цвет костюма.
func test_polygon_and_harbor_guards_share_one_coat() -> void:
	session = await MechanicsRig.boot(get_tree())
	var post := MechanicsRig.guard(session, POLYGON_POST)
	assert_eq(post.archetype, &"guard", "пост двора — guard")
	var harbor_archetype: Variant = _prop(HARBOR_SCENE, HARBOR_GUARD, &"archetype")
	var harbor := _scene_guard(&"guard" if harbor_archetype == null else harbor_archetype,
		_prop(HARBOR_SCENE, HARBOR_GUARD, &"coat"))
	assert_not_null(post.coat, "у охраны полигона мундир есть")
	assert_not_null(harbor.coat, "у охраны гавани мундир есть")
	if post.coat == null or harbor.coat == null:
		return
	assert_eq(post.coat.resource_path, GUARD_COAT, "полигон — guard_coat.tres")
	assert_eq(harbor.coat.resource_path, GUARD_COAT, "гавань — guard_coat.tres")
	assert_eq(_outfit_colors(harbor), _outfit_colors(post), "итоговый цвет костюма один")


## Охранник из `guard.tscn` вне уровня, как расставленный в сцене: архетип и мундир узла, затем `_ready`.
func _scene_guard(archetype: StringName, coat: Material) -> Guard:
	var guard := (load(GUARD_SCENE) as PackedScene).instantiate() as Guard
	guard.archetype = archetype
	guard.coat = coat
	add_child_autofree(guard)
	return guard


static func _coat_color(path: String) -> Color:
	return (load(path) as BaseMaterial3D).albedo_color


## Цвета поверхностей костюма (без головы и причёски) после перекраски визуалом.
static func _outfit_colors(guard: Guard) -> Array[Color]:
	var visual := guard.get_node(^"%Visual") as GuardVisual
	var out: Array[Color] = []
	for child in visual.skeleton.get_children():
		var mesh_instance := child as MeshInstance3D
		if mesh_instance == null or mesh_instance.has_meta(&"head_part"):
			continue
		for surface in mesh_instance.get_surface_override_material_count():
			var material := mesh_instance.get_surface_override_material(surface) as BaseMaterial3D
			if material != null:
				out.append(material.albedo_color)
	return out


## Значение свойства `property` узла по пути `node_path` от корня сцены `path`; `null`, если не записано.
static func _prop(path: String, node_path: String, property: StringName) -> Variant:
	var state := (load(path) as PackedScene).get_state()
	var node := _node_index(state, node_path)
	if node < 0:
		return null
	for index in state.get_node_property_count(node):
		if state.get_node_property_name(node, index) == property:
			return state.get_node_property_value(node, index)
	return null


## Индекс узла по пути от корня сцены (`Actors/QuayPatrol`); −1 — такого узла в сцене нет.
static func _node_index(state: SceneState, node_path: String) -> int:
	for node in state.get_node_count():
		if String(state.get_node_path(node)).trim_prefix("./") == node_path:
			return node
	return -1
