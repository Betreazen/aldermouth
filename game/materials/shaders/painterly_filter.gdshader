// Полноэкранный «живописный» фильтр: классический фильтр Кувахары (4 сектора) сглаживает
// фотодетали PBR-текстур до мазков и сводит рисованные модели Quaternius и фотосканы Poly Haven
// в один стиль. Сверху — лёгкое затемнение краёв кадра.
// Вешается на MeshInstance3D с QuadMesh 2×2: вершины выводятся прямо в экран, поэтому узел
// можно поставить где угодно (extra_cull_margin большой, чтобы он не отсекался).
shader_type spatial;
render_mode unshaded, depth_test_disabled, depth_draw_never, cull_disabled, skip_vertex_transform, fog_disabled;

uniform sampler2D screen_texture : hint_screen_texture, filter_linear_mipmap;
// Радиус мазка в пикселях (при 1080p хорошо смотрится 2–4).
uniform int radius : hint_range(0, 6) = 3;
// Сила фильтра: 0 — исходная картинка, 1 — полностью «мазками».
uniform float strength : hint_range(0.0, 1.0) = 1.0;
uniform float vignette_strength : hint_range(0.0, 1.0) = 0.35;
uniform float vignette_softness : hint_range(0.1, 2.0) = 0.8;

void vertex() {
	POSITION = vec4(VERTEX.xy, 1.0, 1.0);
}

vec4 sector(vec2 uv, vec2 texel, ivec2 from, ivec2 to) {
	vec3 sum = vec3(0.0);
	vec3 sum_sq = vec3(0.0);
	float count = 0.0;
	for (int x = from.x; x <= to.x; x++) {
		for (int y = from.y; y <= to.y; y++) {
			vec3 c = textureLod(screen_texture, uv + vec2(float(x), float(y)) * texel, 0.0).rgb;
			sum += c;
			sum_sq += c * c;
			count += 1.0;
		}
	}
	vec3 mean = sum / count;
	vec3 variance = abs(sum_sq / count - mean * mean);
	return vec4(mean, variance.r + variance.g + variance.b);
}

void fragment() {
	vec2 texel = 1.0 / VIEWPORT_SIZE;
	vec3 original = textureLod(screen_texture, SCREEN_UV, 0.0).rgb;
	vec3 color = original;
	if (radius > 0 && strength > 0.0) {
		vec4 s0 = sector(SCREEN_UV, texel, ivec2(-radius, -radius), ivec2(0, 0));
		vec4 s1 = sector(SCREEN_UV, texel, ivec2(0, -radius), ivec2(radius, 0));
		vec4 s2 = sector(SCREEN_UV, texel, ivec2(-radius, 0), ivec2(0, radius));
		vec4 s3 = sector(SCREEN_UV, texel, ivec2(0, 0), ivec2(radius, radius));
		vec4 best = s0;
		if (s1.a < best.a) { best = s1; }
		if (s2.a < best.a) { best = s2; }
		if (s3.a < best.a) { best = s3; }
		color = mix(original, best.rgb, strength);
	}
	vec2 centered = SCREEN_UV - 0.5;
	float vignette = 1.0 - vignette_strength * smoothstep(0.2, 0.2 + vignette_softness, length(centered) * 1.4);
	ALBEDO = color * vignette;
}
