extends GutTest
## Пресеты графики: полнота полей, хранение выбора игрока в `user://`, применение к луне,
## окружению и мелким предметам. Копии файлов — в `user://tests/graphics/`.

var _dir := TestDirs.path("graphics/")
const PRESET_IDS: Array[String] = ["low", "medium", "high"]


func before_each() -> void:
	DirAccess.make_dir_recursive_absolute(_dir)
	for name in DirAccess.get_files_at(_dir):
		DirAccess.remove_absolute(_dir + name)


func test_every_preset_has_every_field() -> void:
	var problems := GraphicsSettings.check_presets(GraphicsSettings.PRESETS_FILE, _reach())
	assert_eq(problems.size(), 0, "файл пресетов полон: %s" % [problems])
	var settings := GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, _dir + "none.cfg", _reach())
	assert_not_null(settings)
	for id in PRESET_IDS:
		assert_true(settings.presets.has(id), "есть пресет %s" % id)
	assert_true(PRESET_IDS.has(settings.default_preset), "пресет по умолчанию — один из трёх")


func test_incomplete_presets_are_reported() -> void:
	var path := _dir + "broken.cfg"
	var text := FileAccess.get_file_as_string(GraphicsSettings.PRESETS_FILE)
	text = text.replace("[low]\n\nrender_scale=0.75", "[low]\n\nrender_scale=1")
	text = text.replace("[medium]\n\nrender_scale=1.0\nsun_shadows=true", "[medium]\n\nrender_scale=1.0\nmotion_blur=true")
	text = text.replace("preset=\"high\"", "preset=\"ultra\"")
	var file := FileAccess.open(path, FileAccess.WRITE)
	file.store_string(text)
	file.close()
	var problems := "\n".join(GraphicsSettings.check_presets(path, _reach()))
	assert_string_contains(problems, "[low] render_scale: тип")
	assert_string_contains(problems, "[medium] нет поля sun_shadows")
	assert_string_contains(problems, "[medium] лишнее поле motion_blur")
	assert_string_contains(problems, "нет пресета ultra")
	assert_null(GraphicsSettings.load_from(path, _dir + "none.cfg", _reach()), "битый файл пресетов не грузится")
	assert_push_error("Пресеты графики")


func test_choice_and_overrides_round_trip_through_user_file() -> void:
	var user := _dir + "settings.cfg"
	var settings := GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, user, _reach())
	assert_eq(settings.preset_id, settings.default_preset, "без файла игрока — пресет по умолчанию")
	assert_true(settings.set_preset("low"))
	assert_true(settings.set_override("ssao", true))
	assert_eq(settings.save(), OK)
	var file := ConfigFile.new()
	file.load(user)
	assert_eq(Array(file.get_section_keys(GraphicsSettings.USER_SECTION)), ["preset", "ssao"], "в файле только пресет и переопределения")
	var again := GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, user, _reach())
	assert_eq(again.preset_id, "low")
	var values := again.effective()
	assert_true(bool(values["ssao"]), "переопределение поверх пресета")
	assert_eq(values["render_scale"], again.presets["low"]["render_scale"], "прочее — из пресета")
	assert_true(again.set_preset("high"))
	assert_true(bool(again.effective()["ssao"]), "смена пресета переопределения не сбрасывает")
	again.clear_override("ssao")
	assert_eq(again.effective()["ssao"], again.presets["high"]["ssao"], "снятое переопределение — значение пресета")


func test_unknown_preset_and_field_are_skipped() -> void:
	var settings := GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, _dir + "none.cfg", _reach())
	assert_false(settings.set_preset("ultra"))
	assert_false(settings.set_override("motion_blur", true))
	assert_false(settings.set_override("ssao", 1.5), "тип поля проверяется")
	assert_eq(settings.preset_id, settings.default_preset)
	assert_eq(settings.overrides.size(), 0)


