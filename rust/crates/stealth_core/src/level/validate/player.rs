//! Правила игрока из настроек: проверка данных уровня и настроек вместе. Числа — только
//! из `GameTuning`.

use super::{at, building_file};
use crate::config::{GameTuning, Validator};
use crate::level::schema::{BuildingFile, EntranceKind, RawLevel};
use crate::traversal::{BodyShape, TraversalRules};

pub(super) fn check(raw: &RawLevel, tuning: &GameTuning, v: &mut Validator) {
    let [min_width, min_height] = minimum_opening(tuning);
    for b in &raw.buildings {
        let file = building_file(&b.id);
        for (i, e) in b.entrances.iter().enumerate() {
            if !matches!(e.kind, EntranceKind::Window | EntranceKind::Crawl) {
                continue;
            }
            let [w, h] = e.size;
            if w < min_width || h < min_height {
                v.scope(&at(&file, "entrances", i, &e.id)).fail(
                    "size",
                    format!(
                        "проём {w:.2} × {h:.2} меньше наименьшего проёма тела {min_width:.2} × \
                         {min_height:.2}"
                    ),
                );
            }
        }
        windows(b, &file, tuning, v);
    }
}

/// Окна-входы здания: стена не тоньше ниши окна, подоконник над полом комнаты
/// `leads_to` — в коридоре `[window_sill_min_height, window_sill_max_height]`. Нет такой комнаты —
/// пропуск: о ней сообщает проверка ссылок. Допуск коридора — `abilities.ledge.surface_skin`.
fn windows(b: &BuildingFile, file: &str, tuning: &GameTuning, v: &mut Validator) {
    let openings = &tuning.player.openings;
    let skin = tuning.abilities.ledge.surface_skin;
    let mut list = b
        .entrances
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind == EntranceKind::Window)
        .peekable();
    let Some(&(_, first)) = list.peek() else {
        return;
    };
    let niche = openings.window_niche_min_depth;
    let wall = b.shell.wall_thickness;
    if wall < niche {
        v.scope(file).fail(
            "shell.wall_thickness",
            format!(
                "стена {wall} тоньше ниши окна-входа {niche} (player.openings.\
                 window_niche_min_depth; окно «{}»)",
                first.id
            ),
        );
    }
    let (low, high) = (
        openings.window_sill_min_height,
        openings.window_sill_max_height,
    );
    for (i, e) in list {
        let Some(room) = b.rooms.iter().find(|r| r.id == e.leads_to) else {
            continue;
        };
        let sill = e.base[1] - room.floor_y;
        if !(low - skin..=high + skin).contains(&sill) {
            v.scope(&at(file, "entrances", i, &e.id)).fail(
                "base",
                format!(
                    "подоконник на {sill:.2} над полом комнаты «{}» вне коридора {low}…{high} \
                     (player.openings.window_sill_min_height…window_sill_max_height)",
                    room.id
                ),
            );
        }
    }
}

/// Наименьший проём `[ширина, высота]`, в который пролезает присевшее тело, — тем же расчётом,
/// что у перемещений ядра ([`TraversalRules::opening_body`]), с теми же поправками, что в
/// проверке стойки ядра: по ширине допускается один зазор `ledge.surface_skin` (касание косяков —
/// не пересечение), а по высоте он добавляется, потому что ядро поднимает ступни на него перед
/// проверкой места. При поставляемых настройках — 0,88 × 1,28 м.
fn minimum_opening(tuning: &GameTuning) -> [f32; 2] {
    let body = &tuning.player.body;
    let rules = TraversalRules {
        blink: &tuning.abilities.blink,
        ledge: &tuning.abilities.ledge,
        mantle: &tuning.abilities.mantle,
        body: BodyShape {
            radius: body.radius,
            height: body.stand_height,
        },
        crouch_height: body.crouch_height,
        crouch_eye_height: body.crouch_eye_height,
    };
    let opening = rules.opening_body();
    let skin = tuning.abilities.ledge.surface_skin;
    [2.0 * opening.radius - skin, opening.height + skin]
}
