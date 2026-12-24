// Тёмная вода гавани и канала: почти чёрная, гладкая, с медленной рябью. Отражает фонари и луну.
// Две копии одной шумовой карты нормалей едут в разные стороны, рябь не повторяется на глаз.
shader_type spatial;
render_mode diffuse_burley, specular_schlick_ggx;

uniform vec3 water_color : source_color = vec3(0.015, 0.03, 0.035);
uniform sampler2D ripple_normal : hint_normal, filter_linear_mipmap, repeat_enable;
// Сколько метров покрывает одна плитка ряби.
uniform float ripple_size = 9.0;
uniform vec2 ripple_drift = vec2(0.015, 0.006);
uniform float ripple_strength : hint_range(0.0, 1.0) = 0.35;
uniform float water_roughness : hint_range(0.0, 1.0) = 0.06;

varying vec2 world_xz;

void vertex() {
	world_xz = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xz;
}

void fragment() {
	vec2 uv = world_xz / ripple_size;
	vec3 first = texture(ripple_normal, uv + TIME * ripple_drift).rgb;
	vec3 second = texture(ripple_normal, uv * 1.7 - TIME * ripple_drift * 1.3).rgb;
	ALBEDO = water_color;
	ROUGHNESS = water_roughness;
	METALLIC = 0.0;
	SPECULAR = 0.6;
	NORMAL_MAP = normalize(mix(first, second, 0.5));
	NORMAL_MAP_DEPTH = ripple_strength;
}
