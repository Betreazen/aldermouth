extends Level
## Переходник прежнего уровня: на этот путь ссылаются замороженная гавань (`harbor_district.tscn`, до
## Б11) и стенд эталона М1 (`tests/support/stealth_stand.tscn`). Их навмеш запекается при старте, как
## раньше; общий уровень — `features/level/level.gd`.

@onready var _navigation: NavigationRegion3D = %Navigation


func prepare(config: GameConfig) -> bool:
	_navigation.bake_navigation_mesh(false)
	return super(config)
