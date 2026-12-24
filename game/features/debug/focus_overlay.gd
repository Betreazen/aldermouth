class_name FocusOverlay
extends Control
## Режим проверки: ключ запуска `--focus=<набор>`
## подсвечивает объекты набора из данных (`FocusSets`): каркас рамки объекта и метка с id видны
## сквозь стены и издалека, стрелка у края экрана ведёт к ближайшему объекту вне кадра. Действие
## `toggle_focus` прячет и показывает подсветку. `--spawn=<id>` ставит героя у объекта
## (`place_player`).
## Подключается к интерфейсу (`UiRoot`) только в отладочной сборке; уровень не трогает: рамки и
## метки — узлы самой подсветки, они следуют за объектами (охрана ходит).

const TOGGLE_ACTION := &"toggle_focus"
## Рамка без видимых частей объекта — куб с таким полуразмером, м.
const FALLBACK_HALF_SIZE := 0.25
## Метка над верхом рамки, м.
const LABEL_LIFT := 0.3
## Размер шрифта метки и пиксель (`fixed_size`: размер на экране не зависит от расстояния).
const LABEL_FONT_SIZE := 28
const LABEL_PIXEL_SIZE := 0.0012
## Отступ стрелки от края экрана и её размер, пиксели.
const ARROW_MARGIN := 48.0
const ARROW_SIZE := 22.0
const ARROW_FONT_SIZE := 18
## Запас снизу под строку справки по клавишам HUD, пиксели от нижнего края: стрелка и подпись
## выше. Берётся, если прямоугольник справки не передан (`bottom_reserve`).
const HUD_HELP_RESERVE := 96.0
## Точка ближе этого перед камерой считается за спиной (стрелка, а не проекция), м.
const MIN_DEPTH := 0.05
## Предел объектов набора (отладка): сверх него — предупреждение и обрезка.
const MAX_MARKED := 500
## `--spawn`: шаг поиска свободного места, м; шагов к точке появления и колец вокруг; направлений
## на кольце.
const SPAWN_STEP := 0.5
const SPAWN_STEPS := 4
const SPAWN_RING := 8
## Рёбра коробки парами углов `AABB.get_endpoint`.
const BOX_EDGES := [[0, 1], [1, 3], [3, 2], [2, 0], [4, 5], [5, 7], [7, 6], [6, 4], [0, 4], [1, 5], [2, 6], [3, 7]]

var _marked: Array[Node3D] = []
## Рамка на объект (тот же порядок, что `_marked`).
var _frames: Array[MeshInstance3D] = []
var _color := Color.WHITE
var _marks: Node3D
## Ближайший объект вне кадра и точка стрелки на экране; `null` — стрелки нет.
var _arrow_target: Node3D
var _arrow_at := Vector2.ZERO
var _arrow_dir := Vector2.ZERO
## Сколько пикселей снизу занято справкой HUD: функция без аргументов → float. Задаёт тот, кто знает
## и HUD, и подсветку (`SceneFlow`); подсветка о HUD не знает. Пусто или узел ушёл — `HUD_HELP_RESERVE`.
var bottom_reserve: Callable


## Подключает подсветку набора `set_name` к `parent`, если сборка отладочная (`OS.is_debug_build()`
## у вызывающего). Без набора — `null`; неизвестный набор — `null` и предупреждение со списком.
static func attach(parent: Node, level: Node, set_name: String, debug_build: bool, sets: FocusSets = null) -> FocusOverlay:
	if not debug_build or level == null or set_name.is_empty():
		return null
	if sets == null:
		sets = sets_for(level)
	if not sets.has(set_name):
		push_warning("Режим проверки: набора «%s» нет; известные: %s (%s и focus.toml уровня)" % [set_name, ", ".join(sets.names()), FocusSets.DATA_PATH])
		return null
	var found := sets.find(set_name, level)
	if found.is_empty():
		push_warning("Режим проверки: набор «%s» не нашёл в уровне ни одного объекта" % set_name)
		return null
	if found.size() > MAX_MARKED:
		push_warning("Режим проверки: в наборе «%s» %d объектов, подсвечены первые %d" % [set_name, found.size(), MAX_MARKED])
		found.resize(MAX_MARKED)
	var overlay := FocusOverlay.new()
	overlay.name = "FocusOverlay"
	overlay._color = sets.color(set_name)
	overlay._marked = found
	parent.add_child(overlay)
	return overlay


