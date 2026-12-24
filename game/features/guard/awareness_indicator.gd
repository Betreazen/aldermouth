class_name AwarenessIndicator
extends Label3D
## Значок над головой охранника: «?» — насторожился или ищет, «!» — тревога.
## Прозрачность «?» растёт вместе с подозрением.

@export var suspicious_color: Color = Color.WHITE
@export var alerted_color: Color = Color.WHITE
@export var searching_color: Color = Color.WHITE
@export var suspicious_glyph: String = "?"
@export var alerted_glyph: String = "!"


func show_awareness(state: int, suspicion: float) -> void:
	match state:
		WorldHost.AWARENESS_SUSPICIOUS:
			_show(suspicious_glyph, suspicious_color, suspicion)
		WorldHost.AWARENESS_ALERTED:
			_show(alerted_glyph, alerted_color, 1.0)
		WorldHost.AWARENESS_SEARCHING:
			_show(suspicious_glyph, searching_color, 1.0)
		_:
			visible = false


func _show(glyph: String, color: Color, strength: float) -> void:
	visible = true
	text = glyph
	modulate = Color(color, clampf(strength, 0.0, 1.0) * color.a)
