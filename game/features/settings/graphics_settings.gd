class_name GraphicsSettings
extends RefCounted
## Пресеты графики и выбор игрока («Пресеты графики»).
##
## Пресеты — `data/settings/graphics_presets.cfg` (`low`, `medium`, `high`; `[defaults] preset` — выбор
## без файла игрока). Выбор игрока — `user://settings.cfg [graphics]`: `preset` и только
## переопределённые поля. Смена пресета переопределения не сбрасывает: спросить игрока — дело меню
## (М19). Здесь только хранение и итоговые значения; применяет их `LevelGraphics` и `Main`.
##
## Значения проверяются: числа конечные и неотрицательные, масштаб отрисовки — в `RENDER_SCALE_RANGE`,
## затухание света начинается не ближе дальности самой дальней лампы (`min_light_fade`): иначе лампа
## гасла бы на экране, а ядро считало бы её светом. Плохой пресет поставки — ошибка
## загрузки, плохое переопределение игрока — предупреждение и пропуск.

const PRESETS_FILE := "res://data/settings/graphics_presets.cfg"
const USER_FILE := "user://settings.cfg"
const DEFAULTS_SECTION := "defaults"
const USER_SECTION := "graphics"
const PRESET_KEY := "preset"
## Поля каждого пресета и их типы — схема файла пресетов (чисел баланса здесь нет).
const FIELDS := {
	"render_scale": TYPE_FLOAT,
	"sun_shadows": TYPE_BOOL,
	"light_fade_begin": TYPE_FLOAT,
	"light_fade_length": TYPE_FLOAT,
	"shadow_fade_begin": TYPE_FLOAT,
	"shadow_budget": TYPE_INT,
	"small_prop_range": TYPE_FLOAT,
	"ssao": TYPE_BOOL,
	"ssil": TYPE_BOOL,
	"fog": TYPE_BOOL,
	"occlusion_culling": TYPE_BOOL,
}
## Допустимый масштаб отрисовки: предел схемы, как у диапазона в инспекторе.
const RENDER_SCALE_RANGE := Vector2(0.25, 2.0)
const LIGHT_FADE_FIELD := "light_fade_begin"
const RENDER_SCALE_FIELD := "render_scale"

## Пресеты по id: поле → значение.
var presets: Dictionary[String, Dictionary] = {}
## Пресет без выбора игрока.
var default_preset: String = ""
## Выбранный пресет.
var preset_id: String = ""
## Переопределённые игроком поля.
var overrides: Dictionary = {}
var _user_path: String = ""
var _min_light_fade := 0.0


## Читает пресеты и выбор игрока (`user_path` пустой — без выбора игрока). `min_light_fade` — дальность
## самой дальней лампы (`LevelGraphics.max_lamp_reach`). Ошибки файла пресетов — в лог, результат null.
static func load_from(presets_path: String, user_path: String, min_light_fade: float) -> GraphicsSettings:
	var problems := check_presets(presets_path, min_light_fade)
	if not problems.is_empty():
		push_error("Пресеты графики %s: %s" % [presets_path, "; ".join(problems)])
		return null
	var out := GraphicsSettings.new()
	out._user_path = user_path
	out._min_light_fade = min_light_fade
	var file := ConfigFile.new()
	file.load(presets_path)
	out.default_preset = str(file.get_value(DEFAULTS_SECTION, PRESET_KEY))
	for id in file.get_sections():
		if id == DEFAULTS_SECTION:
			continue
		var values := {}
		for field: String in FIELDS:
			values[field] = file.get_value(id, field)
		out.presets[id] = values
	out.preset_id = out.default_preset
	out._load_user()
	return out


