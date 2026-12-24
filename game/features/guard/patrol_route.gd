class_name PatrolRoute
extends Node3D
## Маршрут патруля: дочерние PatrolPoint в порядке обхода. Расставляется в редакторе уровня.


func points() -> Array[PatrolPoint]:
	var result: Array[PatrolPoint] = []
	for child in get_children():
		if child is PatrolPoint:
			result.append(child as PatrolPoint)
	return result
