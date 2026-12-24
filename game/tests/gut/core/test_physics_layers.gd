extends GutTest
## Таблица слоёв `PhysicsLayers` совпадает с `project.godot` и с числами масок в сценах.
## Сцены хранят маски числами (формат Godot), поэтому сверяются значения, а не текст.

## Бит слоя → номер слоя и имя в `[layer_names]` project.godot.
const LAYERS := [
	[PhysicsLayers.WORLD, 1, "world"],
	[PhysicsLayers.PLAYER, 2, "player"],
	[PhysicsLayers.ACTORS, 3, "actors"],
	[PhysicsLayers.BODIES, 4, "bodies"],
	[PhysicsLayers.TRIGGERS, 5, "triggers"],
]


func test_layer_bits_match_project_layer_names() -> void:
	for layer: Array in LAYERS:
		var number: int = layer[1]
		assert_eq(layer[0], 1 << (number - 1), "бит слоя %d" % number)
		assert_eq(ProjectSettings.get_setting("layer_names/3d_physics/layer_%d" % number), layer[2],
			"имя слоя %d в project.godot" % number)


func test_layer_bits_do_not_overlap() -> void:
	var seen := 0
	for layer: Array in LAYERS:
		var bits: int = layer[0]
		assert_eq(seen & bits, 0, "слой %d не пересекается с другими" % layer[1])
		seen |= bits


func test_mission_session_masks_match_named_masks() -> void:
	var session := "res://app/mission_session.tscn"
	assert_eq(_prop(session, "MissionSession", &"traversal_geometry_mask"), PhysicsLayers.TRAVERSAL_GEOMETRY)
	assert_eq(_prop(session, "MissionSession", &"traversal_body_mask"), PhysicsLayers.TRAVERSAL_BODY)
	assert_eq(_prop(session, "WorldHost", &"vision_mask"), PhysicsLayers.VISION)
	assert_eq(_prop(session, "WorldHost", &"hearing_mask"), PhysicsLayers.HEARING)


func test_actor_scenes_use_named_layers() -> void:
	var player := "res://features/player/player.tscn"
	assert_eq(_prop(player, "Player", &"collision_layer"), PhysicsLayers.PLAYER)
	assert_eq(_prop(player, "Player", &"collision_mask"), PhysicsLayers.WORLD | PhysicsLayers.ACTORS)
	var guard := "res://features/guard/guard.tscn"
	assert_eq(_prop(guard, "Guard", &"collision_layer"), PhysicsLayers.ACTORS)
	assert_eq(_prop(guard, "Guard", &"collision_mask"), PhysicsLayers.WORLD)


func test_extraction_zones_use_named_layers() -> void:
	for level: String in ["res://levels/harbor_district/harbor_district.tscn",
			"res://features/mission/extraction_zone.tscn"]:
		assert_eq(_prop(level, "Extraction", &"collision_layer"), PhysicsLayers.TRIGGERS, level)
		assert_eq(_prop(level, "Extraction", &"collision_mask"), PhysicsLayers.PLAYER, level)


## Значение свойства `property` узла `node_name`, записанное в сцене `path`; `null`, если не записано.
func _prop(path: String, node_name: String, property: StringName) -> Variant:
	var state := (load(path) as PackedScene).get_state()
	for node in state.get_node_count():
		if state.get_node_name(node) != StringName(node_name):
			continue
		for index in state.get_node_property_count(node):
			if state.get_node_property_name(node, index) == property:
				return state.get_node_property_value(node, index)
	return null
