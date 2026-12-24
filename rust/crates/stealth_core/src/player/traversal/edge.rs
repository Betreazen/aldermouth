//! Поиск торца для [`find_ledge`] сверху: у тонкой плиты под кромкой воздух, и луч в грань
//! на заданной высоте её не находит. Здесь торец ищется от верха: колонка сверху вниз находит пол,
//! горизонтальный луч чуть ниже пола — торец. Определение края остаётся одно — [`find_ledge`].
//!
//! Снизу не цепляемся: подъём идёт по свободному столбу от рук ([`rise_is_clear`]) — у забирания, при
//! подтягивании из виса и у спуска в вис ([`hang_feet`]). Хватаемся только за кромку, которую
//! видно: луч от глаз до кромки ничем не перекрыт ([`edge_in_view`]) — у зацепа, забирания,
//! виса, спуска в вис и магнита одинаково.

use glam::{Quat, Vec3};

use super::{
    Aim, Arrival, BodyShape, Ledge, MantleQuery, RayHit, SpatialQuery, TraversalRules, find_ledge,
    hang_position, horizontal, ledge_arrival, lift,
};

/// Край, чей верх — первый пол в колонке `top → bottom`, а торец найден по горизонтали от точки `start`
/// (берутся её x и z) в направлении `toward`: луч на `surface_skin` ниже пола упирается в торец,
/// [`find_ledge`] проверяет над ним этот же верх. Возвращает и попадание в торец.
///
/// `start` — у предыдущей колонки, а не у героя: перила или столб ближе плиты луч торца не перехватят
/// (заслоняют ли они кромку от глаз, решает [`edge_in_view`]).
fn ledge_in_column(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    start: Vec3,
    (top, bottom): (Vec3, Vec3),
    toward: Vec3,
) -> Option<(RayHit, Ledge)> {
    let skin = rules.ledge.surface_skin;
    let floor = world
        .cast_ray(top, bottom)
        .filter(|hit| hit.normal.y >= rules.ledge.floor_min_normal_y)?;
    let y = floor.point.y - skin;
    let from = Vec3::new(start.x, y, start.z);
    let to = Vec3::new(floor.point.x, y, floor.point.z) + toward * skin;
    let face = world.cast_ray(from, to)?;
    let ledge = find_ledge(world, rules, &face, 2.0 * skin)?;
    Some((face, ledge))
}

/// Горизонтальные расстояния колонок от `near` до `far` включительно с шагом не больше `ledge.inset`:
/// плиту, на которую можно встать (она глубже `inset`, иначе [`find_ledge`] её не примет), колонки не
/// пропустят.
fn column_distances(rules: &TraversalRules<'_>, near: f32, far: f32) -> impl Iterator<Item = f32> {
    let step = rules.ledge.inset;
    let inner = ((far - near) / step).ceil().max(0.0) as usize;
    (0..inner)
        .map(move |i| near + step * i as f32)
        .chain((far >= near).then_some(far))
}

/// Край тонкой плиты перед ступнями `feet` по горизонтали `forward` (забирание): колонки на
/// дальности тела и `mantle.forward_reach`, верх — в полосе высот подъёма над ступнями.
pub(super) fn mantle_ledge_from_above(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    feet: Vec3,
    forward: Vec3,
) -> Option<Ledge> {
    let mantle = rules.mantle;
    let skin = rules.ledge.surface_skin;
    let near = rules.body.radius + skin;
    let far = rules.body.radius + mantle.forward_reach;
    column_distances(rules, near, far).find_map(|d| {
        let at = feet + forward * d;
        let column = (
            at + Vec3::Y * (mantle.max_height + skin),
            at + Vec3::Y * mantle.min_height,
        );
        let start = feet + forward * (d - rules.ledge.inset).max(0.0);
        ledge_in_column(world, rules, start, column, forward).map(|(_, ledge)| ledge)
    })
}

