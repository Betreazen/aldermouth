class_name ArtVariant
extends Node3D
## Корень одного варианта оформления уровня (см. ArtVariantSwitcher). Геймплей не трогает: только вид.

## Имя для показа при переключении.
@export var display_name: String = ""
## Вариант строит свои «оболочки» зданий, поэтому коробки уровня из группы замены скрываются
## (коллизия и навмешь остаются).
@export var hides_replaceable_blocks: bool = false
