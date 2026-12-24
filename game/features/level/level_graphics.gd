class_name LevelGraphics
extends RefCounted
## Свет и графика уровня при загрузке (слой 1 и пресеты графики).
##
## Светильникам (`PropFixture`) — числа лампы из `lamps.toml` по id пресета (тот же источник, что у
## ядра) и затухание света и тени из пресета графики. Луне — тени по пресету, окружению — SSAO, SSIL и
## туман, мелким предметам `KitAssembler` — дальность видимости. Узлы, которые появятся в уровне позже
## (вариант оформления), настраивает `Level` через `apply_node`.

const LAMP_PRESETS_PATH := "lamps.presets"
## Метка: значение, заданное сценой до первого применения пресета.
const AUTHORED := &"graphics_authored"

## Числа ламп по id пресета (`lamps.toml [presets]`).
var _lamps: Dictionary
## Итоговые значения пресета графики (`GraphicsSettings.effective()`).
var _values: Dictionary


func _init(config: GameConfig, values: Dictionary) -> void:
	_lamps = config.section(LAMP_PRESETS_PATH)
	_values = values


## Применяет к вьюпорту масштаб отрисовки и отсечение по перекрытию пресета.
static func apply_viewport(viewport: Viewport, values: Dictionary) -> void:
	viewport.scaling_3d_scale = float(values["render_scale"])
	viewport.use_occlusion_culling = bool(values["occlusion_culling"])


## Дальность самой дальней лампы `lamps.toml`, м: ближе неё пресет графики гасить свет не может.
static func max_lamp_reach(config: GameConfig) -> float:
	var out := 0.0
	for stats: Dictionary in config.section(LAMP_PRESETS_PATH).values():
		out = maxf(out, float(stats[PropFixture.REACH]))
	return out


## Настраивает `root` и всех его потомков.
func apply(root: Node) -> void:
	apply_node(root)
	for node in root.find_children("*", "", true, false):
		apply_node(node)


## Настраивает один узел, если он светильник, луна, окружение или сборка мелких предметов.
func apply_node(node: Node) -> void:
	if node is PropFixture:
		_fixture(node as PropFixture)
	elif node is KitAssembler:
		(node as KitAssembler).small_prop_range = float(_values["small_prop_range"])
	elif node is DirectionalLight3D:
		_sun(node as DirectionalLight3D)
	elif node is WorldEnvironment:
		_environment(node as WorldEnvironment)


func _fixture(fixture: PropFixture) -> void:
	if fixture.lamp == null:
		return
	var id := fixture.lamp.lamp_id()
	if not _lamps.has(id):
		push_error("Светильник %s: нет лампы «%s» в lamps.toml" % [fixture.get_path(), id])
		return
	fixture.configure(_lamps[id], _values)


## Тень луны — только если её дала сцена и разрешает пресет. Заданное сценой запоминается при первом
## применении: пресет можно применять повторно (смена пресета, замер кадра).
func _sun(sun: DirectionalLight3D) -> void:
	if not sun.has_meta(AUTHORED):
		sun.set_meta(AUTHORED, sun.shadow_enabled)
	sun.shadow_enabled = bool(sun.get_meta(AUTHORED)) and bool(_values["sun_shadows"])


## Копия окружения сцены (ресурс сцены общий для всех её копий) с SSAO, SSIL и туманом пресета. Туман
## пресет только выключает: включённый остаётся таким, каким его задала сцена. Копия всегда — от
## окружения сцены, а не от прошлого применения.
func _environment(world_environment: WorldEnvironment) -> void:
	if world_environment.environment == null:
		return
	if not world_environment.has_meta(AUTHORED):
		world_environment.set_meta(AUTHORED, world_environment.environment)
	var environment := (world_environment.get_meta(AUTHORED) as Environment).duplicate() as Environment
	environment.ssao_enabled = bool(_values["ssao"])
	environment.ssil_enabled = bool(_values["ssil"])
	if not bool(_values["fog"]):
		environment.fog_enabled = false
		environment.volumetric_fog_enabled = false
	world_environment.environment = environment
