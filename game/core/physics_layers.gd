class_name PhysicsLayers
extends RefCounted
## Слои физики 3D — одна таблица на весь проект («Слои физики»).
##
## Биты повторяют `[layer_names]` в `project.godot`; тест `tests/gut/core/test_physics_layers.gd`
## сверяет их по именам. Сцены `.tscn` хранят маски числами (формат Godot) — тот же тест сверяет
## эти числа с именованными масками ниже.

## Слой 1 «world»: геометрия уровня — стены, пол, крыши.
const WORLD := 1 << 0
## Слой 2 «player»: тело игрока.
const PLAYER := 1 << 1
## Слой 3 «actors»: охрана и другие живые персонажи.
const ACTORS := 1 << 2
## Слой 4 «bodies»: тела, которые можно нести. Пока ни один узел его не занимает.
const BODIES := 1 << 3
## Слой 5 «triggers»: зоны-датчики (зона выхода).
const TRIGGERS := 1 << 4

## Что считается геометрией для лучей телепорта и поиска уступов (`Main.traversal_geometry_mask`).
const TRAVERSAL_GEOMETRY := WORLD
## Что мешает телу встать в точке прибытия: геометрия и персонажи (`Main.traversal_body_mask`).
const TRAVERSAL_BODY := WORLD | ACTORS
## Что заслоняет взгляд охраны (`WorldHost.vision_mask`).
const VISION := WORLD
## Что глушит шум по пути к уху (`WorldHost.hearing_mask`).
const HEARING := WORLD
