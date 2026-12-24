//! Правила игрока из настроек: числа берутся из `game/data/tuning/`, не из кода.

use stealth_core::level::EntranceKind;

use crate::support::{assert_problem, assert_valid, building, minimal, tuning};

/// Наименьший проём, в который пролезает присевшее тело, как его считает ядро: по ширине —
/// диаметр тела с запасом минус зазор касания, по высоте — рост в приседе с `mantle.clearance` и
/// подъёмом ступней на `ledge.surface_skin`. При поставляемых настройках ≈ 0,88 × 1,28 м.
fn minimum_opening() -> [f32; 2] {
    let t = tuning();
    let skin = t.abilities.ledge.surface_skin;
    [
        2.0 * t.player.body.radius + t.abilities.mantle.opening_width_margin - skin,
        t.player.body.crouch_height + t.abilities.mantle.clearance + skin,
    ]
}

#[test]
fn window_smaller_than_the_body_opening_is_refused() {
    let [w, h] = minimum_opening();
    for size in [[w - 0.01, h + 0.1], [w + 0.1, h - 0.01]] {
        let mut raw = minimal();
        building(&mut raw, "warehouse").entrances[1].size = size;
        assert_problem(&raw, &["entrances[1]", "warehouse.v2", "size"]);
    }
}

#[test]
fn window_of_bare_body_size_is_refused_because_feet_are_lifted() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[1].size = [0.9, 1.26];
    assert_problem(&raw, &["entrances[1]", "size"]);
}

#[test]
fn crawl_smaller_than_the_body_opening_is_refused() {
    let [w, h] = minimum_opening();
    let mut raw = minimal();
    let e = &mut building(&mut raw, "warehouse").entrances[1];
    e.kind = EntranceKind::Crawl;
    e.size = [w - 0.1, h];
    assert_problem(&raw, &["entrances[1]", "size"]);
}

#[test]
fn window_of_exactly_the_minimum_opening_passes() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[1].size = minimum_opening();
    assert_valid(&raw);
}

#[test]
fn door_is_not_held_to_the_crawl_minimum() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[0].size = [0.5, 1.0];
    assert_valid(&raw);
}

/// Стена здания с окнами-входами не тоньше ниши окна (`player.openings.window_niche_min_depth`):
/// ровно ниша проходит, тоньше — ошибка с путём поля и id окна.
#[test]
fn window_wall_is_not_thinner_than_the_niche_depth() {
    let niche = tuning().player.openings.window_niche_min_depth;
    let mut raw = minimal();
    building(&mut raw, "warehouse").shell.wall_thickness = niche;
    assert_valid(&raw);

    let mut raw = minimal();
    building(&mut raw, "warehouse").shell.wall_thickness = niche - 0.01;
    assert_problem(
        &raw,
        &[
            "buildings/warehouse.toml",
            "shell.wall_thickness",
            "warehouse.v2",
            "window_niche_min_depth",
        ],
    );
}

#[test]
fn building_without_windows_is_not_held_to_the_niche_depth() {
    let mut raw = minimal();
    let b = building(&mut raw, "warehouse");
    b.entrances[1].kind = EntranceKind::Opening;
    b.ladders[0].landings.clear();
    b.shell.wall_thickness = 0.1;
    assert_valid(&raw);
}

/// Подоконник окна-входа над полом комнаты `leads_to` — в коридоре
/// `[window_sill_min_height, window_sill_max_height]` с допуском `ledge.surface_skin`: оба края
/// проходят, за краями и допуском — ошибка.
#[test]
fn window_sill_is_within_the_corridor_above_the_room_floor() {
    let o = tuning().player.openings;
    let loft_floor = 4.0;
    for sill in [o.window_sill_min_height, o.window_sill_max_height] {
        let mut raw = minimal();
        building(&mut raw, "warehouse").entrances[1].base[1] = loft_floor + sill;
        assert_valid(&raw);
    }
    let beyond = tuning().abilities.ledge.surface_skin + 0.01;
    for sill in [
        o.window_sill_min_height - beyond,
        o.window_sill_max_height + beyond,
    ] {
        let mut raw = minimal();
        building(&mut raw, "warehouse").entrances[1].base[1] = loft_floor + sill;
        assert_problem(
            &raw,
            &[
                "entrances[1]",
                "warehouse.v2",
                "base",
                "warehouse.loft",
                "window_sill",
            ],
        );
    }
}
