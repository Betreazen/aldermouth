class_name LevelNavigation
extends RefCounted
## Навмеш уровня: один на уровень, запекается при сборке по коллизии всей сборки при
## закрытых дверях; вода — запрет `add_projected_obstruction`, иначе навмеш ляжет на дно канала.
## Параметры агента — `guards.toml [navigation]`; через двери — `NavigationLink3D` (LevelDoors).
##
## Слои навигации — `LevelDataMath.GENERAL_LAYER` и `LevelDataMath.key_layer` (бит ключа у запертой
## двери и у охранника с этим ключом).

const CELL_SIZE_PATH := "guards.navigation.cell_size"
const CELL_HEIGHT_PATH := "guards.navigation.cell_height"
const AGENT_RADIUS_PATH := "guards.navigation.agent_radius"
const AGENT_HEIGHT_PATH := "guards.navigation.agent_height"
const AGENT_MAX_CLIMB_PATH := "guards.navigation.agent_max_climb"
const AGENT_MAX_SLOPE_PATH := "guards.navigation.agent_max_slope_deg"


## Пустой навмеш с параметрами агента из настроек: запекание по коллизиям слоя `world`.
static func new_navmesh(config: GameConfig) -> NavigationMesh:
	var navmesh := NavigationMesh.new()
	navmesh.geometry_parsed_geometry_type = NavigationMesh.PARSED_GEOMETRY_STATIC_COLLIDERS
	navmesh.geometry_collision_mask = PhysicsLayers.WORLD
	navmesh.cell_size = config.value(CELL_SIZE_PATH)
	navmesh.cell_height = config.value(CELL_HEIGHT_PATH)
	navmesh.agent_radius = config.value(AGENT_RADIUS_PATH)
	navmesh.agent_height = config.value(AGENT_HEIGHT_PATH)
	navmesh.agent_max_climb = config.value(AGENT_MAX_CLIMB_PATH)
	navmesh.agent_max_slope = config.value(AGENT_MAX_SLOPE_PATH)
	return navmesh


## Запекает навмеш по миру `world` (узел должен быть в дереве: разбор коллизий идёт по нему) и воде
## из данных `data`. Синхронно: сборщик работает без окна.
static func bake(world: Node3D, data: Dictionary, config: GameConfig) -> NavigationMesh:
	var navmesh := new_navmesh(config)
	var source := NavigationMeshSourceGeometryData3D.new()
	NavigationServer3D.parse_source_geometry_data(navmesh, source, world)
	for pool in all_water(data):
		var rect := LevelDataMath.plan_rect(pool["rect"])
		var bottom := float(pool["surface_y"]) - float(pool["depth"])
		var outline := PackedVector3Array([
			Vector3(rect.position.x, bottom, rect.position.y),
			Vector3(rect.end.x, bottom, rect.position.y),
			Vector3(rect.end.x, bottom, rect.end.y),
			Vector3(rect.position.x, bottom, rect.end.y),
		])
		source.add_projected_obstruction(outline, bottom, float(pool["surface_y"]) - bottom, false)
	NavigationServer3D.bake_from_source_geometry_data(navmesh, source)
	return navmesh


## Вся вода уровня: улица и здания.
static func all_water(data: Dictionary) -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	for pool: Dictionary in (data["outdoor"] as Dictionary)["water"]:
		out.append(pool)
	for b: Dictionary in data["buildings"]:
		for pool: Dictionary in b["water"]:
			out.append(pool)
	return out

