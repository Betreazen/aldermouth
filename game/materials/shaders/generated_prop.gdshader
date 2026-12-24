// Материал ИИ-пропов Higgsfield (вариант G «Солёной гавани»): те же PBR-текстуры, что в glb,
// но светлее и матовее. Rodin запекает в альбедо тёмный свет концепта (среднее ≈ 0.15–0.2 против
// 0.3–0.45 у фотосканов Poly Haven) и даёт фонарю металличность ≈ 0.4, поэтому ночью пропы почти
// чёрные. Здесь альбедо поднимается множителем, металличность и рельеф приглушаются.
// Необязательное свечение: светлые (стекло) участки текстуры в полосе высот модели светятся —
// так у газового фонаря горит стекло, хотя отдельного материала стекла у модели нет.
shader_type spatial;
render_mode diffuse_burley, specular_schlick_ggx;

uniform sampler2D albedo_texture : source_color, filter_linear_mipmap_anisotropic;
// glTF metallicRoughness: G — шероховатость, B — металличность.
uniform sampler2D orm_texture : hint_default_white, filter_linear_mipmap_anisotropic;
uniform sampler2D normal_texture : hint_normal, filter_linear_mipmap_anisotropic;

group_uniforms look;
uniform float albedo_boost : hint_range(0.5, 4.0) = 1.0;
uniform vec3 tint : source_color = vec3(1.0);
uniform float metallic_scale : hint_range(0.0, 1.0) = 1.0;
uniform float roughness_bias : hint_range(-1.0, 1.0) = 0.0;
uniform float normal_strength : hint_range(0.0, 2.0) = 0.6;

group_uniforms glow;
uniform vec3 glow_color : source_color = vec3(1.0, 0.7, 0.4);
// 0 — свечения нет.
uniform float glow_energy : hint_range(0.0, 32.0) = 0.0;
// Полоса высот модели (локальная y, метры), где лежит стекло.
uniform vec2 glow_height = vec2(0.0, 0.0);
// Светятся участки текстуры ярче этого порога (яркость альбедо до множителя).
uniform float glow_threshold : hint_range(0.0, 1.0) = 0.35;

varying float model_y;

void vertex() {
	model_y = VERTEX.y;
}

void fragment() {
	vec3 base = texture(albedo_texture, UV).rgb;
	vec3 orm = texture(orm_texture, UV).rgb;
	ALBEDO = clamp(base * albedo_boost * tint, 0.0, 1.0);
	ROUGHNESS = clamp(orm.g + roughness_bias, 0.04, 1.0);
	METALLIC = orm.b * metallic_scale;
	NORMAL_MAP = texture(normal_texture, UV).rgb;
	NORMAL_MAP_DEPTH = normal_strength;
	if (glow_energy > 0.0) {
		float band = step(glow_height.x, model_y) * step(model_y, glow_height.y);
		float lit = smoothstep(glow_threshold, glow_threshold + 0.15, dot(base, vec3(0.299, 0.587, 0.114)));
		EMISSION = glow_color * glow_energy * band * lit;
	}
}