## Первое свободное место из кандидатов: сама точка `feet`, шаги `SPAWN_STEP` к точке появления
## (направление `home`, до `SPAWN_STEPS`), затем круги радиусом в те же шаги по `SPAWN_RING`
## направлений; каждая точка — и на шаг выше. `fits(точка) -> bool` — помещается ли тело; нигде —
## `null`.
static func free_spot(feet: Vector3, home: Vector3, fits: Callable) -> Variant:
	var candidates: Array[Vector3] = []
	for step: int in SPAWN_STEPS + 1:
		candidates.append(feet + home * SPAWN_STEP * step)
	for ring: int in range(1, SPAWN_STEPS + 1):
		for k: int in SPAWN_RING:
			var angle := TAU * k / SPAWN_RING
			candidates.append(feet + Vector3(cos(angle), 0.0, sin(angle)) * SPAWN_STEP * ring)
	# Каждая точка — и на шаг выше: низ рамки бывает под полом (лестница, плита), тело там не встанет.
	for point in candidates:
		for lift: float in [0.0, SPAWN_STEP]:
			var lifted := point + Vector3.UP * lift
			if fits.call(lifted):
				return lifted
	return null


## Ставит героя `player` в `spawn.distance` м от края рамки объекта `id` уровня — в сторону обычной
## точки появления, на высоте низа рамки, лицом к объекту. Героя игры переносит `Player.place_at`
## (скорость, движение ядра, камера) в первое место, где тело помещается (`free_spot`); не нашлось —
## остаётся исходная точка и предупреждение. Физика уровня к запросу должна быть готова: вызывать
## не раньше первого физического кадра миссии.
## `false` — сборка выпускная или id не найден (тогда предупреждение), герой не сдвинут.
static func place_player(player: Node3D, level: Level, id: String, debug_build: bool, sets: FocusSets = null) -> bool:
	if not debug_build or player == null or level == null or id.is_empty():
		return false
	var target := FocusSets.find_id(level, id)
	if target == null:
		push_warning("Режим проверки: объекта «%s» для --spawn в уровне нет" % id)
		return false
	if sets == null:
		sets = sets_for(level)
	var box := target.global_transform * local_bounds(target)
	var center := box.get_center()
	var home := level.player_spawn.global_position if level.player_spawn != null else player.global_position
	var away := Vector3(home.x - center.x, 0.0, home.z - center.z)
	away = away.normalized() if not away.is_zero_approx() else Vector3.BACK
	# От края рамки, а не от центра: у крупного объекта герой не окажется внутри.
	var half_depth := absf(away.x) * box.size.x * 0.5 + absf(away.z) * box.size.z * 0.5
	var feet := Vector3(center.x, box.position.y, center.z) + away * (half_depth + sets.spawn_distance())
	var hero := player as Player
	if hero != null:
		var fits := func(p: Vector3) -> bool: return hero.context.traversal.body_fits(hero, p, false, hero.exclusions())
		var spot: Variant = free_spot(feet, away, fits)
		if spot == null:
			push_warning("Режим проверки: у «%s» нет свободного места для героя, стоит в %s" % [id, feet])
		else:
			feet = spot
	# Поворот — до переноса: `place_at` снимает интерполяцию и ставит камеру уже с новым поворотом.
	var look := Vector3(feet.x - center.x, 0.0, feet.z - center.z)
	var facing := look if not look.is_zero_approx() else away
	player.rotation = Vector3(0.0, atan2(facing.x, facing.z), 0.0)
	if hero != null:
		hero.place_at(feet)
	else:
		player.global_position = feet
		player.reset_physics_interpolation()
	return true


## Наборы для уровня: общие и `focus.toml` его папки данных; у узла без `level_id` — общие.
static func sets_for(level: Node) -> FocusSets:
	if level is Level and not (level as Level).level_id.is_empty():
		return FocusSets.for_level(Level.LEVELS_DIR + (level as Level).level_id)
	return FocusSets.load_file(FocusSets.DATA_PATH)


## Рамка объекта в его осях: видимые части (с внутренними детьми, как меш `Block`), иначе формы
## коллизии, иначе куб `FALLBACK_HALF_SIZE`.
static func local_bounds(node: Node3D) -> AABB:
	var inverse := node.global_transform.affine_inverse()
	var box := AABB()
	var found := false
	for part in _parts(node):
		var local := inverse * part.global_transform * _part_aabb(part)
		box = local if not found else box.merge(local)
		found = true
	if not found:
		return AABB(-Vector3.ONE * FALLBACK_HALF_SIZE, Vector3.ONE * FALLBACK_HALF_SIZE * 2.0)
	return box


func marked() -> Array[Node3D]:
	return _marked


func is_shown() -> bool:
	return _marks.visible


func toggle() -> void:
	_marks.visible = not _marks.visible
	queue_redraw()


