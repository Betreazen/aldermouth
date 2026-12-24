// Материал для коробок уровня (Block): PBR-текстуры, спроецированные в мировых координатах.
// Боковые грани и верх получают разные текстуры (стена и кровля, мостовая и камень набережной),
// поэтому коробку любого размера можно растягивать, не думая о UV. Проекция идёт по главной оси
// нормали: для коробок она точная, для наклонных пандусов — приближённая.
// Текстуры Poly Haven: albedo = *_diff, normal = *_nor_gl (OpenGL), arm = AO/Rough/Metal.
shader_type spatial;
render_mode diffuse_burley, specular_schlick_ggx;

group_uniforms side;
uniform sampler2D side_albedo : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D side_normal : hint_normal, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D side_arm : hint_default_white, filter_linear_mipmap_anisotropic, repeat_enable;
uniform vec3 side_tint : source_color = vec3(1.0);
// Сколько метров покрывает одна плитка текстуры.
uniform float side_tile_size : hint_range(0.25, 16.0) = 3.0;

group_uniforms top;
uniform sampler2D top_albedo : source_color, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D top_normal : hint_normal, filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D top_arm : hint_default_white, filter_linear_mipmap_anisotropic, repeat_enable;
uniform vec3 top_tint : source_color = vec3(1.0);
uniform float top_tile_size : hint_range(0.25, 16.0) = 3.0;

group_uniforms surface;
// Фотосканы приглушаются под рисованный стиль: рельеф слабее, поверхность матовее.
uniform float normal_strength : hint_range(0.0, 2.0) = 0.45;
uniform float roughness_bias : hint_range(-1.0, 1.0) = 0.1;
// Мокрый верх: темнее и глаже (отражения фонарей на мостовой).
uniform float top_wetness : hint_range(0.0, 1.0) = 0.0;
// Лужи на мокром верху: почти зеркальные пятна, в них отражаются фонари и окна. Маска — шум
// `puddle_noise` в мировых координатах (плитка `puddle_size` метров); `puddle_amount` — доля площади.
uniform sampler2D puddle_noise : hint_default_black, filter_linear_mipmap, repeat_enable;
uniform float puddle_amount : hint_range(0.0, 1.0) = 0.0;
uniform float puddle_size = 23.0;
// Сажа и сырость у земли: темнее ниже этой высоты (мировая y), в канале — темнее всего.
uniform float grime_height = 1.4;
uniform float grime_strength : hint_range(0.0, 1.0) = 0.35;
// Крупные пятна, чтобы плитка не повторялась на больших стенах.
uniform float macro_variation : hint_range(0.0, 1.0) = 0.25;

varying vec3 world_position;
varying vec3 world_normal;

void vertex() {
	world_position = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	world_normal = normalize((MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz);
}

void fragment() {
	vec3 n = normalize(world_normal);
	vec3 a = abs(n);
	bool is_top = a.y >= a.x && a.y >= a.z;

	// Касательная (u) и направление роста v для главной оси; в OpenGL-нормалях зелёный = -v.
	vec3 axis;
	if (is_top) {
		axis = vec3(0.0, sign(n.y), 0.0);
	} else if (a.x >= a.z) {
		axis = vec3(sign(n.x), 0.0, 0.0);
	} else {
		axis = vec3(0.0, 0.0, sign(n.z));
	}
	vec3 tangent;
	vec3 v_dir;
	if (is_top) {
		tangent = vec3(1.0, 0.0, 0.0);
		v_dir = vec3(0.0, 0.0, axis.y);
	} else {
		tangent = cross(vec3(0.0, 1.0, 0.0), axis);
		v_dir = vec3(0.0, -1.0, 0.0);
	}
	float tile = is_top ? top_tile_size : side_tile_size;
	vec2 uv = vec2(dot(world_position, tangent), dot(world_position, v_dir)) / tile;

	vec3 albedo;
	vec3 normal_sample;
	vec3 arm;
	if (is_top) {
		albedo = texture(top_albedo, uv).rgb * top_tint;
		normal_sample = texture(top_normal, uv).rgb;
		arm = texture(top_arm, uv).rgb;
	} else {
		albedo = texture(side_albedo, uv).rgb * side_tint;
		normal_sample = texture(side_normal, uv).rgb;
		arm = texture(side_arm, uv).rgb;
	}

	float macro = is_top ? texture(top_albedo, uv * 0.073).g : texture(side_albedo, uv * 0.061).g;
	albedo *= mix(1.0, 0.7 + 0.6 * macro, macro_variation);
	float grime = 1.0 - smoothstep(-0.5, grime_height, world_position.y);
	albedo *= 1.0 - grime * grime_strength;

	float roughness = clamp(arm.g + roughness_bias, 0.04, 1.0);
	float puddle = 0.0;
	if (is_top && axis.y > 0.0) {
		albedo *= 1.0 - top_wetness * 0.35;
		roughness = mix(roughness, roughness * 0.25, top_wetness);
		if (puddle_amount > 0.0) {
			float noise = texture(puddle_noise, world_position.xz / puddle_size).r;
			// Вода стоит в швах раньше, чем на камне: тёмные (низкие) места альбедо мокнут первыми.
			float cavity = 1.0 - dot(albedo, vec3(0.333));
			puddle = smoothstep(1.0 - puddle_amount, 1.0 - puddle_amount + 0.12, noise + cavity * 0.15);
			albedo *= 1.0 - puddle * 0.25;
			roughness = mix(roughness, 0.03, puddle);
		}
	}

	vec3 tangent_normal = normal_sample * 2.0 - 1.0;
	tangent_normal.xy *= normal_strength * (1.0 - puddle * 0.9);
	vec3 bumped = normalize(tangent * tangent_normal.x - v_dir * tangent_normal.y + n * tangent_normal.z);

	ALBEDO = albedo;
	ROUGHNESS = roughness;
	METALLIC = arm.b;
	AO = arm.r;
	AO_LIGHT_AFFECT = 0.6;
	NORMAL = normalize((VIEW_MATRIX * vec4(bumped, 0.0)).xyz);
}
