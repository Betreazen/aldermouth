class_name TestDirs
extends RefCounted
## Временные файлы тестов под `user://` — в своём каталоге у каждого процесса Godot. Параллельные
## прогоны (две сессии, `check.sh` и ручной GUT) иначе портят копии и стенды друг друга: каталог
## `user://` у проекта один.

## Корень временных файлов этого процесса: `user://tests/<pid>/`.
static func root() -> String:
	return "user://tests/%d/" % OS.get_process_id()


## Путь внутри корня процесса; каталог корня создаётся, чтобы в него можно было сразу писать файл.
static func path(relative: String) -> String:
	DirAccess.make_dir_recursive_absolute(root())
	return root() + relative
