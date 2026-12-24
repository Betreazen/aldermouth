class_name LevelMetrics
extends RefCounted
## Все метрики уровня по данным, собранному миру в своём `World3D` и его карте
## навигации: записи М1–М24 по порядку с коридорами `metrics.toml`. М11 и М12 — «не считается».
## С регионом (`MetricsRegion`) — метрики его части по правилам `MetricsRegion.RULES`.


static func compute(full_data: Dictionary, config: GameConfig, world: Node3D, map: RID, navmesh: NavigationMesh, region: MetricsRegion = null) -> Array[Dictionary]:
	if region == null:
		region = MetricsRegion.whole_level()
	var data := region.scope(full_data)
	var entries: Array[Dictionary] = []
	var polys := MetricsNavmesh.polygons(navmesh, region)
	entries.append_array([
		MetricsNavmesh.m1(polys), MetricsNavmesh.m2(polys, data),
		MetricsNavmesh.m14(polys, data), MetricsNavmesh.m15(polys, data),
		MetricsData.m5(data, region), MetricsData.m6(data, region), MetricsData.m7(data, region), MetricsData.m13(data),
		MetricsData.m16(data), MetricsData.m17(data), MetricsData.m18(data, config), MetricsData.m23(data, config),
	])
	var surface := MetricsSurface.new(world, map, data, config, region)
	surface.scan()
	entries.append_array([surface.m3(), surface.m4(), surface.m8()])
	var roofs := MetricsRoofs.new(surface, world, data, config)
	entries.append_array([roofs.m9(), roofs.m10()])
	entries.append_array([surface.m21(), surface.m22(), surface.m24()])
	var isovists := MetricsIsovists.new(surface, world, data, config)
	isovists.cast()
	entries.append_array([isovists.m19(), isovists.m20()])
	entries.append_array(MetricsReport.not_computed())
	return MetricsRegion.with_rules(MetricsReport.with_corridors(entries, data["metrics"]), region)