## Ближайший к `from` объект набора; объектов нет — `null`.
func nearest(from: Vector3) -> Node3D:
	var best: Node3D
	var best_distance := INF
	for node in _marked:
		if not is_instance_valid(node):
			continue
		var distance := from.distance_squared_to(node.global_position)
		if distance < best_distance:
			best = node
			best_distance = distance
	return best


func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	# Перерисовка идёт и на паузе: стрелка там прячется (`_draw`), а не застывает поверх меню.
	process_mode = Node.PROCESS_MODE_ALWAYS
	_marks = Node3D.new()
	_marks.name = "Marks"
	add_child(_marks)
	var material := _line_material()
	for node in _marked:
		_frames.append(_frame(node, material))


func _unhandled_input(event: InputEvent) -> void:
	if event.is_action_pressed(TOGGLE_ACTION):
		toggle()
		get_viewport().set_input_as_handled()


func _process(_delta: float) -> void:
	# Скрыта или пауза: рамки не видны, стрелку не ищем. Нарисованную стрелку стираем один раз.
	if not is_shown() or get_tree().paused:
		if _arrow_target != null:
			_arrow_target = null
			queue_redraw()
		return
	for i in _marked.size():
		var alive := is_instance_valid(_marked[i])
		_frames[i].visible = alive
		if alive:
			_frames[i].global_transform = _marked[i].global_transform
	_aim_arrow()
	queue_redraw()


func _draw() -> void:
	# На паузе стрелки нет: поверх меню паузы она ни к чему.
	if _arrow_target == null or not is_shown() or get_tree().paused:
		return
	var side := _arrow_dir.orthogonal()
	var tip := _arrow_at + _arrow_dir * ARROW_SIZE
	var back := _arrow_at - _arrow_dir * ARROW_SIZE * 0.5
	draw_colored_polygon(PackedVector2Array([tip, back + side * ARROW_SIZE * 0.7, back - side * ARROW_SIZE * 0.7]), _color)
	var camera := get_viewport().get_camera_3d()
	var meters := camera.global_position.distance_to(_arrow_target.global_position) if camera != null else 0.0
	var text := "%s · %d м" % [FocusSets.node_id(_arrow_target), roundi(meters)]
	var font := get_theme_default_font()
	var width := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, ARROW_FONT_SIZE).x
	var screen := get_viewport_rect().size
	# Подпись — с внутренней стороны стрелки: у правого края текст левее неё, у левого — правее.
	var inward := back - _arrow_dir * ARROW_SIZE - Vector2(width * (0.5 + 0.5 * _arrow_dir.x), -ARROW_FONT_SIZE * 0.35)
	# Подпись тоже выше справки HUD.
	var at := inward.clamp(Vector2(0.0, ARROW_FONT_SIZE), screen - Vector2(width, minf(_help_reserve(), screen.y * 0.5)))
	draw_string(font, at, text, HORIZONTAL_ALIGNMENT_LEFT, -1, ARROW_FONT_SIZE, _color)


## Стрелка к ближайшему из объектов вне кадра (за краем или за спиной); все в кадре — стрелки нет.
func _aim_arrow() -> void:
	_arrow_target = null
	var camera := get_viewport().get_camera_3d()
	if camera == null:
		return
	var screen := get_viewport_rect()
	var best_distance := INF
	for node in _marked:
		if not is_instance_valid(node):
			continue
		var distance := camera.global_position.distance_squared_to(node.global_position)
		if distance >= best_distance:
			continue
		var direction: Variant = _off_screen_direction(camera, screen.size, node.global_position)
		if direction != null:
			_arrow_target = node
			_arrow_dir = direction
			best_distance = distance
	if _arrow_target == null:
		return
	_arrow_at = arrow_point(_arrow_dir, screen.size, _help_reserve())


## Место стрелки с направлением `dir` на экране `screen`: на краю безопасной области (`safe_rect`)
## по лучу из её середины. Направление не меняется, только место.
static func arrow_point(dir: Vector2, screen: Vector2, help_reserve: float) -> Vector2:
	var safe := safe_rect(screen, help_reserve)
	var half := safe.size * 0.5
	var reach := minf(half.x / maxf(absf(dir.x), 1e-4), half.y / maxf(absf(dir.y), 1e-4))
	return safe.get_center() + dir * reach


## Где может стоять точка стрелки: `ARROW_MARGIN` от краёв, снизу — ещё и выше справки HUD
## (`help_reserve` пикселей) на длину острия. В маленьком окне отступ не больше четверти экрана, а
## запас снизу — не больше половины: стрелка остаётся на экране.
static func safe_rect(screen: Vector2, help_reserve: float) -> Rect2:
	var margin := minf(ARROW_MARGIN, minf(screen.x, screen.y) * 0.25)
	var bottom := minf(maxf(margin, help_reserve + ARROW_SIZE * 1.5), screen.y * 0.5)
	return Rect2(margin, margin, screen.x - margin * 2.0, screen.y - margin - bottom)


