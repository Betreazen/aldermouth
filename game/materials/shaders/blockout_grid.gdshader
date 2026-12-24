// Материал-заготовка (блокаут): цвет основы и сетка в мировых метрах, чтобы блоки уровня читались
// и по ним мерились расстояния и высоты. Тонкие линии через `minor_spacing_m` (1 м), толстые и
// тёмные — через `major_spacing_m` (5 м). Линии идут по всем трём осям мира: на стенах видна высота
// этажей. Ось вдоль нормали грани гасится, иначе грань на целой отметке залилась бы линией целиком.
// Толщина линий — в метрах мира, а не в пикселях: издалека линии тоньше, как и сама геометрия;
// край линии сглажен на ширину пикселя (`fwidth`).
// Разные цвета заготовок — разные материалы `materials/blockout/<имя>.tres` на этом шейдере.
shader_type spatial;
render_mode diffuse_burley, specular_schlick_ggx;

group_uniforms colors;
uniform vec3 base_color : source_color = vec3(0.55, 0.55, 0.55);
uniform vec3 line_color : source_color = vec3(0.2, 0.2, 0.2);
uniform vec3 major_color : source_color = vec3(0.06, 0.06, 0.06);
// Сколько линия перекрывает основу: 0 — линий нет, 1 — линия своим цветом.
uniform float line_contrast : hint_range(0.0, 1.0) = 0.6;

group_uniforms grid;
uniform float minor_spacing_m : hint_range(0.1, 10.0) = 1.0;
uniform float major_spacing_m : hint_range(0.5, 50.0) = 5.0;
// Полная толщина линии, м; 0 — линий этого шага нет.
uniform float minor_width_m : hint_range(0.0, 0.5) = 0.02;
uniform float major_width_m : hint_range(0.0, 1.0) = 0.06;

group_uniforms surface;
uniform float roughness : hint_range(0.0, 1.0) = 0.9;
group_uniforms;

varying vec3 world_pos;
varying vec3 world_normal;

void vertex() {
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	world_normal = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
}

// 1 на линии сетки шага `spacing` толщиной `width` (м), 0 между линиями; `axes` гасит оси.
float grid_line(vec3 p, vec3 axes, float spacing, float width) {
	if (width <= 0.0) {
		return 0.0;
	}
	vec3 dist = abs(fract(p / spacing + 0.5) - 0.5) * spacing;
	vec3 aa = max(fwidth(p), vec3(1e-5));
	vec3 half_width = vec3(width * 0.5);
	// Пиксель шире линии (вдали, вскользь): линия не ярче доли пикселя, которую она занимает, —
	// иначе тонкая линия расплывается в полосу шириной в пиксель (вуаль).
	vec3 coverage = clamp(width / (2.0 * aa), 0.0, 1.0);
	// Пиксель шире шага сетки: линии гаснут совсем, а не сливаются в муар.
	vec3 fade = clamp(spacing / (2.0 * aa) - 0.5, 0.0, 1.0);
	vec3 line = (1.0 - smoothstep(half_width - aa, half_width + aa, dist)) * axes * coverage * fade;
	return max(line.x, max(line.y, line.z));
}

void fragment() {
	vec3 n = abs(normalize(world_normal));
	// Линии оси гаснут, только когда грань почти поперёк этой оси (|n| > 0,85): иначе на скате
	// 45° линии двух осей выходили бы вдвое слабее третьей. Нормировка на наибольший вес не помогла
	// бы: на скате ось вдоль конька и так с весом 1.
	vec3 axes = 1.0 - smoothstep(0.85, 0.95, n);
	float minor = grid_line(world_pos, axes, minor_spacing_m, minor_width_m);
	float major = grid_line(world_pos, axes, major_spacing_m, major_width_m);
	vec3 color = mix(base_color, line_color, minor * line_contrast);
	ALBEDO = mix(color, major_color, major * line_contrast);
	ROUGHNESS = roughness;
}
