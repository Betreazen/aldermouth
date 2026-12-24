class_name ChallengeRig
extends RefCounted
## Помощники тестов испытаний: запуск через `SceneFlow`, ожидание итога, сценарии стенда.
## Игрок переносится и нажимает, как в тестах механик (`MechanicsRig`).

const POLYGON := "test_polygon"
const I1 := "i1_patrol_back"
const I3 := "i3_roofs"
const PATROL := "street_patrol"
## Кадров после загрузки до сценария: мир успевает сделать несколько тактов.
const SETTLE_FRAMES := 5
## Подход со спины: на этом расстоянии — устранение, на `TOO_FAR` — отказ «далеко» (дальность выбора
## 2,4 м; намеченная жертва — ближе двух дальностей).
const BEHIND := 1.2
const TOO_FAR := 3.6
## Кадров на окно буфера нажатия (0,2 с) с запасом: отказ приходит, когда буфер истёк.
const BUFFER_FRAMES := 20
## Потолок ожидания итога, с мира.
const RESULT_WAIT := 5.0


## Испытание `challenge` полигона через `SceneFlow`; после старта — `SETTLE_FRAMES` кадров.
static func start(tree: SceneTree, app: App, challenge: String) -> bool:
	app.flow.start_challenge(POLYGON, challenge)
	await SceneHelpers.wait_loaded(app)
	if app.flow.state != SceneFlow.State.MISSION:
		return false
	await SceneHelpers.frames(tree, SETTLE_FRAMES)
	return true


## Итог испытания из директора; пусто — не пришёл за `world_seconds` мира.
static func wait_result(tree: SceneTree, session: MissionSession, world_seconds: float = RESULT_WAIT) -> Dictionary:
	var director := session.mission()
	await MechanicsRig.wait_world_until(tree, session,
		func() -> bool: return not director.challenge_result().is_empty(), world_seconds)
	return director.challenge_result()


## И1: нажатие «далеко» за спиной патрульного, потом подход и устранение. Итог испытания. Подход
## вынесен в оснастку, как в `MechanicsRig` (`stand_behind` каждый кадр): тест проверяет правила
## испытания (отказ, счёт, итог), а не путь к патрульному.
static func run_i1_with_wasted_press(tree: SceneTree, app: App) -> Dictionary:
	if not await start(tree, app, I1):
		return {}
	var session := app.flow.session
	var patrol := MechanicsRig.guard(session, PATROL)
	var calls: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.attack_pressed = calls[0] == 0
		calls[0] += 1
	)
	for i in BUFFER_FRAMES:
		MechanicsRig.stand_behind(session, patrol, TOO_FAR)
		await tree.physics_frame
	calls[0] = 0
	for i in SETTLE_FRAMES:
		MechanicsRig.stand_behind(session, patrol, BEHIND)
		await tree.physics_frame
	MechanicsRig.drive(session, Callable())
	return await wait_result(tree, session)


## Одно нажатие телепорта: прицел на кадр, рывок — по отпусканию.
static func press_blink(session: MissionSession) -> void:
	var frame: Array[int] = [0]
	MechanicsRig.drive(session, func(input: PlayerInput) -> void:
		input.blink_held = frame[0] == 0
		frame[0] += 1
	)


## Прицел игрока в точку: рысканье телу, тангаж голове.
static func aim_at(player: Player, target: Vector3) -> void:
	var direction := (target - player.camera.eye_position()).normalized()
	player.rotation.y = atan2(-direction.x, -direction.z)
	player.camera.set_pitch_deg(rad_to_deg(asin(direction.y)))


## Данные испытания `id` из данных уровня сессии.
static func data(session: MissionSession, id: String) -> Dictionary:
	return MissionSession.find_challenge(session.level.data(), id)


## Временный каталог записей под `user://` для одного теста.
static func temp_track_dir(tag: String) -> String:
	return TestDirs.path("track_%s_%d/" % [tag, Time.get_ticks_usec()])


## Убирает каталог записей теста с файлами.
static func remove_dir(path: String) -> void:
	if not DirAccess.dir_exists_absolute(path):
		return
	for file in DirAccess.get_files_at(path):
		DirAccess.remove_absolute(path.path_join(file))
	DirAccess.remove_absolute(path)
