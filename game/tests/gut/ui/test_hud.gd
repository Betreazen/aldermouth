extends GutTest
## HUD по снимку: непрерывное — из снимка мира раз в кадр, разовое —
## сигналами; игрока и охраны HUD не знает. Снимок подменён или взят у мира без игрока.

const HUD_SCENE := "res://ui/hud/hud.tscn"
const TUNING_DIRECTORY := "res://data/tuning"
## Типы, которых у HUD быть не должно: HUD не держит игрока и охрану.
const BANNED_TYPES: Array[String] = ["Player", "Guard", "PlayerAbility"]
const OBJECTIVE_KEY := &"OBJ_REACH_EXTRACTION"
const PROMPT_KEY := &"HUD_PROMPT_TAKEDOWN_NOT_BEHIND"
const RESULT_KEY := MissionDirector.COMPLETED_KEY
const FATAL_KEY := MissionSession.FAIL_CONFIG

var _hud: Hud
var _snapshot: Dictionary = {}
var _reads: int = 0


func before_each() -> void:
	_hud = (load(HUD_SCENE) as PackedScene).instantiate() as Hud
	add_child_autofree(_hud)
	_snapshot = {"blink_cooldown": 0.0}
	_reads = 0


func test_cooldown_bar_follows_substituted_snapshot() -> void:
	var bar := _hud.get_node("%BlinkCooldown") as ProgressBar
	_hud.bind_snapshot(_read_snapshot)
	_snapshot["blink_cooldown"] = 0.75
	await wait_process_frames(1)
	assert_almost_eq(bar.value, 0.75, 0.0001, "полоса — по снимку")
	_snapshot["blink_cooldown"] = 0.0
	await wait_process_frames(1)
	assert_almost_eq(bar.value, 0.0, 0.0001, "телепорт готов")


## Один снимок на кадр для всех виджетов: подписчиков больше — чтений столько же.
func test_snapshot_is_read_once_per_frame() -> void:
	var frames: Array[int] = []
	_hud.snapshot_read.connect(func(_s: Dictionary) -> void: frames.append(Engine.get_process_frames()))
	_hud.snapshot_read.connect(func(_s: Dictionary) -> void: pass)
	_hud.bind_snapshot(_read_snapshot)
	await wait_process_frames(3)
	assert_gt(frames.size(), 1, "снимок читается каждый кадр")
	assert_eq(_reads, frames.size(), "одно чтение на кадр, а не на виджет")
	for i in range(1, frames.size()):
		assert_ne(frames[i], frames[i - 1], "не больше одного чтения за кадр")


func test_gone_snapshot_source_stops_reading() -> void:
	var source := Node.new()
	add_child(source)
	var emitted: Array[int] = [0]
	_hud.snapshot_read.connect(func(_s: Dictionary) -> void: emitted[0] += 1)
	_hud.bind_snapshot(source.get_index)
	source.free()
	await wait_process_frames(2)
	assert_false(_hud.is_processing(), "источника нет — HUD не читает")
	assert_eq(emitted[0], 0, "снимок не раздаётся")


func test_prompt_comes_through_context() -> void:
	var ctx := GameContext.new(null, null, null, null)
	var prompt := _hud.get_node("%Prompt") as Label
	_hud.bind_prompts(ctx)
	assert_false(prompt.visible, "в начале подсказки нет")
	ctx.show_prompt(PROMPT_KEY, true)
	assert_true(prompt.visible, "подсказка из контекста видна")
	assert_eq(prompt.text, String(PROMPT_KEY))
	assert_lt(prompt.modulate.a, 1.0, "пояснение без действия — тусклее")
	ctx.show_prompt(&"", false)
	assert_false(prompt.visible, "пустой ключ скрывает подсказку")


func test_objective_and_result_come_from_mission_signals() -> void:
	var mission := MissionDirector.new()
	add_child_autofree(mission)
	var ctx := GameContext.new(null, null, null, null)
	_hud.bind_prompts(ctx)
	_hud.bind_mission(mission)
	var banner := _hud.get_node("%Banner") as Control
	assert_false(banner.visible, "итога нет")
	mission.objective_changed.emit(OBJECTIVE_KEY)
	assert_eq((_hud.get_node("%Objective") as Label).text, String(OBJECTIVE_KEY), "строка задачи")
	ctx.show_prompt(PROMPT_KEY, false)
	mission.completed.emit(RESULT_KEY)
	assert_true(banner.visible, "баннер итога виден")
	assert_eq((banner.get_node("%Message") as Label).text, String(RESULT_KEY))
	assert_true((banner.get_node("%Hint") as Label).visible, "подсказка перезапуска видна")
	assert_false((_hud.get_node("%Prompt") as Label).visible, "итог прячет подсказку")


