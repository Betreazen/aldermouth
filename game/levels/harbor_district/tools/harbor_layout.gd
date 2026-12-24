extends RefCounted
## Раскладка зданий «Солёной гавани» для генераторов уровня и вариантов оформления.
##
## Коробка здания (коллизия) строится генератором уровня. Варианты оформления одевают те же
## габариты: `sides` — какие грани видны и получают фасад, `kind` — жилой дом или склад, `roof` —
## плоская кровля (по ней ходят маршруты) или видимая скатная (задники, куда маршруты не ведут).
## Стороны: east = +X, west = −X, south = +Z, north = −Z.

## Группа коробок, которые вариант оформления может скрыть и заменить своей оболочкой.
const REPLACEABLE_GROUP := &"art_replaceable"
const FLOOR_HEIGHT := 3.0

const BUILDINGS: Array[Dictionary] = [
	{"name": "CanalHouses1", "low": Vector3(-49, 0, 14), "high": Vector3(-35, 9, 36), "material": &"brick",
		"kind": &"house", "sides": ["east"], "roof": &"gable", "doors": 3},
	{"name": "CanalHouses2", "low": Vector3(-49, 0, -10), "high": Vector3(-35, 12, 14), "material": &"plaster",
		"kind": &"house", "sides": ["east"], "roof": &"gable", "doors": 4},
	{"name": "CanalHouses3", "low": Vector3(-49, 0, -42), "high": Vector3(-35, 9, -10), "material": &"patch",
		"kind": &"house", "sides": ["east"], "roof": &"gable", "doors": 4},
	{"name": "CanalHouses4", "low": Vector3(-49, 0, -63), "high": Vector3(-35, 12, -42), "material": &"brick",
		"kind": &"house", "sides": ["east"], "roof": &"gable", "doors": 0},
	{"name": "EastWarehouses", "low": Vector3(31, 0, -63), "high": Vector3(41, 12, 30), "material": &"brick",
		"kind": &"warehouse", "sides": ["west"], "roof": &"sawtooth", "doors": 5},
	{"name": "ChandlerShop", "low": Vector3(-22, 0, 16), "high": Vector3(-8, 6, 30), "material": &"brick",
		"kind": &"house", "sides": ["east", "south", "west", "north"], "roof": &"flat", "doors": 3},
	{"name": "Tenement", "low": Vector3(-22, 0, -4), "high": Vector3(-8, 9, 12), "material": &"plaster",
		"kind": &"house", "sides": ["east", "south", "west", "north"], "roof": &"flat", "doors": 3},
	{"name": "Tavern", "low": Vector3(-22, 0, -14), "high": Vector3(-8, 6, -8), "material": &"patch", "lit": 0.6,
		"kind": &"house", "sides": ["east", "south", "west", "north"], "roof": &"flat", "doors": 2},
	{"name": "FishWarehouse", "low": Vector3(8, 0, 16), "high": Vector3(26, 6, 30), "material": &"brick",
		"kind": &"warehouse", "sides": ["east", "south", "west", "north"], "roof": &"flat", "doors": 3},
	{"name": "BondedWarehouse", "low": Vector3(8, 0, -17), "high": Vector3(26, 9, 8), "material": &"brick",
		"kind": &"warehouse", "sides": ["east", "south", "west", "north"], "roof": &"flat", "doors": 4},
	{"name": "Mansion", "low": Vector3(-13, 4.5, -60), "high": Vector3(13, 10.5, -48), "material": &"plaster", "lit": 0.75,
		"kind": &"house", "sides": ["south", "west", "east"], "roof": &"flat", "doors": 0},
	{"name": "CarriageHouse", "low": Vector3(16, 0, -60), "high": Vector3(25, 6, -48), "material": &"brick",
		"kind": &"warehouse", "sides": ["south", "west"], "roof": &"flat", "doors": 2},
]


## Наружная нормаль стороны.
static func side_normal(side: String) -> Vector3:
	match side:
		"east":
			return Vector3.RIGHT
		"west":
			return Vector3.LEFT
		"south":
			return Vector3.BACK
		_:
			return Vector3.FORWARD


## Грань здания: [левый нижний угол (если смотреть снаружи), направление «вправо», длина].
static func side_frame(building: Dictionary, side: String) -> Array:
	var low: Vector3 = building["low"]
	var high: Vector3 = building["high"]
	var normal := side_normal(side)
	var right := Vector3.UP.cross(normal)
	var center := (low + high) * 0.5
	var half := (high - low) * 0.5
	var face_center := center + Vector3(normal.x * half.x, 0, normal.z * half.z)
	var length := absf(right.x) * (high.x - low.x) + absf(right.z) * (high.z - low.z)
	var start := face_center - right * (length * 0.5)
	start.y = low.y
	return [start, right, length]
