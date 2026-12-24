class_name LevelBuilder
extends RefCounted
## Общий сборщик уровня: мир уровня из проверенных данных `LevelData.to_dictionary()`.
## Литералов уровней нет — всё из данных; числа геймплея — из `GameConfig`.
##
## Порядок обхода фиксирован (зоны, блоки, вода, лестницы, здания по именам файлов, двери, лестницы
## руками, свет, точки уровня): сборка повторяема. Навмеш запекается отдельно (`LevelNavigation`),
## потому что разбор коллизий требует мира в дереве сцены.

const NIGHT_SKY := preload("res://features/level/night_sky.tscn")
const EXTRACTION := preload("res://features/mission/extraction_zone.tscn")
const LAMP_PRESETS_DIR := "res://features/level_kit/lamp_presets/"
const SURFACE_SKIN_PATH := "abilities.ledge.surface_skin"


## Собирает мир уровня (без навмеша). Корень — `Node3D` «World», владелец всех узлов.
static func build_world(data: Dictionary, config: GameConfig) -> Node3D:
	var world := Node3D.new()
	world.name = "World"
	var level: Dictionary = data["level"]
	# Таблица «тип блока → заготовка» — на всю эту сборку (нет таблицы — пустая, покраска прежняя).
	LevelGeometry.use_block_materials((level.get("block_materials", {}) as Dictionary).duplicate())
	_sky(level, world)
	LevelOutdoor.build(data, LevelGeometry.group(world, "Outdoor", world), world)
	var buildings := LevelGeometry.group(world, "Buildings", world)
	var base_y := float(level["base_y"])
	var skin: float = config.value(SURFACE_SKIN_PATH)
	for b: Dictionary in data["buildings"]:
		LevelShells.build(b, base_y, skin, buildings, world)
	# Блоки построены: таблица больше не нужна и не должна перейти в чужую сборку или вызов.
	LevelGeometry.use_block_materials({})
	LevelDoors.build_doors(data, config, LevelGeometry.group(world, "Doors", world), world)
	LevelDoors.build_ladders(data, LevelGeometry.group(world, "Ladders", world), world)
	_lights(data, LevelGeometry.group(world, "Lights", world), world)
	var region := NavigationRegion3D.new()
	region.name = "Navigation"
	world.add_child(region)
	region.owner = world
	_points(level, world)
	return world


## Регион навигации собранного мира.
static func navigation_region(world: Node3D) -> NavigationRegion3D:
	return world.get_node(^"Navigation") as NavigationRegion3D


## Число узлов мира (для отчёта сборки).
static func count_nodes(node: Node) -> int:
	var count := 1
	for child in node.get_children():
		count += count_nodes(child)
	return count


static func _sky(level: Dictionary, world: Node3D) -> void:
	var sky := NIGHT_SKY.instantiate() as Node3D
	world.add_child(sky)
	sky.owner = world
	# Луна — узел вставленной сцены: её правки сохраняются только у редактируемой вставки.
	world.set_editable_instance(sky, true)
	var ambient: Dictionary = level["ambient"]
	var moon := sky.get_node(^"Moon") as DirectionalLight3D
	var direction := LevelDataMath.point(ambient["moon_direction"]).normalized()
	moon.basis = Basis.looking_at(direction)
	moon.light_energy = float(ambient["moon_strength"])


## Светильники `lights.toml`: `PropFixture` с пресетом вида лампы; лампа — в точке из данных, тень —
## если пресет её допускает. Числа лампы и затухание раздаёт уровень при загрузке (`LevelGraphics`).
static func _lights(data: Dictionary, parent: Node3D, owner: Node) -> void:
	for light: Dictionary in (data["lights"] as Dictionary)["lights"]:
		var path := LAMP_PRESETS_DIR + String(light["preset"]) + ".tres"
		var preset: LampPreset = load(path) as LampPreset if ResourceLoader.exists(path) else null
		if preset == null:
			push_error("светильник %s: нет пресета вида лампы %s" % [light["id"], path])
			continue
		var fixture := PropFixture.new()
		fixture.name = String(light["id"]).replace(".", "_")
		fixture.lamp = preset
		fixture.casts_shadows = preset.can_cast_shadow
		fixture.position = LevelDataMath.point(light["position"]) - preset.offset
		parent.add_child(fixture)
		fixture.owner = owner


## Точка появления игрока и зона эвакуации из `level.toml`.
static func _points(level: Dictionary, world: Node3D) -> void:
	var start: Dictionary = level["start"]
	var spawn := Marker3D.new()
	spawn.name = "PlayerSpawn"
	spawn.position = LevelDataMath.point(start["position"])
	var facing: Array = start["facing"]
	spawn.rotation.y = atan2(-float(facing[0]), -float(facing[1]))
	world.add_child(spawn)
	spawn.owner = world
	var extraction: Dictionary = level["extraction"]
	var lo := LevelDataMath.point(extraction["min"])
	var hi := LevelDataMath.point(extraction["max"])
	var zone := EXTRACTION.instantiate() as ExtractionZone
	zone.position = Vector3((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5)
	world.add_child(zone)
	zone.owner = world
	# Форма — свой узел сборки: правки узлов внутри вставленной сцены не сохраняются.
	var shape := CollisionShape3D.new()
	shape.name = "Shape"
	var box := BoxShape3D.new()
	box.size = hi - lo
	shape.shape = box
	shape.position = Vector3(0.0, (hi.y - lo.y) * 0.5, 0.0)
	zone.add_child(shape)
	shape.owner = world


## Светильники `lights.toml`, у которых нет ресурса вида лампы (`LAMP_PRESETS_DIR/<пресет>.tres`):
## сборка таких уровней не идёт. Числа лампы проверяет ядро (`lamps.toml`), вид — этот список.
static func missing_lamp_presets(data: Dictionary) -> Array[String]:
	var out: Array[String] = []
	for light: Dictionary in (data["lights"] as Dictionary)["lights"]:
		var path := LAMP_PRESETS_DIR + String(light["preset"]) + ".tres"
		if not ResourceLoader.exists(path):
			out.append("светильник %s: нет пресета вида лампы %s" % [light["id"], path])
	return out
