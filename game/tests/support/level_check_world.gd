class_name LevelCheckWorld
extends RefCounted
## Обстановка проверок уровня: данные уровня, собранный мир в своём `World3D`
## (SubViewport с `own_world_3d`: физика и карта навигации не смешиваются с другими тестами),
## карта навигации, решатель перемещений игрока и допуски из `metrics.toml [checks]`.

const TUNING_DIR := "res://data/tuning"
const BODY_RADIUS_PATH := "player.body.radius"
const STAND_EYE_HEIGHT_PATH := "player.body.stand_eye_height"
const JUMP_VELOCITY_PATH := "player.locomotion.jump_velocity"
const GRAVITY_PATH := "player.locomotion.gravity"

var level_id: String
var data_dir: String
var config: GameConfig
var data: Dictionary
var viewport: SubViewport
var world: Node3D
var map: RID
var traversal: TraversalSolver
var navmesh_tolerance: float
var floor_tolerance: float
var route_reach: float
var jamb_probe: float
var nav_ready_frames: int
var hang_samples: int
var blink_aim_steps: int
## Доли стороны для сетки выборки (`metrics.toml [checks] sample_fractions`).
var sample_fractions: Array[float] = []
var body_radius: float
var eye_height: float
var jump_apex: float


## Данные уровня из `dir` (без мира): для проверок 1–2 и для подготовки `open`.
static func load_data(id: String, dir: String) -> LevelCheckWorld:
	var out := LevelCheckWorld.new()
	out.level_id = id
	out.data_dir = dir
	out.config = GameConfig.load_from(TUNING_DIR)
	var level := LevelData.load(dir, out.config)
	out.data = level.to_dictionary()
	if out.data.is_empty():
		return out
	var checks: Dictionary = (out.data["metrics"] as Dictionary)["checks"]
	out.navmesh_tolerance = float(checks["navmesh_distance"])
	out.floor_tolerance = float(checks["floor_height"])
	out.route_reach = float(checks["route_reach"])
	out.jamb_probe = float(checks["jamb_probe"])
	out.nav_ready_frames = int(checks["nav_ready_frames"])
	out.hang_samples = int(checks["hang_samples"])
	out.blink_aim_steps = int(checks["blink_aim_steps"])
	for f: Variant in checks["sample_fractions"]:
		out.sample_fractions.append(float(f))
	out.body_radius = out.config.value(BODY_RADIUS_PATH)
	out.eye_height = out.config.value(STAND_EYE_HEIGHT_PATH)
	var jump: float = out.config.value(JUMP_VELOCITY_PATH)
	out.jump_apex = jump * jump / (2.0 * float(out.config.value(GRAVITY_PATH)))
	return out


## Ставит мир `world_node` (собранная сцена или сборка в памяти) под `parent` в свой `World3D` и ждёт
## карту навигации. Возвращает false, если навигация не поднялась.
func open(parent: Node, world_node: Node3D) -> bool:
	viewport = SubViewport.new()
	viewport.own_world_3d = true
	viewport.disable_3d = false
	viewport.size = Vector2i(2, 2)
	viewport.render_target_update_mode = SubViewport.UPDATE_DISABLED
	parent.add_child(viewport)
	world = world_node
	viewport.add_child(world)
	map = world.get_world_3d().navigation_map
	traversal = TraversalSolver.create(config, PhysicsLayers.TRAVERSAL_GEOMETRY, PhysicsLayers.TRAVERSAL_BODY)
	var start := start_position()
	for i in nav_ready_frames:
		await parent.get_tree().physics_frame
		if not NavigationServer3D.map_get_path(map, start, start + Vector3.RIGHT, false).is_empty():
			return true
	return false


## Берёт поднятый мир у `other` (данные — свои): испорченная копия данных против собранного мира.
func share_world(other: LevelCheckWorld) -> void:
	viewport = null
	world = other.world
	map = other.map
	traversal = other.traversal


func close() -> void:
	if viewport != null:
		viewport.queue_free()
		viewport = null


## Собранный мир уровня из `levels/<id>/generated/`, если он есть.
static func built_world(id: String) -> Node3D:
	var path := LevelReport.generated_dir(id) + id + "_world.tscn"
	if not ResourceLoader.exists(path):
		return null
	return (load(path) as PackedScene).instantiate() as Node3D


