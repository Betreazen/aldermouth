class_name ArtVariantSwitcher
extends Node3D
## Переключатель вариантов оформления уровня: держит загруженным ровно один ArtVariant.
##
## Варианты — отдельные сцены (только визуал). Коробки уровня из `replaceable_group` скрываются,
## если вариант заменяет их своими оболочками: видимость не влияет ни на коллизии, ни на навмешь.
## Интерфейса и ввода здесь нет: листать варианты в отладочной сборке —
## `ArtVariantPicker` (`features/debug/`).

signal variant_changed(index: int, display_name: String)

@export var variants: Array[PackedScene] = []
@export var default_index: int = 0
@export var replaceable_group: StringName = &"art_replaceable"

var _index: int = -1
var _current: ArtVariant


func _ready() -> void:
	if not variants.is_empty():
		select(clampi(default_index, 0, variants.size() - 1))


func variant_count() -> int:
	return variants.size()


func current_index() -> int:
	return _index


func current_name() -> String:
	return _current.display_name if _current != null else ""


## Загружает вариант `index` и освобождает прежний.
func select(index: int) -> void:
	if index < 0 or index >= variants.size():
		push_error("Вариант оформления %d вне диапазона 0..%d" % [index, variants.size() - 1])
		return
	if _current != null:
		remove_child(_current)
		_current.queue_free()
	_current = variants[index].instantiate() as ArtVariant
	_index = index
	add_child(_current)
	for block in get_tree().get_nodes_in_group(replaceable_group):
		if owner == null or owner.is_ancestor_of(block):
			(block as Node3D).visible = not _current.hides_replaceable_blocks
	print("Оформление: %s (%d/%d)" % [_current.display_name, index + 1, variants.size()])
	variant_changed.emit(index, _current.display_name)
