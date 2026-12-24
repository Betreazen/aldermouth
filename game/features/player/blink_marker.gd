class_name BlinkMarker
extends MeshInstance3D
## Метка места прибытия телепорта. Цвет показывает исход: встать, повиснуть или упасть.
## Для падения метка стоит там, куда игрок упадёт.

@export var stand_color: Color = Color.WHITE
@export var hang_color: Color = Color.WHITE
@export var fall_color: Color = Color.WHITE

var _material: StandardMaterial3D


func _ready() -> void:
	top_level = true
	visible = false
	_material = material_override as StandardMaterial3D


## Метка в `at` с цветом исхода `outcome` (`TraversalSolver.OUTCOME_*`).
func show_at(at: Vector3, outcome: int) -> void:
	global_position = at
	if not visible:
		# Метка появляется на месте, а не «прилетает» из прошлой точки.
		reset_physics_interpolation()
	visible = true
	_material.albedo_color = _color_for(outcome)


func hide_marker() -> void:
	visible = false


func _color_for(outcome: int) -> Color:
	match outcome:
		TraversalSolver.OUTCOME_HANG:
			return hang_color
		TraversalSolver.OUTCOME_FALL:
			return fall_color
		_:
			return stand_color