## Мир, собранный в памяти по данным `data` (для испорченных копий): сборка и запекание навмеша.
static func build_in_memory(data_dict: Dictionary, cfg: GameConfig, parent: Node) -> Node3D:
	var built := LevelBuilder.build_world(data_dict, cfg)
	parent.add_child(built)
	await parent.get_tree().physics_frame
	var navmesh := LevelNavigation.bake(built, data_dict, cfg)
	parent.remove_child(built)
	LevelBuilder.navigation_region(built).navigation_mesh = navmesh
	return built


func start_position() -> Vector3:
	return LevelDataMath.point(((data["level"] as Dictionary)["start"] as Dictionary)["position"])


## Точка лежит на навмеше: ближайшая точка навмеша не дальше допуска.
func on_navmesh(p: Vector3) -> bool:
	return NavigationServer3D.map_get_closest_point(map, p).distance_to(p) <= navmesh_tolerance


## Путь по навмешу со слоями `layers` из `a` доходит до `b` (до ближайшей к `b` точки навмеша).
func reaches(a: Vector3, b: Vector3, layers: int) -> bool:
	if not on_navmesh(b):
		return false
	var path := NavigationServer3D.map_get_path(map, a, b, true, layers)
	if path.is_empty():
		return false
	return path[path.size() - 1].distance_to(NavigationServer3D.map_get_closest_point(map, b)) <= route_reach


## Тело игрока помещается в точке (стоя или в приседе).
func fits(feet: Vector3, crouching: bool, exclude: Array[RID] = []) -> bool:
	return traversal.body_fits(world, feet, crouching, exclude)


## Первое попадание луча по слою `world` или пустой словарь.
func ray(from: Vector3, to: Vector3, exclude: Array[RID] = []) -> Dictionary:
	var query := PhysicsRayQueryParameters3D.create(from, to, PhysicsLayers.WORLD, exclude)
	return world.get_world_3d().direct_space_state.intersect_ray(query)


## Пол под точкой: высота первого попадания луча вниз не дальше `depth` или NAN.
func floor_below(p: Vector3, depth: float) -> float:
	var hit := ray(p, p + Vector3.DOWN * depth)
	return (hit["position"] as Vector3).y if not hit.is_empty() else NAN


## Все двери мира.
func doors() -> Array[Door]:
	var out: Array[Door] = []
	for node in world.find_children("*", "Door", true, false):
		out.append(node as Door)
	return out


## RID всех дверей: проверки проёмов смотрят сквозь створки (дверь можно открыть).
func door_rids() -> Array[RID]:
	var out: Array[RID] = []
	for door in doors():
		out.append(door.get_rid())
	return out


## Все лестницы руками мира.
func ladders() -> Array[Ladder]:
	var out: Array[Ladder] = []
	for node in world.find_children("*", "Ladder", true, false):
		out.append(node as Ladder)
	return out


## Здание по id или пустой словарь.
func building(id: String) -> Dictionary:
	for b: Dictionary in data["buildings"]:
		if b["id"] == id:
			return b
	return {}


## Комната по id (с id здания в `building`) или пустой словарь.
func room(id: String) -> Dictionary:
	for b: Dictionary in data["buildings"]:
		for r: Dictionary in b["rooms"]:
			if r["id"] == id:
				var out := r.duplicate()
				out["building"] = b["id"]
				return out
	return {}


## Копия папки данных `from` в `to` (для испорченных копий в `user://`).
static func copy_dir(from: String, to: String) -> void:
	DirAccess.make_dir_recursive_absolute(to)
	for name in DirAccess.get_files_at(from):
		DirAccess.copy_absolute(from.path_join(name), to.path_join(name))
	for sub in DirAccess.get_directories_at(from):
		copy_dir(from.path_join(sub), to.path_join(sub))


## Заменяет в файле `path` текст `what` на `with`; false, если текста нет.
static func edit(path: String, what: String, with: String) -> bool:
	var text := FileAccess.get_file_as_string(path)
	if not text.contains(what):
		return false
	var file := FileAccess.open(path, FileAccess.WRITE)
	file.store_string(text.replace(what, with))
	file.close()
	return true
