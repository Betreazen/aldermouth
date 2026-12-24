class_name PatrolPoint
extends Marker3D
## Точка маршрута патруля.

## Сколько охранник стоит в этой точке, с. Поворот к `facing` входит в это время.
@export_range(0.0, 60.0, 0.1, "suffix:s") var wait_seconds: float = 0.0
## Куда смотреть, стоя в точке: направление на плане `(x, z)`, как `facing` в `placement.toml`.
## `Vector2.ZERO` — без поворота: стоит лицом туда, куда пришёл. Поворачивает ядро (мозг охраны).
@export var facing: Vector2 = Vector2.ZERO