/// Подъём на край свободен (с уточнением). Ниже рук за тело отвечает физика: капсула в прыжке
/// сама сталкивается с предметами, и если тело долетело до зацепа, его нижняя часть уже прошла. Руки —
/// над макушкой, поэтому путь проверяется от верха тела (высота `hands_y`):
/// - столб тела (впритирку, на `surface_skin` уже) от рук до верха присевшего тела над кромкой
///   (`mantle.clearance` + рост в приседе: 1,26 м);
/// - перенос присевшего тела над кромкой до места, где оно встаёт ([`find_ledge`] уже проверил само
///   это место).
///
/// Из-под плиты на неё не поднимаются; карниз выше столба не мешает.
pub(super) fn rise_is_clear(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    feet: Vec3,
    hands_y: f32,
    ledge: &Ledge,
) -> bool {
    if ledge.edge.y <= feet.y {
        return true;
    }
    let radius = rules.body.radius - rules.ledge.surface_skin;
    let peak = ledge.edge.y + rules.mantle.clearance;
    let top = peak + rules.crouch_height;
    // Обычно столб — от рук до `top`: в прыжке руки ниже кромки, в висе — на `hang_drop − рост` ниже
    // неё (0,1 м). У низкого края руки выше `top − 2r`, и проверяется полоса `[top − 2r, top]` над
    // кромкой: капсула не ниже двух радиусов (иначе движок сузит её), её низ уходит в тело — строже,
    // чем нужно, но тело там и так стоит.
    let bottom = hands_y.min(top - 2.0 * radius);
    let column = BodyShape {
        radius,
        height: top - bottom,
    };
    world.body_fits(Vec3::new(feet.x, bottom, feet.z), column)
        && over_edge_is_clear(world, rules, Vec3::new(feet.x, peak, feet.z), ledge)
}

/// Путь присевшего тела от вершины подъёма `peak` к ступням на уступе — как у [`super::mantle_point`],
/// вперёд с опусканием на запас, ступни на `surface_skin` выше пути (как у [`lift`]). Точки не реже
/// радиуса тела: предмет поперёк пути не проскочит.
fn over_edge_is_clear(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    peak: Vec3,
    ledge: &Ledge,
) -> bool {
    let crouched = BodyShape {
        radius: rules.body.radius - rules.ledge.surface_skin,
        height: rules.crouch_height,
    };
    let to = ledge.top_feet;
    let steps = (horizontal(to - peak).length() / rules.body.radius).ceil() as usize;
    (1..steps).all(|i| {
        let at = peak.lerp(to, i as f32 / steps as f32);
        world.body_fits(lift(at, rules.ledge), crouched)
    })
}

/// Доли дальней границы отступа виса, которые пробуются по порядку: годность виса с отступом не
/// обязана расти — у стены тело задевает вывеску, у дальней границы перила, — поэтому дальняя граница
/// не единственная проба. Это параметр поиска, а не число правила игры, поэтому не в настройках.
const HANG_GAP_PROBES: [f32; 4] = [0.25, 0.5, 0.75, 1.0];

/// Какой вис нужен.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HangNeed {
    /// Только вис, из которого можно подняться: спуск сверху — без возврата это ловушка.
    Climb,
    /// Зацеп рывком: вис с подъёмом, если такой есть (отступ обходит выступ у рук), иначе любой вис,
    /// где тело помещается. Подтягивание проверяется отдельно ([`super::hang_climb_is_clear`]).
    PreferClimb,
}

/// Ступни в висе на уступе `ledge` (уточнение): у стены ([`hang_position`]) или дальше от
/// стены — пока руки достают кромку (тело не дальше `mantle.forward_reach` от стены, как у
/// забирания). Вис годен, если тело в нём помещается; вис с подъёмом — если ещё и подъём из него
/// свободен ([`rise_is_clear`]). Что выбрать, задаёт `need`.
///
/// Один проход по отступам: у стены, затем [`HANG_GAP_PROBES`]. Место тела проверяется в каждой
/// пробе один раз, подъём — только там, где тело помещается. Первая проба с подъёмом сразу уточняется
/// делением пополам между ней и прошлой пробой с точностью `surface_skin`; если такой нет, так же
/// уточняется первая проба, где тело помещается. Найденный вис всегда годен; узкую годную полосу
/// между двумя пробами (уже их шага) поиск может пропустить.
pub(super) fn hang_feet(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    ledge: &Ledge,
    need: HangNeed,
) -> Option<Vec3> {
    let skin = rules.ledge.surface_skin;
    let base = hang_position(rules, ledge);
    let at = |gap: f32| base + ledge.wall_normal * gap;
    let fits = |gap: f32| world.body_fits(at(gap), rules.body);
    let climbs = |gap: f32| {
        let feet = at(gap);
        rise_is_clear(world, rules, feet, feet.y + rules.body.height, ledge)
    };
    let reach = rules.mantle.forward_reach - skin;
    let gaps = std::iter::once(0.0).chain(HANG_GAP_PROBES.iter().map(|share| share * reach));
    // Прошлая проба (`None` у стены) и первая проба, где тело помещается, — с прошлой перед ней.
    let mut before: Option<f32> = None;
    let mut first_fit: Option<(Option<f32>, f32)> = None;
    for gap in gaps {
        if fits(gap) {
            if climbs(gap) {
                return Some(at(refine(before, gap, skin, |g| fits(g) && climbs(g))));
            }
            first_fit.get_or_insert((before, gap));
        }
        before = Some(gap);
    }
    match need {
        HangNeed::Climb => None,
        HangNeed::PreferClimb => first_fit.map(|(near, far)| at(refine(near, far, skin, fits))),
    }
}

