extends GutTest
## Деление LampPreset: вид — в ресурсе, числа лампы — в `lamps.toml`, затухание — из пресета
## графики. Светильник уровня получает их при загрузке (`LevelGraphics`), в том числе добавленный позже.

const TUNING_DIR := "res://data/tuning"
const KIT_PRESETS_DIR := "res://features/level_kit/lamp_presets/"
const HARBOR_PRESETS_DIR := "res://levels/harbor_district/lighting/"
const PRESET_DIRS: Array[String] = [KIT_PRESETS_DIR, HARBOR_PRESETS_DIR]
const LEVELS_DIR := "res://data/levels/"
var _no_user_file := TestDirs.path("graphics/none.cfg")

var _config: GameConfig
var _values: Dictionary


func before_all() -> void:
	_config = GameConfig.load_from(TUNING_DIR)
	_values = GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, _no_user_file, LevelGraphics.max_lamp_reach(_config)).effective()


## Каждый ресурс вида лампы — набора уровня и замороженной гавани — имеет числа в `lamps.toml`.
func test_every_lamp_preset_resource_has_lamp_numbers() -> void:
	var lamps := _config.section(LevelGraphics.LAMP_PRESETS_PATH)
	for dir: String in PRESET_DIRS:
		var count := 0
		for name in DirAccess.get_files_at(dir):
			if name.get_extension() != "tres":
				continue
			count += 1
			var preset := load(dir + name) as LampPreset
			assert_not_null(preset, "%s%s — LampPreset" % [dir, name])
			if preset != null:
				assert_true(lamps.has(preset.lamp_id()), "лампа %s (%s) есть в lamps.toml" % [preset.lamp_id(), dir])
		assert_gt(count, 0, "в %s есть пресеты ламп" % dir)


## Каждый светильник `lights.toml` каждого уровня имеет ресурс вида в наборе (иначе сборка не идёт).
func test_every_level_light_has_a_kit_preset() -> void:
	for id in DirAccess.get_directories_at(LEVELS_DIR):
		var data := LevelData.load(LEVELS_DIR + id, _config).to_dictionary()
		assert_false(data.is_empty(), "уровень %s читается" % id)
		if not data.is_empty():
			assert_eq(LevelBuilder.missing_lamp_presets(data), [] as Array[String], "уровень %s" % id)


## Ориентир: своя дальность затухания вида вместо пресета графики; числа света — прежние.
func test_landmark_fades_on_its_own_view_range() -> void:
	var root := Node3D.new()
	add_child_autofree(root)
	var fixture := _fixture("street_lamp")
	root.add_child(fixture)
	var stats: Dictionary = (_config.section(LevelGraphics.LAMP_PRESETS_PATH)["street_lamp"] as Dictionary).duplicate()
	stats[PropFixture.LANDMARK_VIEW_RANGE] = 250.0
	fixture.configure(stats, _values)
	var light := fixture.get_light()
	assert_almost_eq(light.distance_fade_begin, 250.0, 0.001, "ориентир гаснет на своей дальности")
	assert_almost_eq(light.omni_range, float(stats["reach"]), 0.001, "дальность света — обычная")
	assert_almost_eq(light.distance_fade_shadow, float(_values["shadow_fade_begin"]), 0.001, "тень — по пресету")


func test_fixture_takes_numbers_from_data_and_fade_from_graphics() -> void:
	var root := Node3D.new()
	add_child_autofree(root)
	var fixture := _fixture("street_lamp")
	root.add_child(fixture)
	LevelGraphics.new(_config, _values).apply(root)
	var light := fixture.get_light()
	var stats: Dictionary = _config.section(LevelGraphics.LAMP_PRESETS_PATH)["street_lamp"]
	assert_almost_eq(light.omni_range, float(stats["reach"]), 0.001, "дальность из lamps.toml")
	assert_almost_eq(light.light_energy, float(stats["energy"]), 0.001, "сила из lamps.toml")
	assert_almost_eq(light.omni_attenuation, float(stats["attenuation"]), 0.001, "затухание из lamps.toml")
	assert_true(light.distance_fade_enabled, "свет гаснет с расстоянием")
	assert_almost_eq(light.distance_fade_begin, float(_values["light_fade_begin"]), 0.001, "затухание из пресета")
	assert_almost_eq(light.distance_fade_length, float(_values["light_fade_length"]), 0.001)
	assert_almost_eq(light.distance_fade_shadow, float(_values["shadow_fade_begin"]), 0.001, "тень гаснет по пресету")


func test_shadow_needs_both_fixture_and_preset() -> void:
	var root := Node3D.new()
	add_child_autofree(root)
	var kit := _fixture("street_lamp")
	kit.casts_shadows = true
	root.add_child(kit)
	assert_false(kit.lamp.can_cast_shadow, "пресет набора без тени")
	assert_false(kit.get_light().shadow_enabled, "пресет без тени — тени нет, даже если светильник её хочет")
	var preset := LampPreset.new()
	var own := PropFixture.new()
	own.lamp = preset
	own.casts_shadows = true
	root.add_child(own)
	assert_true(own.get_light().shadow_enabled, "пресет с тенью и светильник с тенью — тень есть")
	own.casts_shadows = false
	assert_false(own.get_light().shadow_enabled, "светильник без тени — тени нет")


func test_fixture_added_to_level_later_is_configured() -> void:
	var level := _level()
	level.apply_graphics(LevelGraphics.new(_config, _values))
	var fixture := _fixture("wall_lantern")
	level.add_child(fixture)
	var stats: Dictionary = _config.section(LevelGraphics.LAMP_PRESETS_PATH)["wall_lantern"]
	assert_almost_eq(fixture.get_light().omni_range, float(stats["reach"]), 0.001, "светильник, добавленный позже, настроен")
	var outside := _fixture("wall_lantern")
	add_child_autofree(outside)
	assert_false(outside.get_light().distance_fade_enabled, "светильник вне уровня уровень не трогает")


func _fixture(preset: String) -> PropFixture:
	var fixture := PropFixture.new()
	fixture.lamp = load(KIT_PRESETS_DIR + preset + ".tres") as LampPreset
	return fixture


## Пустой уровень: корень `Level` с узлом `%Actors`.
func _level() -> Level:
	var level := Level.new()
	var actors := Node3D.new()
	actors.name = "Actors"
	level.add_child(actors)
	actors.owner = level
	actors.unique_name_in_owner = true
	add_child_autofree(level)
	return level
