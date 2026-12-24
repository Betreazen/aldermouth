extends GutTest
## цель (`noble`) отличается от охраны силуэтом — у неё нет капюшона, голова открыта. Признак
## «капюшон» задаёт архетип в данных (`guards.toml [archetypes.<имя>] hood`), охранник передаёт его
## визуалу при связи с настройками. Здесь — данные и собранные охранники полигона.

const TUNING_DIR := "res://data/tuning"
## Цель на террасе (`noble`) и пост во дворе (`guard`) из `placement.toml` полигона.
const TARGET := "overseer"
const POST := "yard_post"
## Мундиры архетипов: их цвет — множитель текстуры костюма (`GuardVisual.apply_coat`).
const NOBLE_COAT := "res://materials/noble_coat.tres"
const GUARD_COAT := "res://materials/guard_coat.tres"

var session: MissionSession


func after_each() -> void:
	session = null
	await SceneHelpers.teardown(get_tree())


func test_noble_has_no_hood_and_guard_has_one() -> void:
	var config := GameConfig.load_from(TUNING_DIR)
	assert_not_null(config, "настройки загружаются")
	if config == null:
		return
	assert_eq(config.value("guards.archetypes.noble.hood"), false, "у цели (noble) капюшона нет")
	assert_eq(config.value("guards.archetypes.guard.hood"), true, "у охраны (guard) капюшон есть")


func test_polygon_target_shows_head_and_guard_keeps_hood() -> void:
	session = await MechanicsRig.boot(get_tree())
	var target := MechanicsRig.guard(session, TARGET)
	var post := MechanicsRig.guard(session, POST)
	assert_eq(target.archetype, &"noble", "цель полигона — noble")
	assert_eq(post.archetype, &"guard", "пост двора — guard")
	assert_false(_hood(target).visible, "у собранной цели капюшон скрыт")
	assert_true(_hood(post).visible, "у собранного охранника капюшон на месте")


## Снятый капюшон открывает причёску; повторные вызовы её не множат, возврат капюшона прячет.
func test_set_hood_toggles_hair_without_duplicates() -> void:
	session = await MechanicsRig.boot(get_tree())
	var visual := _visual(MechanicsRig.guard(session, TARGET))
	var parts := _head_parts(visual).size()
	var open_head := _visible_count(_head_parts(visual))
	visual.set_hood(false)
	assert_eq(_head_parts(visual).size(), parts, "повторное снятие капюшона не создаёт вторую причёску")
	visual.set_hood(true)
	assert_true(visual.hood.visible, "капюшон вернулся")
	assert_lt(_visible_count(_head_parts(visual)), open_head, "под капюшоном причёска скрыта")
	visual.set_hood(false)
	assert_eq(_visible_count(_head_parts(visual)), open_head, "причёска снова видна")


## Мундир цели светлее и насыщеннее мундира охраны, а не только другого оттенка.
func test_noble_coat_is_lighter_and_more_saturated_than_guard() -> void:
	var noble := (load(NOBLE_COAT) as BaseMaterial3D).albedo_color
	var guard := (load(GUARD_COAT) as BaseMaterial3D).albedo_color
	assert_gt(noble.get_luminance(), guard.get_luminance(), "мундир цели светлее")
	assert_gt(noble.s, guard.s, "мундир цели насыщеннее")


static func _visual(guard: Guard) -> GuardVisual:
	return guard.get_node(^"%Visual") as GuardVisual


static func _hood(guard: Guard) -> MeshInstance3D:
	return _visual(guard).hood


## Меши головы и причёски (`head_part`) на скелете костюма.
static func _head_parts(visual: GuardVisual) -> Array[MeshInstance3D]:
	var out: Array[MeshInstance3D] = []
	for child in visual.skeleton.get_children():
		if child is MeshInstance3D and child.has_meta(&"head_part"):
			out.append(child as MeshInstance3D)
	return out


static func _visible_count(meshes: Array[MeshInstance3D]) -> int:
	return meshes.filter(func(m: MeshInstance3D) -> bool: return m.visible).size()
