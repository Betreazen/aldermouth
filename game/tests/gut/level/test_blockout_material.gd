extends GutTest
## Материал-заготовка (сетка в метрах мира): шейдер компилируется без окна (фронтенд компилятора
## шейдеров работает и с пустым рендером), параметры на месте, заготовки из `materials/blockout/`
## грузятся, цвет основы применяется.

const SHADER_PATH := "res://materials/shaders/blockout_grid.gdshader"
const PARAMS: Array[String] = [
	"base_color", "line_color", "major_color", "minor_width_m", "major_width_m", "line_contrast",
	"minor_spacing_m", "major_spacing_m",
]


func test_shader_compiles_without_errors() -> void:
	var shader := ResourceLoader.load(SHADER_PATH, "", ResourceLoader.CACHE_MODE_IGNORE) as Shader
	assert_not_null(shader, "шейдер есть")
	if shader == null:
		return
	shader.get_rid()  # разбор и проверка шейдера
	assert_engine_error_count(0, "шейдер без ошибок компиляции")
	assert_eq(shader.get_mode(), Shader.MODE_SPATIAL)
	var names: Array = shader.get_shader_uniform_list().map(func(u: Dictionary) -> String: return u["name"])
	for param in PARAMS:
		assert_has(names, param, "параметр %s" % param)


func test_material_applies_base_color() -> void:
	var material := ShaderMaterial.new()
	material.shader = load(SHADER_PATH)
	material.set_shader_parameter(&"base_color", Color(0.2, 0.4, 0.6))
	assert_eq(material.get_shader_parameter(&"base_color"), Color(0.2, 0.4, 0.6))


func test_blockout_materials_load_on_the_grid_shader() -> void:
	var files := DirAccess.get_files_at(LevelGeometry.BLOCKOUT_DIR)
	var count := 0
	for file in files:
		if file.get_extension() != "tres":
			continue
		var material := load(LevelGeometry.BLOCKOUT_DIR + file) as ShaderMaterial
		assert_not_null(material, "%s — материал-заготовка" % file)
		if material != null:
			assert_eq(material.shader.resource_path, SHADER_PATH, "%s — на шейдере сетки" % file)
			assert_true(material.get_shader_parameter(&"base_color") is Color, "%s — цвет основы задан" % file)
		count += 1
	assert_gt(count, 0, "стартовые заготовки есть")


func test_blockout_materials_differ_by_base_color() -> void:
	var colors := {}
	for file in DirAccess.get_files_at(LevelGeometry.BLOCKOUT_DIR):
		if file.get_extension() == "tres":
			var color: Variant = (load(LevelGeometry.BLOCKOUT_DIR + file) as ShaderMaterial).get_shader_parameter(&"base_color")
			assert_false(colors.has(color), "%s — свой цвет основы, не как у %s" % [file, colors.get(color, "")])
			colors[color] = file
