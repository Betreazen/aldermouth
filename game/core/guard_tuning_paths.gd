class_name GuardTuningPaths
extends RefCounted
## Составные пути настроек охраны: архетип из guards.toml ссылается на профиль восприятия
## и профиль поведения, поэтому путь собирается из префикса, имени и ключа. Части — константами:
## префиксы `*_PATH` проверяет test_config_paths.gd, а полные пути для архетипов `guard` и `noble`
## перечислены там же явным списком.

const ARCHETYPES_PATH := "guards.archetypes"
const BEHAVIOURS_PATH := "guards.behaviours"
const PERCEPTION_PROFILES_PATH := "perception.profiles"
## Ключ архетипа: имя профиля восприятия.
const ARCHETYPE_PERCEPTION_KEY := "perception"
## Ключ архетипа: имя профиля поведения.
const ARCHETYPE_BEHAVIOUR_KEY := "behaviour"
## Ключ архетипа: капюшон на голове.
const ARCHETYPE_HOOD_KEY := "hood"
## Раздел профиля восприятия: зрение.
const VISION_KEY := "vision"


## Капюшон архетипа (`guards.archetypes.<архетип>.hood`). Архетипа нет — `true`: костюм как есть.
static func hood(config: GameConfig, archetype: StringName) -> bool:
	if not config.has_archetype(archetype):
		return true
	var shown: bool = config.value("%s.%s.%s" % [ARCHETYPES_PATH, archetype, ARCHETYPE_HOOD_KEY])
	return shown


## Зрение архетипа (`perception.profiles.<профиль>.vision`). Пустой словарь, если архетипа нет.
static func vision(config: GameConfig, archetype: StringName) -> Dictionary:
	var profile := _profile(config, archetype, ARCHETYPE_PERCEPTION_KEY)
	if profile.is_empty():
		return {}
	return config.section("%s.%s.%s" % [PERCEPTION_PROFILES_PATH, profile, VISION_KEY])


## Профиль поведения архетипа (`guards.behaviours.<профиль>`). Пустой словарь, если архетипа нет.
static func behaviour(config: GameConfig, archetype: StringName) -> Dictionary:
	var profile := _profile(config, archetype, ARCHETYPE_BEHAVIOUR_KEY)
	if profile.is_empty():
		return {}
	return config.section("%s.%s" % [BEHAVIOURS_PATH, profile])


static func _profile(config: GameConfig, archetype: StringName, key: String) -> String:
	if not config.has_archetype(archetype):
		return ""
	var profile: String = config.value("%s.%s.%s" % [ARCHETYPES_PATH, archetype, key])
	return profile
