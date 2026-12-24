@tool
class_name KitAssembler
extends Node3D
## Собирает модульное оформление из KitPiece: по MultiMeshInstance3D на деталь.
##
## Меши деталей берутся из исходных сцен при загрузке (кэш общий на весь процесс), в сцену уровня
## пишутся только пути и трансформы. Дети создаются внутренними: в файл сцены они не попадают,
## а в редакторе сборка видна сразу.

@export var pieces: Array[KitPiece] = []:
	set(value):
		pieces = value
		if is_inside_tree():
			_rebuild()

## Дальность видимости мелких деталей (`KitPiece.small`), м; 0 — без ограничения. Из пресета графики
## без прозрачного перехода. Дальность — у всего мультимеша детали (по середине его
## охвата), а не у каждой копии: мелкие детали стоит держать отдельными KitPiece по комнатам.
var small_prop_range := 0.0:
	set(value):
		small_prop_range = value
		for child in get_children(true):
			if child.has_meta(&"kit_small"):
				(child as GeometryInstance3D).visibility_range_end = value

## Кэш: «путь#узел» → [меш, базис узла в его сцене].
static var _mesh_cache: Dictionary = {}


func _ready() -> void:
	_rebuild()


func _rebuild() -> void:
	for child in get_children(true):
		if child.has_meta(&"kit_built"):
			remove_child(child)
			child.queue_free()
	for piece in pieces:
		if piece == null or piece.transforms.is_empty():
			continue
		var entry := _mesh_for(piece.source, piece.node)
		if entry.is_empty():
			push_warning("KitAssembler %s: нет детали %s#%s" % [name, piece.source, piece.node])
			continue
		add_child(_build_instance(piece, entry[0] as Mesh, entry[1] as Basis), false, Node.INTERNAL_MODE_BACK)


func _build_instance(piece: KitPiece, mesh: Mesh, node_basis: Basis) -> MultiMeshInstance3D:
	var multimesh := MultiMesh.new()
	multimesh.transform_format = MultiMesh.TRANSFORM_3D
	multimesh.mesh = mesh
	multimesh.instance_count = piece.transforms.size()
	for i in piece.transforms.size():
		var placed := piece.transforms[i]
		multimesh.set_instance_transform(i, Transform3D(placed.basis * node_basis, placed.origin))
	var instance := MultiMeshInstance3D.new()
	instance.name = String(piece.node) if piece.node != &"" else piece.source.get_file().get_basename()
	instance.multimesh = multimesh
	instance.set_meta(&"kit_built", true)
	if not piece.cast_shadows:
		instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	if piece.small:
		instance.set_meta(&"kit_small", true)
		instance.visibility_range_end = small_prop_range
		instance.visibility_range_fade_mode = GeometryInstance3D.VISIBILITY_RANGE_FADE_DISABLED
	if piece.glass_override != null:
		_override_glass(instance, mesh, piece.glass_override)
	return instance


## У MultiMeshInstance3D нет материалов по поверхностям, поэтому стекло заменяется копией меша.
func _override_glass(instance: MultiMeshInstance3D, mesh: Mesh, glass: Material) -> void:
	var copy := mesh.duplicate() as Mesh
	for surface in copy.get_surface_count():
		var material := copy.surface_get_material(surface)
		if material != null and material.resource_name.to_lower().contains("glass"):
			copy.surface_set_material(surface, glass)
	instance.multimesh.mesh = copy


static func _mesh_for(source: String, node_name: StringName) -> Array:
	var key := "%s#%s" % [source, node_name]
	if _mesh_cache.has(key):
		return _mesh_cache[key]
	var result: Array = []
	var resource := load(source)
	if resource is Mesh:
		result = [resource, Basis.IDENTITY]
	elif resource is PackedScene:
		var scene := (resource as PackedScene).instantiate()
		var found: MeshInstance3D = null
		if node_name == &"":
			var all := scene.find_children("*", "MeshInstance3D", true, false)
			found = all[0] as MeshInstance3D if not all.is_empty() else null
		else:
			found = scene.find_child(String(node_name), true, false) as MeshInstance3D
		if found != null:
			result = [found.mesh, found.basis]
		scene.free()
	_mesh_cache[key] = result
	return result
