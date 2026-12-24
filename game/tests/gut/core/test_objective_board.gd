extends GutTest
## Табло задач директора миссии (М17): какая задача видна в HUD и горит ли маяк при нескольких
## открытых целях. Цели — как в `mission.toml`: по порядку файла.

const OBJECTIVES := [
	{"id": "steal_ledger", "title": "HUD_A", "kind": "eliminate"},
	{"id": "extract", "title": "HUD_B", "kind": "reach", "area": "extraction"},
	{"id": "boat", "title": "HUD_C", "kind": "reach", "area": "extraction"},
]


func test_first_open_objective_in_file_order_is_shown() -> void:
	var board := ObjectiveBoard.new(OBJECTIVES)
	assert_eq(board.current(), "", "до старта задачи нет")
	assert_true(board.apply("extract", WorldHost.OBJECTIVE_ACTIVE), "первая открытая — показ сменился")
	assert_true(board.apply("steal_ledger", WorldHost.OBJECTIVE_ACTIVE), "выше по файлу — показ сменился")
	assert_eq(board.current(), "steal_ledger")
	assert_eq(board.title(board.current()), &"HUD_A")
	assert_true(board.apply("steal_ledger", WorldHost.OBJECTIVE_DONE), "выполнена показанная")
	assert_eq(board.current(), "extract", "после выполнения одной видна другая открытая")
	assert_false(board.apply("boat", WorldHost.OBJECTIVE_ACTIVE), "ниже по файлу — показ прежний")
	assert_true(board.apply("extract", WorldHost.OBJECTIVE_DONE))
	assert_eq(board.current(), "boat")
	assert_true(board.apply("boat", WorldHost.OBJECTIVE_DONE))
	assert_eq(board.current(), "", "все выполнены — задачи нет")


func test_beacon_burns_while_any_reach_objective_is_open() -> void:
	var board := ObjectiveBoard.new(OBJECTIVES)
	board.apply("steal_ledger", WorldHost.OBJECTIVE_ACTIVE)
	assert_false(board.reach_open(), "открыта только цель-устранение")
	board.apply("extract", WorldHost.OBJECTIVE_ACTIVE)
	board.apply("boat", WorldHost.OBJECTIVE_ACTIVE)
	board.apply("extract", WorldHost.OBJECTIVE_DONE)
	assert_true(board.reach_open(), "вторая цель «дойти» ещё открыта")
	board.apply("boat", WorldHost.OBJECTIVE_DONE)
	assert_false(board.reach_open())


## Цель «дойти» до своей области испытания маяк зоны эвакуации не зажигает.
func test_reach_to_challenge_area_does_not_light_extraction_beacon() -> void:
	var board := ObjectiveBoard.new([{"id": "roof", "title": "HUD_D", "kind": "reach", "area": "house_roof"}])
	board.apply("roof", WorldHost.OBJECTIVE_ACTIVE)
	assert_eq(board.current(), "roof", "задача видна")
	assert_false(board.reach_open(), "маяк эвакуации не горит")