## Пиксели снизу под справку HUD: от `bottom_reserve`, а без него — `HUD_HELP_RESERVE`.
func _help_reserve() -> float:
	return float(bottom_reserve.call()) if bottom_reserve.is_valid() else HUD_HELP_RESERVE


## Единичное направление на экране к точке вне кадра; точка в кадре — `null`. В осях камеры −Z —
## вперёд: точку за спиной и в плоскости камеры не проецируем (проекция там не определена) —
## направление берём по её сдвигу вбок и вверх.
## Поза камеры — `global_transform`, проекция — `get_camera_projection()`, оба считаются сразу.
## `unproject_position` не годится: он берёт `get_camera_transform()`, а у камеры с интерполяцией
## физики (`physics/common/physics_interpolation`) та отстаёт от позы до следующих тактов — одни и
## те же входы давали разные стрелки.
static func _off_screen_direction(camera: Camera3D, screen_size: Vector2, point: Vector3) -> Variant:
	var local := camera.global_transform.affine_inverse() * point
	var direction := Vector2(local.x, -local.y)
	if local.z < -MIN_DEPTH:
		var clip := camera.get_camera_projection() * Vector4(local.x, local.y, local.z, 1.0)
		var ndc := Vector2(clip.x, clip.y) / clip.w
		if absf(ndc.x) <= 1.0 and absf(ndc.y) <= 1.0:
			return null
		# Сдвиг от центра в пикселях: у широкого окна угол стрелки — с учётом сторон экрана.
		direction = Vector2(ndc.x * screen_size.x, -ndc.y * screen_size.y)
	return direction.normalized() if not direction.is_zero_approx() else Vector2.DOWN


## Каркас рамки объекта и метка с id над ней.
func _frame(node: Node3D, material: Material) -> MeshInstance3D:
	var box := local_bounds(node)
	var frame := MeshInstance3D.new()
	frame.name = "Frame"
	frame.mesh = _box_lines(box)
	frame.material_override = material
	frame.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	_marks.add_child(frame)
	frame.global_transform = node.global_transform
	var label := Label3D.new()
	label.name = "Label"
	label.text = FocusSets.node_id(node)
	label.billboard = BaseMaterial3D.BILLBOARD_ENABLED
	label.no_depth_test = true
	label.fixed_size = true
	label.pixel_size = LABEL_PIXEL_SIZE
	label.font_size = LABEL_FONT_SIZE
	label.modulate = _color
	label.outline_size = LABEL_FONT_SIZE / 4
	label.render_priority = 1
	label.position = Vector3(box.get_center().x, box.end.y + LABEL_LIFT, box.get_center().z)
	frame.add_child(label)
	return frame


func _line_material() -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.no_depth_test = true
	material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	material.albedo_color = _color
	material.render_priority = 1
	return material


## Двенадцать рёбер коробки `box` отрезками.
static func _box_lines(box: AABB) -> ImmediateMesh:
	var mesh := ImmediateMesh.new()
	mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	for edge: Array in BOX_EDGES:
		mesh.surface_add_vertex(box.get_endpoint(edge[0]))
		mesh.surface_add_vertex(box.get_endpoint(edge[1]))
	mesh.surface_end()
	return mesh


## Видимые части объекта (геометрия без надписей, не свет, видимая в дереве) с внутренними детьми;
## нет — формы коллизии.
static func _parts(node: Node3D) -> Array[Node3D]:
	var visuals: Array[Node3D] = []
	var shapes: Array[Node3D] = []
	_walk(node, visuals, shapes)
	return visuals if not visuals.is_empty() else shapes


static func _walk(node: Node, visuals: Array[Node3D], shapes: Array[Node3D]) -> void:
	for child in node.get_children(true):
		if _is_body_part(child):
			visuals.append(child as Node3D)
		elif child is CollisionShape3D and (child as CollisionShape3D).shape != null:
			shapes.append(child as Node3D)
		_walk(child, visuals, shapes)


static func _part_aabb(part: Node3D) -> AABB:
	if part is GeometryInstance3D:
		return (part as GeometryInstance3D).get_aabb()
	return (part as CollisionShape3D).shape.get_debug_mesh().get_aabb()


## Часть тела объекта для рамки: видимая геометрия с поверхностью, кроме надписей (метки над
## охраной и т. п. раздули бы рамку).
static func _is_body_part(node: Node) -> bool:
	return node is GeometryInstance3D and not node is Label3D \
		and (node as GeometryInstance3D).is_visible_in_tree() \
		and (node as GeometryInstance3D).get_aabb().has_surface()
