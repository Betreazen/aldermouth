class_name InputActions
extends RefCounted
## Имена действий ввода. Сами клавиши назначаются в настройках проекта (InputMap) и могут переназначаться.

const MOVE_FORWARD := &"move_forward"
const MOVE_BACK := &"move_back"
const MOVE_LEFT := &"move_left"
const MOVE_RIGHT := &"move_right"
const JUMP := &"jump"
const RUN := &"run"
## Медленный шаг (зажать): 2 м/с вместо обычного хода 4 м/с.
const SLOW_WALK := &"slow_walk"
const CROUCH := &"crouch"
const LEAN_LEFT := &"lean_left"
const LEAN_RIGHT := &"lean_right"
const BLINK := &"blink"
## Взаимодействие (F): дверь, позже предмет и тело. Устранение на F не бывает.
const INTERACT := &"interact"
## Удар и убийство при подсказке устранения (ЛКМ). Пока боя нет, вне подсказки ничего не делает.
const ATTACK := &"attack"
## Оглушить при подсказке устранения (V).
const KNOCKOUT := &"knockout"
const TOGGLE_DEBUG := &"toggle_debug"
## Перечитать настройки из TOML (F6), только в отладочной сборке. F5/F9 — под быстрое
## сохранение и загрузку.
const DEBUG_RELOAD_TUNING := &"debug_reload_tuning"
const RESTART_MISSION := &"restart_mission"
## Пауза поверх миссии и продолжение (Esc).
const PAUSE := &"pause_menu"
const RELEASE_MOUSE := &"ui_cancel"
