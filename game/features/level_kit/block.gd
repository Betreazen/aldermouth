@tool
class_name Block
extends StaticBody3D
## Блок для сборки уровня: коробка с коллизией и материалом. Начало координат — в центре нижней грани,
## поэтому блок ставится на пол координатой y = 0.
##
## Меш и форму коллизии блок создаёт сам из `size`, внутренними детьми: в файл сцены они не пишутся,
## размер меняется прямо в инспекторе.

@export var size: Vector3 = Vector3.ONE:
	set(value):
		size = value
		_rebuild()
@export var material: Material:
	set(value):
		material = value
		_rebuild()

var _mesh_instance: MeshInstance3D
var _shape_node: CollisionShape3D


func _ready() -> void:
	_rebuild()


func _rebuild() -> void:
	if not is_inside_tree():
		return
	if _mesh_instance == null:
		_mesh_instance = MeshInstance3D.new()
		add_child(_mesh_instance, false, Node.INTERNAL_MODE_FRONT)
		_shape_node = CollisionShape3D.new()
		add_child(_shape_node, false, Node.INTERNAL_MODE_FRONT)
	var mesh := BoxMesh.new()
	mesh.size = size
	_mesh_instance.mesh = mesh
	_mesh_instance.material_override = material
	_mesh_instance.position = Vector3(0.0, size.y * 0.5, 0.0)
	var shape := BoxShape3D.new()
	shape.size = size
	_shape_node.shape = shape
	_shape_node.position = _mesh_instance.position
