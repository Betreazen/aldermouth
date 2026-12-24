extends GutTest
## Ожидание навигации при загрузке уровня (`SceneHelpers.wait_navigation`). Карта и регионы
## Godot 4.7 синхронизируются асинхронно, задачами общего пула потоков: регион попадает в карту
## не за фиксированное число физических кадров. Без нагрузки — на 4–5-м кадре, а при занятом пуле
## позже. Запрос пути до этого возвращает пустой путь. Пул здесь занят нарочно.

## Квадрат навмеша, м.
const SIZE := 4.0
## Задачи, занимающие пул: по две на поток, каждая держит поток столько миллисекунд.
const BUSY_TASKS_PER_THREAD := 2
const BUSY_MSEC := 40

var _viewport: SubViewport
var _busy: Array[int] = []


func after_each() -> void:
	for task in _busy:
		WorkerThreadPool.wait_for_task_completion(task)
	_busy.clear()
	if _viewport != null:
		_viewport.free()
		_viewport = null


func test_waits_until_region_is_on_map_under_busy_pool() -> void:
	var world := _open_world()
	var region := _add_region(world)
	_occupy_pool()
	var map := world.get_world_3d().navigation_map
	var inside := Vector3(SIZE * 0.5, 0.0, SIZE * 0.5)
	assert_true(await SceneHelpers.wait_navigation(get_tree(), world), "регион попал в карту до предела")
	assert_eq(NavigationServer3D.map_get_closest_point_owner(map, inside), region.get_rid(), "ближайший полигон — региона")
	assert_false(NavigationServer3D.map_get_path(map, Vector3(0.5, 0.0, 0.5), Vector3(SIZE - 0.5, 0.0, SIZE - 0.5), true).is_empty(), "путь по региону есть")


func test_no_regions_returns_at_once() -> void:
	var world := _open_world()
	var before := Engine.get_physics_frames()
	assert_true(await SceneHelpers.wait_navigation(get_tree(), world), "регионов нет — ждать нечего")
	assert_eq(Engine.get_physics_frames(), before, "без регионов ни одного кадра ожидания")


func test_region_without_polygons_is_skipped() -> void:
	var world := _open_world()
	var empty := NavigationRegion3D.new()
	empty.navigation_mesh = NavigationMesh.new()
	world.add_child(empty)
	assert_true(await SceneHelpers.wait_navigation(get_tree(), world, 1), "регион без полигонов не ждётся")


## Мир в своём `World3D`: своя карта навигации, без итераций прошлых тестов.
func _open_world() -> Node3D:
	_viewport = SubViewport.new()
	_viewport.own_world_3d = true
	_viewport.size = Vector2i(2, 2)
	_viewport.render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child(_viewport)
	var world := Node3D.new()
	_viewport.add_child(world)
	return world


func _add_region(world: Node3D) -> NavigationRegion3D:
	var navmesh := NavigationMesh.new()
	navmesh.vertices = PackedVector3Array([Vector3(0, 0, 0), Vector3(SIZE, 0, 0), Vector3(SIZE, 0, SIZE), Vector3(0, 0, SIZE)])
	navmesh.add_polygon(PackedInt32Array([0, 1, 2, 3]))
	var region := NavigationRegion3D.new()
	region.navigation_mesh = navmesh
	world.add_child(region)
	return region


## Занимает все потоки пула задачами высокого приоритета: задачи синхронизации навигации встают за ними.
func _occupy_pool() -> void:
	for i in OS.get_processor_count() * BUSY_TASKS_PER_THREAD:
		_busy.append(WorkerThreadPool.add_task(func() -> void: OS.delay_msec(BUSY_MSEC), true, "navigation_sync_busy"))