/// Отступ виса между негодной пробой `near` и годной `far` с точностью `skin`: у дальней границы
/// условие `holds` держится, поэтому ответ всегда годен. Без `near` (годна проба у стены) — `far`.
fn refine(near: Option<f32>, far: f32, skin: f32, holds: impl Fn(f32) -> bool) -> f32 {
    let Some(mut near) = near else {
        return far;
    };
    let mut far = far;
    while far - near > skin {
        let mid = 0.5 * (near + far);
        if holds(mid) {
            far = mid;
        } else {
            near = mid;
        }
    }
    far
}

/// Кромку видно: луч от глаз `eye` к точке чуть выше и снаружи кромки ничем не перекрыт. Куда
/// смотрит камера, не важно; карниз над кромкой луч не задевает. Глаза — в момент зацепа, с прыжком и
/// приседом. Так рывок и магнит не тянут сквозь плиту.
pub(super) fn edge_in_view(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    eye: Vec3,
    ledge: &Ledge,
) -> bool {
    let skin = rules.ledge.surface_skin;
    let above = ledge.edge + ledge.wall_normal * skin + Vec3::Y * skin;
    world.cast_ray(eye, above).is_none()
}

/// Забирание видит кромку из глаз в момент зацепа или по ходу подъёма — из глаз на его вершине
/// (ступни над кромкой на `mantle.clearance`), если путь глаз туда свободен. Подоконник или вывеска
/// чуть ниже кромки заслоняют её с вершины прыжка снизу, но не сверху.
pub(super) fn mantle_sees_edge(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    query: &MantleQuery,
    ledge: &Ledge,
) -> bool {
    if edge_in_view(world, rules, query.eye, ledge) {
        return true;
    }
    let peak = (ledge.top_feet.y + rules.mantle.clearance).max(query.feet.y);
    let peak_eye = query.eye + Vec3::Y * (peak - query.feet.y);
    world.cast_ray(query.eye, peak_eye).is_none() && edge_in_view(world, rules, peak_eye, ledge)
}

/// Магнит у тонкой плиты: лучи `ledge_magnet_angles_deg` могут пройти под плитой, не задев
/// торец. Колонки сверху вниз — между лучом прицела и нижним лучом магнита, в том же клине, — до
/// ближайшего из попаданий двух лучей. Берётся ближайший край.
///
/// Цена — до `blink.max_range / ledge.inset` лучей вниз (при 12 и 0,45 — 27) и по два луча на найденный
/// пол; только когда прицел ушёл в воздух и лучи магнита края не нашли.
pub(super) fn magnet_from_above(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    aim: &Aim,
    right: Vec3,
) -> Option<Arrival> {
    let max_angle = rules
        .blink
        .ledge_magnet_angles_deg
        .iter()
        .copied()
        .fold(0.0_f32, f32::max);
    let lowest = Quat::from_axis_angle(right, -max_angle.to_radians()) * aim.dir;
    let flat = horizontal(aim.dir).try_normalize()?;
    let (aim_slope, aim_span) = ray_profile(world, rules, aim.eye, aim.dir, flat)?;
    let (low_slope, low_span) = ray_profile(world, rules, aim.eye, lowest, flat)?;
    let span = aim_span.min(low_span);
    column_distances(rules, rules.ledge.inset, span).find_map(|d| {
        let at = aim.eye + flat * d;
        let column = (
            at + Vec3::Y * (d * aim_slope),
            at + Vec3::Y * (d * low_slope),
        );
        let start = aim.eye + flat * (d - rules.ledge.inset);
        let (face, ledge) = ledge_in_column(world, rules, start, column, flat)?;
        if !edge_in_view(world, rules, aim.eye, &ledge) {
            return None;
        }
        ledge_arrival(world, rules, aim, &face, ledge)
    })
}

/// Луч от `eye` в направлении `dir` в вертикальной плоскости прицела `flat`: подъём на метр по
/// горизонтали и горизонтальная длина до попадания (или до `blink.max_range`). `None` — луч не
/// уходит вперёд по `flat`.
fn ray_profile(
    world: &impl SpatialQuery,
    rules: &TraversalRules<'_>,
    eye: Vec3,
    dir: Vec3,
    flat: Vec3,
) -> Option<(f32, f32)> {
    let ahead = horizontal(dir).dot(flat);
    if ahead <= f32::EPSILON {
        return None;
    }
    let end = eye + dir * rules.blink.max_range;
    let reach = world.cast_ray(eye, end).map_or(end, |hit| hit.point);
    Some((dir.y / ahead, horizontal(reach - eye).dot(flat)))
}
