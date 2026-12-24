extends GutTest
## Проверка 3 (контракт интерьеров) у пустоты под сплошной крышей: проём тали склада фикстуры
## `minimal` открыт с пола этажа 1 до этажа 2 (верхнего), выреза кровли (`roof_cap`) нет, крыша над
## ним целая. Луч ищет перекрытие над пустотой из-под потолка этажа `to_level`, а не с крыши: иначе
## первой он находит саму крышу, и верные данные не проходят. Плита над проёмом на отметке чердака
## проверку валит; `to_level`, которого нет среди этажей и который не крыша, — ошибка данных.
##
## Сцены интерьера у фикстуры нет: тест собирает её в `user://` — плиты галереи и чердака (у чердака —
## проём над талью). Пол зала — улица фикстуры.

const FIXTURE := "res://tests/fixtures/levels/minimal"
const VOID_ID := "warehouse.hoist"
## Плиты интерьера в осях здания: [имя, мин, макс]. Чердак (4,0) — без проёма тали 6–8 × 2–4.
const SLABS := [
	["gallery", Vector3(0.0, 2.0, 0.0), Vector3(3.0, 2.5, 8.0)],
	["loft_w", Vector3(0.0, 3.5, 0.0), Vector3(6.0, 4.0, 8.0)],
	["loft_e", Vector3(8.0, 3.5, 0.0), Vector3(10.0, 4.0, 8.0)],
	["loft_n", Vector3(6.0, 3.5, 0.0), Vector3(8.0, 4.0, 2.0)],
	["loft_s", Vector3(6.0, 3.5, 4.0), Vector3(8.0, 4.0, 8.0)],
]
## Плита чердака над проёмом тали — перекрытие в пустоте.
const HOIST_LID := ["loft_hoist", Vector3(6.0, 3.5, 2.0), Vector3(8.0, 4.0, 4.0)]
## Отметка чердака: здесь проверка находит лишнее перекрытие.
const LOFT_Y := 4.0

var _w: LevelCheckWorld


func after_each() -> void:
	if _w != null:
		_w.close()
		_w = null


func test_void_under_solid_roof_passes_check_3() -> void:
	await _open("open", SLABS)
	var hoist: Dictionary = _hoist()
	assert_eq(int(hoist["to_level"]), LevelShells.top_index(_building()), "пустота — до верхнего этажа, под крышей")
	assert_false(hoist.has("roof_cap"), "выреза кровли нет")
	var problems := LevelChecks.interior_contract(_w)
	assert_eq(problems.size(), 0, "проверка 3 на верных данных:\n%s" % "\n".join(problems))


func test_slab_over_void_fails_check_3_at_its_height() -> void:
	var slabs := SLABS.duplicate()
	slabs.append(HOIST_LID)
	await _open("lidded", slabs)
	var problems := LevelChecks.interior_contract(_w)
	var lid := "%s: над пустотой первое перекрытие на %.2f" % [VOID_ID, LOFT_Y]
	assert_true(problems.any(func(p: String) -> bool: return p.begins_with(lid)), "плита чердака над талью найдена: %s" % [problems])


func test_unknown_to_level_is_a_data_error() -> void:
	await _open("unknown_level", SLABS)
	var wrong := LevelShells.top_index(_building()) + 2
	_hoist()["to_level"] = wrong
	var problems := LevelChecks.interior_contract(_w)
	var text := "%s: to_level %d" % [VOID_ID, wrong]
	assert_true(problems.any(func(p: String) -> bool: return p.begins_with(text)), "ошибка данных в списке: %s" % [problems])
	assert_push_error(text)


## Фикстура с интерьером из плит `slabs` (сцена `user://…<name>.tscn`), мир поднят.
func _open(name: String, slabs: Array) -> void:
	_w = LevelCheckWorld.load_data("minimal", FIXTURE)
	assert_false(_w.data.is_empty(), "фикстура читается")
	assert_eq(String(_hoist()["id"]), VOID_ID)
	_building()["interior"] = _save_interior(name, slabs)
	# Проверке 3 нужны только коллизии: навмеш не запекается, и `open` ждёт карту навигации зря
	# (её ответ не важен) — за эти кадры физика успевает принять коробки мира.
	await _w.open(self, LevelBuilder.build_world(_w.data, _w.config))


func _building() -> Dictionary:
	return (_w.data["buildings"] as Array)[0]


func _hoist() -> Dictionary:
	return (_building()["voids"] as Array)[0]


## Сцена интерьера склада с плитами `slabs`; путь к ней (своё имя у каждого теста: загруженная
## сцена кэшируется по пути).
func _save_interior(name: String, slabs: Array) -> String:
	var root := Interior.new()
	root.name = "Warehouse"
	root.building_id = "warehouse"
	for slab: Array in slabs:
		LevelGeometry.add_box(root, slab[0], slab[1], slab[2], root)
	var packed := PackedScene.new()
	assert_eq(packed.pack(root), OK, "интерьер упакован")
	root.free()
	var path := TestDirs.path("interior_void_check_%s.tscn" % name)
	assert_eq(ResourceSaver.save(packed, path), OK, "интерьер сохранён")
	return path
