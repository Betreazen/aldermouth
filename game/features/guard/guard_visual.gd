class_name GuardVisual
extends Node3D
## Внешний вид охранника: костюм Quaternius, голова из базового тела того же скелета и анимации из
## Universal Animation Library, которые AnimationTree смешивает по скорости и тревоге.
##
## Логики здесь нет: визуал только читает скорость тела и состояние датчика своего охранника.
## Пороги смешивания лежат в сцене (точки BlendSpace1D у AnimationTree), а не в коде.

## Источник анимаций. Кости у библиотеки, костюмов и базовых тел одни (65 костей UE-манекена),
## поэтому клипы играют на костюме без ретаргетинга поворотов. Пропорции разные: см. `HIPS_BONE`.
const ANIMATION_SOURCE := "res://assets/third_party/quaternius/universal_animation_library/UAL1_Standard.glb"
## Кость таза. Клипы двигают таз абсолютной высотой манекена библиотеки (в покое 0,917 м), а таз
## костюма в покое выше (0,958 м): без поправки ступни уходили под пол на 4–5 см. Высоту дорожек
## поправляет `Skeleton3D.motion_scale` — отношение высот таза в покое, как при ретаргетинге Godot.
const HIPS_BONE := &"pelvis"
## Источник головы: из полного тела оставляем только голову и шею, иначе тело пробивает одежду.
const HEAD_SOURCE := "res://assets/third_party/quaternius/universal_base_characters/base_characters/Superhero_Male_FullBody.gltf"
const HEAD_BONES: Array[StringName] = [&"Head", &"neck_01"]
## Вершина остаётся в голове, если на кости головы и шеи приходится не меньше этой доли веса.
const HEAD_WEIGHT_THRESHOLD := 0.5

const PARAM_STATE := &"parameters/state/transition_request"
const PARAM_CALM := &"parameters/calm/blend_position"
const PARAM_SEARCH := &"parameters/search/blend_position"

## Скелет костюма: к нему крепятся голова и причёска.
@export var skeleton: Skeleton3D
@export var animation_tree: AnimationTree
## Капюшон костюма. Без капюшона показывается причёска.
@export var hood: MeshInstance3D
## Капюшон до связи с настройками (редактор, стенд без контекста). В игре признак задаёт архетип в
## данных (`guards.archetypes.<имя>.hood`): охранник зовёт `set_hood`, данные главнее сцены.
@export var show_hood: bool = true
@export var hair_scene: PackedScene
## Цвет, на который умножается текстура костюма без «мундира» (тёмная холодная форма охраны).
@export var outfit_tint: Color = Color(1, 1, 1, 1)
## Сглаживание скорости для смешивания, 1/с.
@export_range(0.1, 40.0, 0.1, "suffix:1/s") var speed_smoothing: float = 10.0
## Точки тела для восприятия (`PerceptionPoints`: голова, туловище, ноги): каждая следует за
## своей костью, чтобы лежащее тело было на земле, а точки — вдоль тела.
@export var torso_point: Node3D
@export var torso_bone: StringName = &"spine_02"
@export var head_point: Node3D
@export var head_bone: StringName = &"Head"
@export var legs_point: Node3D
@export var legs_bone: StringName = &"calf_l"
## Подъём точек тела над костью, м: луч к лежащему телу не должен цепляться за пол.
@export_range(0.0, 1.0, 0.01, "suffix:m") var body_point_lift: float = 0.2

static var _shared_library: AnimationLibrary
## Высота таза манекена библиотеки в покое, м (в осях скелета).
static var _shared_source_hips_height: float = 0.0
static var _shared_head: Array[Dictionary] = []

var _guard: Guard
var _speed: float = 0.0
var _dead: bool = false
## Точки тела и индексы их костей — только найденные (узел задан, кость есть в скелете).
var _body_points: Array[Node3D] = []
var _body_bones := PackedInt32Array()
## Причёска под снятым капюшоном; создаётся при первом снятии.
var _hair: Array[MeshInstance3D] = []


func _ready() -> void:
	_guard = get_parent() as Guard
	_attach_head()
	set_hood(show_hood)
	_apply_tint(outfit_tint)
	_bind_body_point(torso_point, torso_bone)
	_bind_body_point(head_point, head_bone)
	_bind_body_point(legs_point, legs_bone)
	animation_tree.add_animation_library(&"", _animation_library())
	skeleton.motion_scale = _motion_scale()
	animation_tree.active = true


