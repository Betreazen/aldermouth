extends RefCounted
## Свет «Солёной гавани»: все числа освещения уровня и вариантов оформления в одном месте.
##
## Замысел (концепты <staging>/higgsfield/refs/ref_01..04): холодная тусклая луна и тёплые
## островки фонарей на мокрой мостовой, светящиеся окна. Освещённые зоны и тёмные маршруты должны
## читаться (позже по ним будет считаться заметность), терраса цели — самое яркое место.
## build_harbor_district.gd сохраняет пресеты в PRESET_DIR и ставит светильники по спискам ниже;
## art_variant_builder.gd берёт отсюда пресет газового фонаря и вид ИИ-пропов варианта G.
## Бюджет: светильников с тенью не больше SHADOW_BUDGET (луна не в счёте), остальные без тени и
## гаснут с расстоянием (`fade_begin` пресета).

const PRESET_DIR := "res://levels/harbor_district/lighting/"
const SHADOW_BUDGET := 6

# --- Луна, небо, экспозиция ----------------------------------------------------------------------

const MOON_COLOR := Color(0.55, 0.64, 0.95)
const MOON_ENERGY := 0.55
const MOON_FOG_ENERGY := 0.35
const SKY_ENERGY := 0.3
const AMBIENT_ENERGY := 0.75
const EXPOSURE := 1.45
const GLOW_INTENSITY := 0.8
const GLOW_BLOOM := 0.08
const GLOW_THRESHOLD := 0.95
## Объёмный туман: плотность чуть выше прежней, чтобы фонари давали ореолы.
const FOG_DENSITY := 0.011
## Экранные отражения: фонари и окна в лужах и в воде.
const SSR_ENABLED := true
const SSR_MAX_STEPS := 40
const SSR_FADE_IN := 0.15
const SSR_FADE_OUT := 2.0
const SSR_DEPTH_TOLERANCE := 0.4

# --- Материалы светильников и окон ---------------------------------------------------------------

const WARM := Color(1.0, 0.62, 0.32)
const WINDOW_COLOR := Color(0.98, 0.6, 0.28)
const WINDOW_ENERGY := 2.2
const BULB_COLOR := Color(1.0, 0.72, 0.42)
const BULB_ENERGY := 14.0
const LAMP_GLASS_COLOR := Color(1.0, 0.68, 0.36)
const LAMP_GLASS_ENERGY := 3.0
const LAMP_GLASS_ALPHA := 0.55

## Мокрая мостовая: доля площади в лужах по материалам коробок (см. world_block.gdshader).
const PUDDLES := {&"cobble": 0.22, &"quay": 0.3, &"planks": 0.1}
## Шум маски луж: частота FastNoiseLite и размер плитки в метрах.
const PUDDLE_NOISE_FREQUENCY := 0.035
const PUDDLE_TILE := 23.0

# --- Пресеты светильников (свойства LampPreset) ---------------------------------------------------

## Высота лампы в моделях: Poly Haven street_lamp_01 — лампа на 3.26 м, стекло 3.14–3.51 м;
## street_lamp_02 (настенный) — лампа на 0.67 м вверх и 0.61 м от стены; газовый фонарь Higgsfield —
## стекло 2.5–3.05 м.
const PRESETS := {
	&"street_lamp": {
		"color": WARM, "energy": 7.5, "reach": 12.0, "attenuation": 1.2, "specular": 1.4,
		"fog_energy": 2.5, "offset": Vector3(0, 3.3, 0),
		"fade_begin": 60.0, "fade_length": 15.0, "shadow_fade_begin": 35.0,
	},
	&"wall_lantern": {
		"color": WARM, "energy": 4.5, "reach": 9.0, "attenuation": 1.2, "specular": 1.2,
		"fog_energy": 2.0, "offset": Vector3(0, 0.67, 0.61),
		"fade_begin": 50.0, "fade_length": 12.0, "shadow_fade_begin": 30.0,
	},
	&"gas_lamp": {
		"color": Color(1.0, 0.66, 0.36), "energy": 8.0, "reach": 12.0, "attenuation": 1.2,
		"specular": 1.4, "fog_energy": 2.5, "offset": Vector3(0, 2.8, 0),
		"fade_begin": 60.0, "fade_length": 15.0, "shadow_fade_begin": 35.0,
	},
	&"gate": {
		"color": WARM, "energy": 7.0, "reach": 14.0, "attenuation": 1.1, "specular": 1.2,
		"fog_energy": 2.0, "offset": Vector3.ZERO,
		"fade_begin": 80.0, "fade_length": 20.0, "shadow_fade_begin": 40.0,
	},
	## Терраса цели: самый яркий ориентир, не гаснет с расстоянием (видна от пирса).
	&"terrace": {
		"color": Color(1.0, 0.66, 0.36), "energy": 16.0, "reach": 18.0, "attenuation": 1.0,
		"specular": 1.2, "fog_energy": 3.0, "offset": Vector3.ZERO,
		"fade_begin": 0.0, "fade_length": 0.0, "shadow_fade_begin": 60.0,
	},
	&"terrace_side": {
		"color": Color(1.0, 0.66, 0.36), "energy": 7.0, "reach": 10.0, "attenuation": 1.1,
		"specular": 1.0, "fog_energy": 2.0, "offset": Vector3.ZERO,
		"fade_begin": 0.0, "fade_length": 0.0, "shadow_fade_begin": 60.0,
	},
	&"ship_lantern": {
		"color": WARM, "energy": 3.0, "reach": 9.0, "attenuation": 1.2, "specular": 1.5,
		"fog_energy": 2.0, "offset": Vector3.ZERO,
		"fade_begin": 70.0, "fade_length": 15.0, "shadow_fade_begin": 30.0,
	},
	&"clock": {
		"color": Color(0.95, 0.88, 0.7), "energy": 2.0, "reach": 6.0, "attenuation": 1.0,
		"specular": 0.5, "fog_energy": 1.0, "offset": Vector3.ZERO,
		"fade_begin": 0.0, "fade_length": 0.0, "shadow_fade_begin": 30.0,
	},
}

