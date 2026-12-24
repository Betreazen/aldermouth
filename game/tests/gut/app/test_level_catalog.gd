extends GutTest
## Каталог уровней: id уровня превращается в сцену по данным — папка `data/levels/<id>/` и
## сцена `levels/<id>/<id>.tscn`; имени уровня в коде нет.

const POLYGON := "test_polygon"
## Данные новой гавани есть, сцены пока нет (Б11): запустить её нельзя.
const DATA_ONLY := "harbor"


func test_known_id_resolves_to_its_scene() -> void:
	assert_eq(LevelCatalog.resolve(POLYGON), "res://levels/test_polygon/test_polygon.tscn")


func test_unknown_or_malformed_id_resolves_to_nothing() -> void:
	for id: String in ["", "no_such_level", "../test_polygon", "test_polygon/../test_polygon", "res://levels",
			"\\", ".", "..", ".x", "a.", "a/b", "test_polygon.", " test_polygon", "test_polygon ", "Test_Polygon"]:
		assert_eq(LevelCatalog.resolve(id), "", "id «%s»" % id)


func test_level_without_scene_is_not_launchable() -> void:
	assert_eq(LevelCatalog.resolve(DATA_ONLY), "", "у данных без сцены запуска нет")
	assert_false(LevelCatalog.launchable().has(DATA_ONLY))


func test_launchable_lists_polygon() -> void:
	assert_true(LevelCatalog.launchable().has(POLYGON))


## Сцена уровня объявляет тот же `level_id`, под которым её запускают: иначе меню запустило бы один
## уровень, а данные взялись бы от другого.
func test_every_launchable_scene_declares_its_id() -> void:
	for id in LevelCatalog.launchable():
		var state := (load(LevelCatalog.resolve(id)) as PackedScene).get_state()
		var declared: Variant = null
		for index in state.get_node_property_count(0):
			if state.get_node_property_name(0, index) == &"level_id":
				declared = state.get_node_property_value(0, index)
		assert_eq(declared, id, "level_id сцены %s" % id)
