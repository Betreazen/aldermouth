@tool
class_name PropFixture
extends Node3D
## Проп с подменой материалов и, если задан `lamp`, со своим светом (фонарь).
##
## Модель и свет создаются при загрузке внутренними детьми: в файл сцены пишутся только ссылки на
## модель, материалы и LampPreset (вид лампы). Числа лампы (`lamps.toml`) и затухание (пресет графики)
## раздаёт уровень при загрузке через `configure`.
## Модель светильника кладётся на отдельный слой отрисовки FIXTURE_LAYER, а свет фонарей этот слой
## не затеняет: иначе каркас фонаря отбросил бы на мостовую тень-звезду от собственной лампы.
## Камера и луна слой видят как обычно.

## Слой отрисовки 20: модели светильников.
const FIXTURE_LAYER := 1 << 19
const ALL_LAYERS := (1 << 20) - 1

## Модель (glTF/glb). Пусто — светильник без модели (свет из-под карниза, из окна и т. п.).
@export var model: PackedScene:
	set(value):
		model = value
		_refresh()
## Материал на все поверхности модели, кроме подменённых по имени. Пусто — свои материалы модели.
@export var body_material: Material:
	set(value):
		body_material = value
		_refresh()
## Подмена по имени материала поверхности: подстрока имени (без учёта регистра) → материал.
## Так стекло и лампа фонаря получают светящиеся материалы.
@export var surface_materials: Dictionary[String, Material] = {}:
	set(value):
		surface_materials = value
		_refresh()
## Свет светильника. Пусто — просто проп.
@export var lamp: LampPreset:
	set(value):
		lamp = value
		_refresh()
## Светильник хочет тень; она включается, только если пресет её допускает (`can_cast_shadow`).
## Дорого: в уровне таких светильников немного.
@export var casts_shadows := false:
	set(value):
		casts_shadows = value
		_refresh()

## Ключи чисел лампы (`lamps.toml [presets.<id>]`) и затухания (пресет графики).
const REACH := "reach"
const ENERGY := "energy"
const ATTENUATION := "attenuation"
## Ориентир: своя дальность затухания — только для вида.
const LANDMARK_VIEW_RANGE := "landmark_view_range"
const FADE_BEGIN := "light_fade_begin"
const FADE_LENGTH := "light_fade_length"
const SHADOW_FADE_BEGIN := "shadow_fade_begin"

var _light: OmniLight3D
## Числа лампы из `lamps.toml` и затухание из пресета графики (`configure`).
var _stats: Dictionary = {}
var _fade: Dictionary = {}


## Свет светильника (null, если `lamp` не задан). Для будущей проверки «стоит ли игрок на свету».
func get_light() -> OmniLight3D:
	return _light


## Числа лампы (`reach`, `energy`, `attenuation` из `lamps.toml`) и затухание (`light_fade_begin`,
## `light_fade_length`, `shadow_fade_begin` из пресета графики). Раздаёт уровень при загрузке.
func configure(stats: Dictionary, fade: Dictionary) -> void:
	_stats = stats
	_fade = fade
	if _light != null:
		_apply_numbers(_light)


func _ready() -> void:
	_rebuild()


func _refresh() -> void:
	if is_node_ready():
		_rebuild()


func _rebuild() -> void:
	for child in get_children(true):
		if child.has_meta(&"fixture_built"):
			remove_child(child)
			child.queue_free()
	_light = null
	if model != null:
		var instance := model.instantiate() as Node3D
		instance.set_meta(&"fixture_built", true)
		add_child(instance, false, Node.INTERNAL_MODE_BACK)
		_dress(instance)
	if lamp != null:
		_light = _build_light()
		_light.set_meta(&"fixture_built", true)
		add_child(_light, false, Node.INTERNAL_MODE_BACK)


func _dress(instance: Node3D) -> void:
	for node in instance.find_children("*", "MeshInstance3D", true, false):
		var mesh_instance := node as MeshInstance3D
		if lamp != null:
			mesh_instance.layers = FIXTURE_LAYER
		if mesh_instance.mesh == null:
			continue
		for surface in mesh_instance.mesh.get_surface_count():
			var replacement := _material_for(mesh_instance.mesh.surface_get_material(surface))
			if replacement != null:
				mesh_instance.set_surface_override_material(surface, replacement)


func _material_for(original: Material) -> Material:
	var material_name := original.resource_name.to_lower() if original != null else ""
	for key: String in surface_materials:
		if material_name.contains(key.to_lower()):
			return surface_materials[key]
	return body_material


func _build_light() -> OmniLight3D:
	var light := OmniLight3D.new()
	light.name = "Light"
	light.position = lamp.offset
	light.light_color = lamp.color
	light.light_indirect_energy = lamp.indirect_energy
	light.light_specular = lamp.specular
	light.light_volumetric_fog_energy = lamp.fog_energy
	light.shadow_caster_mask = ALL_LAYERS & ~FIXTURE_LAYER
	_apply_numbers(light)
	return light


## Числа лампы и затухание — из данных, если уровень их уже раздал (`configure`). Без них (в
## редакторе) — значения Godot по умолчанию.
func _apply_numbers(light: OmniLight3D) -> void:
	light.shadow_enabled = casts_shadows and lamp.can_cast_shadow
	if not _stats.is_empty():
		light.omni_range = float(_stats[REACH])
		light.light_energy = float(_stats[ENERGY])
		light.omni_attenuation = float(_stats[ATTENUATION])
	if not _fade.is_empty():
		light.distance_fade_enabled = true
		# Ориентир виден издалека: гаснет на своей дальности, а не по пресету графики. Это только
		# вид: освещённость для стелса ядро считает по `reach`.
		light.distance_fade_begin = float(_stats.get(LANDMARK_VIEW_RANGE, _fade[FADE_BEGIN]))
		light.distance_fade_length = float(_fade[FADE_LENGTH])
		light.distance_fade_shadow = float(_fade[SHADOW_FADE_BEGIN])
