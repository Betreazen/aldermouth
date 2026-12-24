extends GutTest
## Таблица «тип блока → материал-заготовка» (`level.toml [block_materials]`) на фикстуре `minimal`:
## проверка уровня ругается на несуществующий материал с именем файла; сборщик красит построенные
## им блоки по типу; без таблицы — прежние материалы поверхностей. Копии фикстуры — в `user://`.

const FIXTURE := "res://tests/fixtures/levels/minimal"
var _copies := TestDirs.path("block_materials/")
const TUNING_DIR := "res://data/tuning"
## Данные полигона — только чтение для проверки покрытия всех типов.
const POLYGON_DIR := "res://data/levels/test_polygon"
const TABLE := """
[block_materials]
floor = "sand"
wall = "terracotta"
stairs = "amber"
water_bed = "slate"
block = "moss"
"""
## Узел сборки → тип блока в таблице `TABLE` (имя заготовки).
const PAINTED := {
	"Outdoor/Zones/street": "sand",
	"Outdoor/Zones/wall_top": "terracotta",
	"Outdoor/Stairs/wall_steps_0": "amber",
	"Outdoor/Water/canal_bed": "slate",
	"Outdoor/Blocks/crate": "moss",
	"Buildings/warehouse/Shell/Volume": "terracotta",
}

var _config: GameConfig


func before_all() -> void:
	_config = GameConfig.load_from(TUNING_DIR)


func after_each() -> void:
	LevelGeometry.use_block_materials({})


func test_unknown_material_fails_level_check_with_file_name() -> void:
	var dir := _copy("unknown_material", TABLE.replace("\"moss\"", "\"no_such_paint\""))
	var problems := LevelChecks.data_loads(dir, _config)
	assert_eq(problems.size(), 1, "одна ошибка: %s" % [problems])
	if problems.size() == 1:
		assert_string_contains(problems[0], "block_materials.block")
		assert_string_contains(problems[0], "res://materials/blockout/no_such_paint.tres")
	assert_eq(LevelChecks.data_loads(_copy("known_materials", TABLE), _config).size(), 0, "известные материалы проходят")


func test_builder_paints_blocks_by_kind() -> void:
	var world := _build(_copy("painted", TABLE))
	for path: String in PAINTED:
		var block := world.get_node_or_null(path)
		assert_not_null(block, "узел %s собран" % path)
		if block != null:
			var material := block.get(&"material") as Material
			var expected := LevelGeometry.BLOCKOUT_DIR + String(PAINTED[path]) + ".tres"
			assert_eq(material.resource_path if material != null else "", expected, "%s — заготовка по типу" % path)


func test_without_table_blocks_keep_surface_materials() -> void:
	var world := _build(_copy("plain", ""))
	for path: String in PAINTED:
		var block := world.get_node_or_null(path)
		assert_not_null(block, "узел %s собран" % path)
		if block != null:
			var material := block.get(&"material") as Material
			var where := material.resource_path if material != null else ""
			assert_false(where.begins_with(LevelGeometry.BLOCKOUT_DIR), "%s — без заготовки (%s)" % [path, where])
	assert_eq((world.get_node("Outdoor/Blocks/crate").get(&"material") as Material).resource_path, "res://materials/wood.tres", "блок — по поверхности, как раньше")


## Копия фикстуры с дописанным в `level.toml` текстом `extra`.
func _copy(name: String, extra: String) -> String:
	var dir := _copies + name
	LevelCheckWorld.copy_dir(FIXTURE, dir)
	LevelCheckWorld.copy_dir(FIXTURE.path_join("buildings"), dir.path_join("buildings"))
	var file := FileAccess.open(dir.path_join("level.toml"), FileAccess.READ_WRITE)
	file.seek_end()
	file.store_string(extra)
	file.close()
	return dir


## Мир копии: здание фикстуры без сцены интерьера — сплошным объёмом (интерьеры не красятся).
func _build(dir: String) -> Node3D:
	var loaded := LevelData.load(dir, _config)
	assert_true(loaded.ok(), "копия читается: %s" % [loaded.errors()])
	var data := loaded.to_dictionary()
	for b: Dictionary in data["buildings"]:
		b["enterable"] = false
	var world := LevelBuilder.build_world(data, _config)
	autofree(world)
	return world


## Все коробки, которые строит сборщик (кроме интерьеров ручной работы), получают заготовку, когда
## таблица задаёт все типы: новый непокрашенный вызов сборщика здесь упадёт. Данные полигона только
## читаются (там есть стены, плоская и скатная крыши, бортики, балкон, площадка, пандус).
func test_every_builder_block_gets_a_kind_material() -> void:
	var data := LevelData.load(POLYGON_DIR, _config).to_dictionary()
	var table := {}
	for kind in LevelGeometry.KINDS:
		table[kind] = "grey"
	(data["level"] as Dictionary)["block_materials"] = table
	var world := LevelBuilder.build_world(data, _config)
	autofree(world)
	var expected := LevelGeometry.blockout_path("grey")
	var checked := 0
	var unpainted: Array[String] = []
	for node in world.find_children("*", "StaticBody3D", true, false):
		if node.get_script() != LevelGeometry.BLOCK_SCRIPT or _in_interior(node):
			continue
		checked += 1
		var material := node.get(&"material") as Material
		if material == null or material.resource_path != expected:
			unpainted.append(String(world.get_path_to(node)))
	assert_gt(checked, 100, "блоков сборщика много")
	assert_eq(unpainted, [] as Array[String], "все блоки сборщика — заготовкой по типу")


func _in_interior(node: Node) -> bool:
	var parent := node.get_parent()
	while parent != null:
		if parent is Interior:
			return true
		parent = parent.get_parent()
	return false
