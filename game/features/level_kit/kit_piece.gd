class_name KitPiece
extends Resource
## Одна деталь модульного кита и все места, где она стоит. Читает KitAssembler.
##
## Источник — сцена (glTF) или ресурс Mesh. В сцене деталь ищется по имени узла (`node`); пустое имя —
## первый MeshInstance3D. Так из «раскладки» кита (все детали в одном glTF) берётся одна деталь без
## копирования мешей в проект.

## Путь к сцене (glTF) или к ресурсу Mesh.
@export var source: String = ""
## Имя узла-детали в сцене; пусто — первый MeshInstance3D.
@export var node: StringName = &""
## Где стоит деталь (в координатах KitAssembler).
@export var transforms: Array[Transform3D] = []
@export var cast_shadows: bool = true
## Мелкий предмет интерьера: виден не дальше `small_prop_range` пресета графики.
@export var small: bool = false
## Поверхности, чей материал называется «…glass…», получают этот материал (светящиеся окна).
@export var glass_override: Material
