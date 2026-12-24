class_name BlinkAbility
extends PlayerAbility
## Телепорт. Прицел, перезарядку и рывок решает мир ядра (`WorldHost.report_player_pose`):
## куда попадёт игрок (встанет, повиснет, упадёт), считает ядро. Узел только показывает метку места
## прибытия. Перезарядку HUD читает из снимка мира (`WorldHost.hud_snapshot`).

@export var marker: BlinkMarker


func ability_id() -> int:
	return WorldHost.ABILITY_BLINK


## Итог кадра игрока: метка прицела.
func show_report(report: PlayerReportView) -> void:
	if report.marker_visible:
		marker.show_at(report.marker, report.marker_outcome)
	else:
		marker.hide_marker()