func test_failure_and_fatal_show_banner() -> void:
	var mission := MissionDirector.new()
	add_child_autofree(mission)
	_hud.bind_mission(mission)
	var message := _hud.get_node("%Banner/%Message") as Label
	mission.failed.emit(MissionDirector.CAUGHT_KEY)
	assert_eq(message.text, String(MissionDirector.CAUGHT_KEY), "провал — баннером")
	_hud.show_fatal(FATAL_KEY)
	assert_eq(message.text, String(FATAL_KEY), "фатальная ошибка — баннером")


func test_debug_fps_shows_only_when_asked() -> void:
	var fps := _hud.get_node("%DebugFps") as Label
	assert_false(fps.visible, "скрыт по умолчанию")
	_hud.set_debug_visible(true)
	await wait_process_frames(1)
	assert_true(fps.visible)
	assert_string_starts_with(fps.text, "FPS ")


## Боевой путь `Hud.bind(ctx, mission)`: настоящий мир ядра, в контексте нет ни игрока, ни охраны.
## Полоса читает снимок мира, подсказка из контекста и задача директора доходят.
func test_bind_works_with_real_world_and_no_player() -> void:
	var config := GameConfig.load_from(TUNING_DIRECTORY)
	var world := WorldHost.new()
	world.setup(config)
	add_child_autofree(world)
	var ctx := GameContext.new(config, world, null, null)
	assert_null(ctx.player, "игрока нет")
	assert_eq(ctx.guards.size(), 0, "охраны нет")
	var mission := MissionDirector.new()
	add_child_autofree(mission)
	var bar := _hud.get_node("%BlinkCooldown") as ProgressBar
	bar.value = 0.5
	_hud.bind(ctx, mission)
	await wait_process_frames(2)
	assert_almost_eq(bar.value, 0.0, 0.0001, "полоса — по снимку мира: телепорт готов")
	ctx.show_prompt(PROMPT_KEY, false)
	assert_true((_hud.get_node("%Prompt") as Label).visible, "подсказка из контекста видна")
	mission.objective_changed.emit(OBJECTIVE_KEY)
	assert_eq((_hud.get_node("%Objective") as Label).text, String(OBJECTIVE_KEY), "задача директора")


## Ни HUD, ни его виджеты не хранят игрока или охрану: в их свойствах таких типов нет.
func test_hud_and_widgets_hold_no_player_or_guard() -> void:
	var nodes: Array[Node] = [_hud]
	nodes.append_array(_hud.find_children("*", "", true, false))
	var checked := 0
	for node in nodes:
		var script := node.get_script() as Script
		if script == null:
			continue
		checked += 1
		for property: Dictionary in script.get_script_property_list():
			var type_name := String(property["class_name"]) + " " + String(property["hint_string"])
			for banned: String in BANNED_TYPES:
				assert_false(type_name.contains(banned), "%s.%s — %s" % [node.name, property["name"], banned])
	assert_gt(checked, 1, "проверены HUD и виджеты")


## На паузе HUD снимок не читает (`process_mode` — как у мира), хотя `UiRoot` работает всегда: меню
## паузы и экран итога лежат в `UiRoot`, а не в HUD.
func test_paused_hud_does_not_read_snapshot() -> void:
	var ui_root := CanvasLayer.new()
	ui_root.process_mode = Node.PROCESS_MODE_ALWAYS
	add_child_autofree(ui_root)
	_hud.reparent(ui_root)
	_hud.bind_snapshot(_read_snapshot)
	await wait_process_frames(1)
	get_tree().paused = true
	var before := _reads
	await wait_process_frames(3)
	var paused_reads := _reads - before
	get_tree().paused = false
	assert_eq(paused_reads, 0, "на паузе чтений нет")
	await wait_process_frames(2)
	assert_gt(_reads, before, "после паузы читает снова")


func _read_snapshot() -> Dictionary:
	_reads += 1
	return _snapshot