func test_preset_applies_to_moon_environment_kit_and_viewport() -> void:
	var settings := GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, _dir + "none.cfg", _reach())
	var config := GameConfig.load_from("res://data/tuning")
	var root := Node3D.new()
	add_child_autofree(root)
	var moon := DirectionalLight3D.new()
	moon.shadow_enabled = true
	root.add_child(moon)
	var world_environment := WorldEnvironment.new()
	var original := Environment.new()
	original.fog_enabled = true
	world_environment.environment = original
	root.add_child(world_environment)
	var kit := KitAssembler.new()
	root.add_child(kit)
	settings.set_preset("low")
	var low := settings.effective()
	LevelGraphics.new(config, low).apply(root)
	assert_eq(moon.shadow_enabled, bool(low["sun_shadows"]), "тени луны по пресету")
	var environment := world_environment.environment
	assert_ne(environment, original, "окружение — копия, ресурс сцены не меняется")
	assert_true(original.fog_enabled, "исходный ресурс не тронут")
	assert_eq(environment.ssao_enabled, bool(low["ssao"]))
	assert_eq(environment.ssil_enabled, bool(low["ssil"]))
	assert_false(environment.fog_enabled, "low выключает туман")
	assert_almost_eq(kit.small_prop_range, float(low["small_prop_range"]), 0.001, "дальность мелких предметов")
	settings.set_preset("high")
	var high := settings.effective()
	LevelGraphics.new(config, high).apply(root)
	assert_eq(world_environment.environment.ssao_enabled, bool(high["ssao"]))
	assert_true(world_environment.environment.fog_enabled, "повторное применение — от окружения сцены: туман вернулся")
	assert_eq(moon.shadow_enabled, bool(high["sun_shadows"]), "тень луны вернулась с пресетом")
	var dark := DirectionalLight3D.new()
	dark.shadow_enabled = false
	root.add_child(dark)
	LevelGraphics.new(config, high).apply(root)
	assert_false(dark.shadow_enabled, "пресет не включает тень, которую сцена выключила")
	var viewport := SubViewport.new()
	add_child_autofree(viewport)
	LevelGraphics.apply_viewport(viewport, low)
	assert_almost_eq(viewport.scaling_3d_scale, float(low["render_scale"]), 0.001, "масштаб отрисовки")


## Значения пресетов: числа конечные и ≥ 0, масштаб в пределах, свет гаснет не ближе самой дальней
## лампы (иначе картинка разойдётся с ядром). Поставка верна; порча находится; переопределение игрока
## с плохим значением пропускается.
func test_preset_values_are_in_range() -> void:
	var config := GameConfig.load_from("res://data/tuning")
	var reach := LevelGraphics.max_lamp_reach(config)
	assert_gt(reach, 0.0, "у ламп есть дальность")
	assert_eq(GraphicsSettings.check_presets(GraphicsSettings.PRESETS_FILE, reach).size(), 0, "поставка в пределах")
	var path := _dir + "out_of_range.cfg"
	var text := FileAccess.get_file_as_string(GraphicsSettings.PRESETS_FILE)
	text = text.replace("[low]\n\nrender_scale=0.75", "[low]\n\nrender_scale=3.0")
	text = text.replace("light_fade_begin=40.0", "light_fade_begin=5.0")
	text = text.replace("small_prop_range=25.0", "small_prop_range=-1.0")
	var file := FileAccess.open(path, FileAccess.WRITE)
	file.store_string(text)
	file.close()
	var problems := "\n".join(GraphicsSettings.check_presets(path, reach))
	assert_string_contains(problems, "[low] render_scale: нужно в")
	assert_string_contains(problems, "[low] light_fade_begin: лампа гасла бы")
	assert_string_contains(problems, "[low] small_prop_range: нужно конечное число ≥ 0")
	var settings := GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, _dir + "none.cfg", reach)
	assert_false(settings.set_override("render_scale", 0.1), "масштаб вне пределов не принят")
	assert_false(settings.set_override("light_fade_begin", reach - 1.0), "затухание ближе лампы не принято")
	assert_true(settings.set_override("light_fade_begin", reach + 1.0))


func test_occlusion_culling_field_reaches_viewport() -> void:
	var settings := GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, _dir + "none.cfg", _reach())
	for id in PRESET_IDS:
		assert_true(settings.presets[id].has("occlusion_culling"), "у %s есть отсечение" % id)
	var viewport := SubViewport.new()
	add_child_autofree(viewport)
	var values := settings.effective()
	values["occlusion_culling"] = false
	LevelGraphics.apply_viewport(viewport, values)
	assert_false(viewport.use_occlusion_culling)
	values["occlusion_culling"] = true
	LevelGraphics.apply_viewport(viewport, values)
	assert_true(viewport.use_occlusion_culling)


## Файл игрока, который не читается, не перезаписывается.
func test_unreadable_user_file_is_not_overwritten() -> void:
	var user := _dir + "broken_user.cfg"
	var file := FileAccess.open(user, FileAccess.WRITE)
	file.store_string("[graphics\npreset=")
	file.close()
	var settings := GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, user, _reach())
	assert_ne(settings.save(), OK, "запись отказана")
	assert_eq(FileAccess.get_file_as_string(user), "[graphics\npreset=", "файл не тронут")
	assert_engine_error("ConfigFile parse error", "разбор битого файла при загрузке")
	assert_engine_error("ConfigFile parse error", "и при попытке записи")


## Дальность самой дальней лампы поставки: ближе неё пресет графики свет не гасит.
func _reach() -> float:
	return LevelGraphics.max_lamp_reach(GameConfig.load_from("res://data/tuning"))