## Нарушения файла пресетов: у каждого пресета ровно поля `FIELDS` нужных типов с допустимыми
## значениями, пресет по умолчанию существует. Пусто — файл верен.
static func check_presets(presets_path: String, min_light_fade: float) -> Array[String]:
	var file := ConfigFile.new()
	var error := file.load(presets_path)
	if error != OK:
		return ["не читается: %s" % error_string(error)]
	var out: Array[String] = []
	var ids: Array[String] = []
	for section in file.get_sections():
		if section != DEFAULTS_SECTION:
			ids.append(section)
	if ids.is_empty():
		out.append("нет ни одного пресета")
	for id in ids:
		for field: String in FIELDS:
			if not file.has_section_key(id, field):
				out.append("[%s] нет поля %s" % [id, field])
				continue
			var problem := value_problem(field, file.get_value(id, field), min_light_fade)
			if problem != "":
				out.append("[%s] %s: %s" % [id, field, problem])
		for key in file.get_section_keys(id):
			if not FIELDS.has(key):
				out.append("[%s] лишнее поле %s" % [id, key])
	var default_id: Variant = file.get_value(DEFAULTS_SECTION, PRESET_KEY, null)
	if not ids.has(default_id):
		out.append("[%s] %s: нет пресета %s" % [DEFAULTS_SECTION, PRESET_KEY, default_id])
	return out


## Что не так со значением поля (пусто — годно): тип, конечность и знак, пределы масштаба, затухание
## не ближе самой дальней лампы.
static func value_problem(field: String, value: Variant, min_light_fade: float) -> String:
	if not FIELDS.has(field):
		return "нет такого поля"
	if typeof(value) != FIELDS[field]:
		return "тип %s, нужен %s" % [type_string(typeof(value)), type_string(FIELDS[field])]
	if value is float:
		var x := float(value)
		if not is_finite(x) or x < 0.0:
			return "нужно конечное число ≥ 0, сейчас %s" % x
		if field == RENDER_SCALE_FIELD and (x < RENDER_SCALE_RANGE.x or x > RENDER_SCALE_RANGE.y):
			return "нужно в [%s, %s], сейчас %s" % [RENDER_SCALE_RANGE.x, RENDER_SCALE_RANGE.y, x]
		if field == LIGHT_FADE_FIELD and x < min_light_fade:
			return "лампа гасла бы на экране ближе своей дальности %s м (сейчас %s)" % [min_light_fade, x]
	elif value is int and int(value) < 0:
		return "нужно ≥ 0, сейчас %s" % value
	return ""


## Выбирает пресет; переопределения остаются. false — нет такого пресета.
func set_preset(id: String) -> bool:
	if not presets.has(id):
		push_warning("Нет пресета графики «%s»" % id)
		return false
	preset_id = id
	return true


## Переопределяет одно поле пресета. false — поле, тип или значение не годятся (предупреждение).
func set_override(field: String, value: Variant) -> bool:
	var problem := value_problem(field, value, _min_light_fade)
	if problem != "":
		push_warning("Поле графики «%s» = %s не принято: %s" % [field, value, problem])
		return false
	overrides[field] = value
	return true


func clear_override(field: String) -> void:
	overrides.erase(field)


## Итоговые значения: пресет и поверх него переопределения игрока.
func effective() -> Dictionary:
	var out := (presets[preset_id] as Dictionary).duplicate()
	out.merge(overrides, true)
	return out


## Записывает выбор игрока: id пресета и только переопределённые поля. Прочие разделы файла
## настроек игрока сохраняются; файл, который не читается, не перезаписывается.
func save() -> Error:
	var file := ConfigFile.new()
	if FileAccess.file_exists(_user_path):
		var error := file.load(_user_path)
		if error != OK:
			push_warning("Настройки игрока %s не читаются (%s): не перезаписываю" % [_user_path, error_string(error)])
			return error
	if file.has_section(USER_SECTION):
		file.erase_section(USER_SECTION)
	file.set_value(USER_SECTION, PRESET_KEY, preset_id)
	for field: String in overrides:
		file.set_value(USER_SECTION, field, overrides[field])
	return file.save(_user_path)


func _load_user() -> void:
	if _user_path.is_empty() or not FileAccess.file_exists(_user_path):
		return
	var file := ConfigFile.new()
	if file.load(_user_path) != OK or not file.has_section(USER_SECTION):
		return
	for key in file.get_section_keys(USER_SECTION):
		var value: Variant = file.get_value(USER_SECTION, key)
		if key == PRESET_KEY:
			set_preset(str(value))
		else:
			set_override(key, value)
