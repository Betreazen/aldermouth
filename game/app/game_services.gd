class_name GameServices
extends Node
## Сервисы игры на всё время работы `App`: настройки игры из TOML и настройки графики.
## Только то, что уже есть в коде; настройки игрока, подсказки и сохранения придут своими шагами
## (М19). Контекст одной миссии — другое: `GameContext`, его собирает `MissionSession`.
##
## Каждая новая миссия берёт настройки с диска заново (`reload`): правка TOML или выбора графики
## видна после перезапуска, как раньше при перечитывании сцены. Тест подменяет сервисы
## (`override`), и тогда они не перечитываются, пока подмену не снимут (`clear_override`).

## Настройка проекта с каталогом TOML-настроек.
const TUNING_DIRECTORY_SETTING := "game/config/tuning_directory"

var config: GameConfig
var graphics: GraphicsSettings
## Каталог записей трека: `TrackRecorder` каждой миссии пишет сюда. Тест подменяет его
## временным каталогом под `user://`, чтобы не мусорить в настоящую папку.
var track_directory: String = TrackRecorder.DEFAULT_DIRECTORY

## Сервисы подменены тестом: `reload` их не трогает.
var _overridden: bool = false


## Перечитывает настройки игры и графики с диска; подменённые остаются как есть. `false` — что-то
## не загрузилось (ошибки уже в журнале).
func reload() -> bool:
	if not _overridden:
		config = load_config()
		graphics = load_graphics(config) if config != null else null
	return config != null and graphics != null


## Подмена сервисов тестом: дальше миссии собираются на них, без чтения с диска.
func override(p_config: GameConfig, p_graphics: GraphicsSettings) -> void:
	config = p_config
	graphics = p_graphics
	_overridden = true


## Снимает подмену: следующая миссия снова читает настройки с диска.
func clear_override() -> void:
	_overridden = false


## Настройки игры из каталога проекта; `null` — не загрузились.
static func load_config() -> GameConfig:
	var directory := str(ProjectSettings.get_setting(TUNING_DIRECTORY_SETTING, ""))
	return GameConfig.load_from(directory)


## Пресеты графики с выбором игрока. Пресеты несут и затухание ламп: без них картинка разойдётся с
## правилами света. `null` — не загрузились.
static func load_graphics(p_config: GameConfig) -> GraphicsSettings:
	return GraphicsSettings.load_from(GraphicsSettings.PRESETS_FILE, GraphicsSettings.USER_FILE,
			LevelGraphics.max_lamp_reach(p_config))
