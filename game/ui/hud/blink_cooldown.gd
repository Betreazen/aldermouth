class_name BlinkCooldownBar
extends ProgressBar
## Перезарядка телепорта: доля из снимка мира (`WorldHost.hud_snapshot`), 1 — только что
## использован, 0 — готов.

## Поле снимка (`stealth_godot`, `world_host/hud.rs`).
const SNAPSHOT_KEY := "blink_cooldown"


func _ready() -> void:
	value = 0.0


func show_snapshot(snapshot: Dictionary) -> void:
	value = float(snapshot.get(SNAPSHOT_KEY, 0.0))
