extends GutTest
## Проверка, что GUT запускается и расширение stealth_godot загружено.


func test_gut_runs() -> void:
	assert_true(true, "GUT работает")


func test_extension_classes_available() -> void:
	assert_true(ClassDB.class_exists(&"GameConfig"), "класс GameConfig из расширения доступен")
