class_name SceneHelpers
extends RefCounted
## Общие помощники тестов на сцене: загрузка уровня, ожидание кадров, уборка, доступ к актёрам.
## Уровень грузится через тот же поток сцен, что и в игре: `App` без автозапуска,
## `SceneFlow.start_level` / `start_scene`. Тестам отдаётся сборка миссии — `MissionSession`.
## Тесты гавани (`harbor_level_tests.gd`, заморожены) этими помощниками не пользуются.

const APP_SCENE := "res://app/app.tscn"
## Предел ожидания навигации после старта миссии, физических кадров (`wait_navigation`).
const NAV_SYNC_MAX_FRAMES := 120


## `App` без автозапуска в `tree.root`: поток ведёт тест.
static func add_app(tree: SceneTree) -> App:
	var app := (load(APP_SCENE) as PackedScene).instantiate() as App
	app.autostart = false
	tree.root.add_child(app)
	return app


## Ждёт конца загрузки: поток вышел из `LOADING` (миссия или отказ). Возвращает сразу из сигнала
## потока — в том же кадре, где собрана миссия, поэтому отсчёт кадров после него тот же, что был
## при загрузке сцены прямо в тесте (фаза такта мира не сдвигается).
static func wait_loaded(app: App) -> void:
	while app.flow.state == SceneFlow.State.LOADING:
		await app.flow.state_changed


## Уровень `level_id` из данных через `SceneFlow`; после старта миссии ждёт `settle_frames`
## физических кадров и навигацию уровня в карте (`wait_navigation`). `null` — уровень не запустился
## (ошибка в журнале).
static func boot_level(tree: SceneTree, level_id: String, settle_frames: int) -> MissionSession:
	var app := add_app(tree)
	app.flow.start_level(level_id)
	return await _settle(tree, app, settle_frames)


## Сцена уровня по пути (стенд без данных) через `SceneFlow`; см. `boot_level`.
static func boot_scene(tree: SceneTree, scene_path: String, settle_frames: int) -> MissionSession:
	var app := add_app(tree)
	app.flow.start_scene(scene_path)
	return await _settle(tree, app, settle_frames)


## Удаляет все `App` из `tree.root` (с ними — миссии) и ждёт два кадра, пока они освободятся.
static func teardown(tree: SceneTree) -> void:
	tree.paused = false
	for child in tree.root.get_children():
		if child is App:
			child.queue_free()
	await tree.process_frame
	await tree.process_frame


## Охранник `guard_name` из узла `Actors` уровня; ошибка Godot, если такого узла нет.
static func guard(session: MissionSession, guard_name: String) -> Guard:
	return session.level.get_node("Actors/" + guard_name) as Guard


## Ставит игрока ступнями в `feet` через `Player.place_at`: скорость и движение сброшены, камера
## и интерполяция подтянуты к телу.
static func place_player(session: MissionSession, feet: Vector3) -> void:
	session.context.player.place_at(feet)


## Ждёт `count` физических кадров.
static func frames(tree: SceneTree, count: int) -> void:
	for i in count:
		await tree.physics_frame


## Ждёт, пока `condition` вернёт true, не дольше `max_frames` физических кадров.
## Возвращает значение условия на выходе.
static func wait_for(tree: SceneTree, condition: Callable, max_frames: int) -> bool:
	for i in max_frames:
		if condition.call():
			return true
		await tree.physics_frame
	return bool(condition.call())


## Ждёт, пока текущая итерация карты навигации `root` содержит каждый включённый регион с полигонами
## под `root`, не дольше `max_frames` физических кадров. Возвращает итог ожидания. Карта и регионы
## Godot 4.7 синхронизируются асинхронно, задачами общего пула потоков. Без нагрузки регион уровня
## попадает в карту на 4–5-м физическом кадре, при занятом пуле позже. Число кадров ничего не
## гарантирует, поэтому проверяется сама карта. Признак: ближайший полигон к точке внутри первого
## полигона региона принадлежит этому региону. Номера итераций карты не годятся: карта общая с
## прошлыми тестами, и её итерация может быть собрана ещё без нового региона.
static func wait_navigation(tree: SceneTree, root: Node3D, max_frames: int = NAV_SYNC_MAX_FRAMES) -> bool:
	var map := root.get_world_3d().navigation_map
	var probes := {}  # RID региона → точка внутри его первого полигона.
	for node in root.find_children("*", "NavigationRegion3D", true, false):
		var region := node as NavigationRegion3D
		var navmesh := region.navigation_mesh
		if region.enabled and navmesh != null and navmesh.get_polygon_count() > 0:
			probes[region.get_rid()] = region.global_transform * _polygon_center(navmesh, 0)
	return await wait_for(tree, func() -> bool: return _regions_on_map(map, probes), max_frames)


static func _settle(tree: SceneTree, app: App, settle_frames: int) -> MissionSession:
	await wait_loaded(app)
	if app.flow.state != SceneFlow.State.MISSION:
		push_error("уровень не запустился: %s" % app.flow.failure_key)
		return null
	var session := app.flow.session
	await frames(tree, settle_frames)
	# Обычно навигация к этому кадру уже в карте: лишних кадров нет, фаза такта мира прежняя.
	if not await wait_navigation(tree, session.level):
		push_error("навигация уровня не попала в карту за %d физических кадров" % NAV_SYNC_MAX_FRAMES)
	return session


## Центр выпуклого полигона `index` навмеша, в координатах навмеша.
static func _polygon_center(navmesh: NavigationMesh, index: int) -> Vector3:
	var vertices := navmesh.vertices
	var polygon := navmesh.get_polygon(index)
	var sum := Vector3.ZERO
	for i in polygon:
		sum += vertices[i]
	return sum / polygon.size()


## Все ли регионы `probes` в текущей итерации карты. До первой итерации карту не спрашиваем: запрос к
## ней — ошибка движка.
static func _regions_on_map(map: RID, probes: Dictionary) -> bool:
	if probes.is_empty():
		return true
	if NavigationServer3D.map_get_iteration_id(map) == 0:
		return false
	for region: RID in probes:
		if NavigationServer3D.map_get_closest_point_owner(map, probes[region]) != region:
			return false
	return true
