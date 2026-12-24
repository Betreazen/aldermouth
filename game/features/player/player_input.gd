class_name PlayerInput
extends RefCounted
## Снимок ввода игрока за один физический кадр.
##
## Состояния и способности читают этот снимок, а не Input напрямую: так их легко кормить
## записанным или синтетическим вводом в тестах.

## Движение: x — вправо, y — назад (как Input.get_vector).
var move: Vector2 = Vector2.ZERO
## Рывок зажат.
var run: bool = false
## Медленный шаг зажат (важнее рывка).
var slow: bool = false
var crouch: bool = false
var jump_pressed: bool = false
var jump_held: bool = false
## Вперёд нажато именно на этом кадре (а не удерживается).
var forward_pressed: bool = false
## Выглядывание: −1 влево, +1 вправо.
var lean: float = 0.0
var blink_held: bool = false
## F на этом кадре: взаимодействие с объектом в фокусе (`InteractionService`), не устранение.
var interact_pressed: bool = false
## ЛКМ на этом кадре: убить при подсказке устранения. Живой ввод сюда кладёт не `sample`, а
## `Player` по событиям, дошедшим до игры: клик по интерфейсу, клик возврата мыши и ввод в
## кадре выхода из паузы устранением не считаются.
var attack_pressed: bool = false
## V на этом кадре: оглушить при подсказке устранения. Живой ввод — как у `attack_pressed`.
var knockout_pressed: bool = false


static func sample() -> PlayerInput:
	var input := PlayerInput.new()
	input.move = Input.get_vector(
		InputActions.MOVE_LEFT, InputActions.MOVE_RIGHT, InputActions.MOVE_FORWARD, InputActions.MOVE_BACK
	)
	input.run = Input.is_action_pressed(InputActions.RUN)
	input.slow = Input.is_action_pressed(InputActions.SLOW_WALK)
	input.crouch = Input.is_action_pressed(InputActions.CROUCH)
	input.jump_pressed = Input.is_action_just_pressed(InputActions.JUMP)
	input.jump_held = Input.is_action_pressed(InputActions.JUMP)
	input.forward_pressed = Input.is_action_just_pressed(InputActions.MOVE_FORWARD)
	input.lean = Input.get_axis(InputActions.LEAN_LEFT, InputActions.LEAN_RIGHT)
	input.blink_held = Input.is_action_pressed(InputActions.BLINK)
	input.interact_pressed = Input.is_action_just_pressed(InputActions.INTERACT)
	return input


## Ввод «ничего не нажато»: для отключённого управления и для тестов.
static func idle() -> PlayerInput:
	return PlayerInput.new()