func _process(delta: float) -> void:
	if _guard == null:
		return
	var horizontal := Vector3(_guard.velocity.x, 0.0, _guard.velocity.z).length()
	_speed = lerpf(_speed, 0.0 if _dead else horizontal, 1.0 - exp(-speed_smoothing * delta))
	animation_tree.set(PARAM_CALM, _speed)
	animation_tree.set(PARAM_SEARCH, _speed)
	if not _dead:
		animation_tree.set(PARAM_STATE, _state_input())
	_follow_body_points()


## Капюшон или открытая голова с причёской (цель без капюшона отличима силуэтом). Можно звать
## повторно: причёска создаётся один раз, дальше только переключается видимость.
func set_hood(shown: bool) -> void:
	show_hood = shown
	if hood != null:
		hood.visible = shown
	if not shown and _hair.is_empty():
		_attach_hair()
	for mesh_instance in _hair:
		mesh_instance.visible = not shown


## Перекрашивает костюм в цвет «мундира» (материал `Guard.coat`) вместо `outfit_tint`: мундир задаёт
## итоговый множитель текстуры целиком. Поверх тёмного `outfit_tint` цель не стала бы светлее охраны
## (мундир цели светлее и насыщеннее охраны, а не только другого оттенка).
func apply_coat(coat: Material) -> void:
	if coat is BaseMaterial3D:
		_apply_tint((coat as BaseMaterial3D).albedo_color)


## Устранение: анимация падения вместо живого смешивания.
func play_death() -> void:
	_dead = true
	animation_tree.set(PARAM_STATE, &"dead")


func _state_input() -> StringName:
	var state := _guard.awareness_code()
	if state == WorldHost.AWARENESS_SEARCHING:
		return &"search"
	return &"calm"


func _bind_body_point(point: Node3D, bone_name: StringName) -> void:
	if point == null:
		return
	var bone_index := skeleton.find_bone(bone_name)
	if bone_index < 0:
		push_error("GuardVisual: нет кости «%s» для точки тела «%s» — ядро не примет тело без неё"
			% [bone_name, point.name])
		return
	_body_points.append(point)
	_body_bones.append(bone_index)


func _follow_body_points() -> void:
	for i in _body_points.size():
		var bone := skeleton.global_transform * skeleton.get_bone_global_pose(_body_bones[i])
		_body_points[i].global_position = bone.origin + Vector3.UP * body_point_lift


func _apply_tint(tint: Color) -> void:
	for mesh_instance in _outfit_meshes():
		for surface in mesh_instance.mesh.get_surface_count():
			var source := mesh_instance.mesh.surface_get_material(surface) as BaseMaterial3D
			if source == null:
				continue
			var tinted := source.duplicate() as BaseMaterial3D
			tinted.albedo_color = source.albedo_color * tint
			mesh_instance.set_surface_override_material(surface, tinted)


func _outfit_meshes() -> Array[MeshInstance3D]:
	var result: Array[MeshInstance3D] = []
	for child in skeleton.get_children():
		if child is MeshInstance3D and not child.has_meta(&"head_part"):
			result.append(child as MeshInstance3D)
	return result


func _attach_head() -> void:
	for part in _head_parts():
		var mesh_instance := MeshInstance3D.new()
		mesh_instance.name = part[&"name"]
		mesh_instance.mesh = part[&"mesh"]
		mesh_instance.skin = part[&"skin"]
		mesh_instance.set_meta(&"head_part", true)
		skeleton.add_child(mesh_instance)
		mesh_instance.skeleton = NodePath("..")


func _attach_hair() -> void:
	if hair_scene == null:
		return
	var hair_root := hair_scene.instantiate()
	for node in hair_root.find_children("*", "MeshInstance3D", true, false):
		var source := node as MeshInstance3D
		var mesh_instance := MeshInstance3D.new()
		mesh_instance.name = source.name
		mesh_instance.mesh = source.mesh
		mesh_instance.skin = source.skin
		mesh_instance.set_meta(&"head_part", true)
		skeleton.add_child(mesh_instance)
		mesh_instance.skeleton = NodePath("..")
		_hair.append(mesh_instance)
	hair_root.free()