# --- Где стоят светильники -----------------------------------------------------------------------

## Фонарные столбы Poly Haven (с коллизией-столбом): [опора, тень].
const STREET_LAMPS: Array[Array] = [
	[Vector3(-9, 0, 33.5), true],       # пирс и старт
	[Vector3(-7.4, 0, 19), false],      # Таможенная улица
	[Vector3(7.4, 0, 3), true],         # улица у таможенного склада: тени повозок и ящиков
	[Vector3(-7.4, 0, -12.5), false],   # улица у трактира
	[Vector3(7.5, 0, -21), false],      # площадь
	[Vector3(-22.6, 0, 14), false],     # набережная канала
	[Vector3(-22.6, 0, -16), false],    # набережная канала, север
	[Vector3(-10, 0, -29), false],      # двор, юго-запад
	[Vector3(16, 0, -36), true],        # двор у парадной лестницы
]
## Настенные фонари Poly Haven: [точка крепления на стене, наружу, тень].
const WALL_LANTERNS: Array[Array] = [
	[Vector3(-27, 0.6, 22), Vector3.LEFT, false],      # мост над каналом
	[Vector3(8, 4.6, 29.4), Vector3.LEFT, false],      # угол рыбного склада: подсказка на крышу
	[Vector3(17, 3.4, 30), Vector3.BACK, false],       # восточная набережная
	[Vector3(17, 4.6, 8), Vector3.BACK, true],         # двор крана
	[Vector3(22, 4.0, 16), Vector3.FORWARD, false],    # двор крана, рыбный склад
	[Vector3(31, 2.4, -6), Vector3.LEFT, false],       # восточный переулок
	[Vector3(31, 2.4, -28), Vector3.LEFT, false],      # переулок у калитки
	[Vector3(-3.25, 3.2, -23.5), Vector3.BACK, false], # ворота, западный столб
	[Vector3(3.25, 3.2, -23.5), Vector3.BACK, false],  # ворота, восточный столб
	[Vector3(-14, 2.6, -29), Vector3.BACK, false],     # лодочный сарай
	[Vector3(20.5, 3.2, -48), Vector3.BACK, false],    # каретный сарай
	[Vector3(-8, 3.0, -11), Vector3.RIGHT, false],     # трактир
]
## Свет без модели: [пресет, точка, тень].
const OPEN_LIGHTS: Array[Array] = [
	[&"gate", Vector3(-3.25, 5.2, -22.9), true],  # ворота: над западным столбом (перемычки нет)
	[&"terrace", Vector3(0, 7.0, -45.2), true],
	[&"terrace_side", Vector3(-7, 6.2, -45.5), false],
	[&"terrace_side", Vector3(7, 6.2, -45.5), false],
	[&"ship_lantern", Vector3(21, 4.2, 47), false],
]

# --- Вариант G: ИИ-пропы Higgsfield --------------------------------------------------------------

## Вид пропов: множитель альбедо, доля металличности, сдвиг шероховатости.
const GENERATED_LOOK := {
	&"gas_lamp": {"albedo_boost": 2.0, "metallic_scale": 0.35, "roughness_bias": 0.0},
	&"bollard": {"albedo_boost": 2.2, "metallic_scale": 1.0, "roughness_bias": -0.1},
	&"barrels": {"albedo_boost": 2.0, "metallic_scale": 1.0, "roughness_bias": 0.0},
	&"crates": {"albedo_boost": 1.9, "metallic_scale": 1.0, "roughness_bias": 0.0},
	&"hand_cart": {"albedo_boost": 2.0, "metallic_scale": 1.0, "roughness_bias": 0.0},
	&"chimney": {"albedo_boost": 1.6, "metallic_scale": 1.0, "roughness_bias": 0.0},
}
## Стекло газового фонаря: светятся светлые участки текстуры в полосе высот стекла.
const GAS_LAMP_GLOW_COLOR := Color(1.0, 0.68, 0.38)
const GAS_LAMP_GLOW_ENERGY := 6.0
const GAS_LAMP_GLOW_HEIGHT := Vector2(2.45, 3.1)
const GAS_LAMP_GLOW_THRESHOLD := 0.35


## Сохраняет пресеты светильников ресурсами и возвращает их по id.
static func save_presets() -> Dictionary[StringName, LampPreset]:
	DirAccess.make_dir_recursive_absolute(PRESET_DIR)
	var result: Dictionary[StringName, LampPreset] = {}
	for id: StringName in PRESETS:
		var preset := LampPreset.new()
		var values: Dictionary = PRESETS[id]
		for key: String in values:
			preset.set(key, values[key])
		var path := PRESET_DIR + String(id) + ".tres"
		var error := ResourceSaver.save(preset, path)
		assert(error == OK, "не сохранён пресет " + path)
		result[id] = load(path)
	return result


## Сколько светильников уровня отбрасывают тень (без луны и без светильников вариантов).
static func shadowed_count() -> int:
	var count := 0
	for rows: Array[Array] in [STREET_LAMPS, WALL_LANTERNS, OPEN_LIGHTS]:
		for row in rows:
			if row[row.size() - 1]:
				count += 1
	return count
