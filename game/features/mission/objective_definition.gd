class_name ObjectiveDefinition
extends Resource
## Одна задача миссии.

enum Kind {
	## Устранить всех персонажей, помеченных как цель миссии.
	ELIMINATE_TARGETS,
	## Добраться до зоны эвакуации.
	REACH_EXTRACTION,
}

@export var kind: Kind = Kind.ELIMINATE_TARGETS
## Ключ локализации текста задачи.
@export var title_key: StringName = &""