## Библиотека клипов UAL и высота таза её манекена, общие для всех охранников (грузятся один раз).
static func _animation_library() -> AnimationLibrary:
	if _shared_library == null:
		var source := (load(ANIMATION_SOURCE) as PackedScene).instantiate()
		var player := source.get_node(^"AnimationPlayer") as AnimationPlayer
		_shared_library = player.get_animation_library(&"")
		var source_skeleton := source.find_children("*", "Skeleton3D", true, false)[0] as Skeleton3D
		_shared_source_hips_height = _hips_height(source_skeleton)
		source.free()
	return _shared_library


## Поправка высоты дорожек клипов под рост костюма (см. `HIPS_BONE`); без кости таза — 1.
func _motion_scale() -> float:
	var source := _source_hips_height()
	var own := _hips_height(skeleton)
	if source <= 0.0 or own <= 0.0:
		var where := ANIMATION_SOURCE if source <= 0.0 else String(get_path())
		push_error("Нет кости таза %s в скелете %s — клипы без поправки роста" % [HIPS_BONE, where])
		return 1.0
	return own / source


static func _source_hips_height() -> float:
	_animation_library()
	return _shared_source_hips_height


## Высота таза скелета в покое, м, в осях скелета; 0 — кости таза нет. Равна высоте дорожки таза в
## клипах, пока корень (`root`) лежит на полу без сдвига: так у манекена UAL и у костюмов Quaternius.
static func _hips_height(target: Skeleton3D) -> float:
	var hips := target.find_bone(HIPS_BONE)
	return target.get_bone_global_rest(hips).origin.y if hips >= 0 else 0.0


## Части головы (меш, кожа, имя), общие для всех охранников: глаза, брови и голова с шеей,
## вырезанная из полного тела по весам костей.
static func _head_parts() -> Array[Dictionary]:
	if not _shared_head.is_empty():
		return _shared_head
	var source := (load(HEAD_SOURCE) as PackedScene).instantiate()
	var source_skeleton := source.find_children("*", "Skeleton3D", true, false)[0] as Skeleton3D
	for child in source_skeleton.get_children():
		var mesh_instance := child as MeshInstance3D
		if mesh_instance == null:
			continue
		var mesh := mesh_instance.mesh
		if mesh_instance.name.begins_with("SuperHero"):
			mesh = _head_only(mesh_instance.mesh as ArrayMesh, mesh_instance.skin, source_skeleton)
		_shared_head.append({&"name": mesh_instance.name, &"mesh": mesh, &"skin": mesh_instance.skin})
	source.free()
	return _shared_head


## Оставляет треугольники, у которых все вершины привязаны к голове и шее.
static func _head_only(source: ArrayMesh, skin: Skin, source_skeleton: Skeleton3D) -> ArrayMesh:
	var head_binds := {}
	for bind in skin.get_bind_count():
		var bone_name := skin.get_bind_name(bind)
		if bone_name == &"":
			bone_name = source_skeleton.get_bone_name(skin.get_bind_bone(bind))
		if HEAD_BONES.has(bone_name):
			head_binds[bind] = true
	var result := ArrayMesh.new()
	for surface in source.get_surface_count():
		var arrays := source.surface_get_arrays(surface)
		var bones: PackedInt32Array = arrays[Mesh.ARRAY_BONES]
		var weights: PackedFloat32Array = arrays[Mesh.ARRAY_WEIGHTS]
		var vertex_count := (arrays[Mesh.ARRAY_VERTEX] as PackedVector3Array).size()
		@warning_ignore("integer_division")
		var stride := bones.size() / vertex_count
		var keep := PackedByteArray()
		keep.resize(vertex_count)
		for vertex in vertex_count:
			var head_weight := 0.0
			for influence in stride:
				var slot := vertex * stride + influence
				if head_binds.has(bones[slot]):
					head_weight += weights[slot]
			keep[vertex] = 1 if head_weight >= HEAD_WEIGHT_THRESHOLD else 0
		var indices: PackedInt32Array = arrays[Mesh.ARRAY_INDEX]
		var kept := PackedInt32Array()
		for triangle in range(0, indices.size(), 3):
			if keep[indices[triangle]] and keep[indices[triangle + 1]] and keep[indices[triangle + 2]]:
				kept.append_array([indices[triangle], indices[triangle + 1], indices[triangle + 2]])
		if kept.is_empty():
			continue
		arrays[Mesh.ARRAY_INDEX] = kept
		var flags := source.surface_get_format(surface) & Mesh.ARRAY_FLAG_USE_8_BONE_WEIGHTS
		result.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays, [], {}, flags)
		result.surface_set_material(result.get_surface_count() - 1, source.surface_get_material(surface))
	return result
