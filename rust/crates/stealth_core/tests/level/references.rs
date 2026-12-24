//! Проверка ссылок: id уникальны, ссылки ведут на существующие сущности нужного вида.

use stealth_core::level::{
    Bell, Conversation, Dormer, GuardKind, GuardPoint, Key, KeyHolder, MAX_KEYS, MaskingSource,
    OnAlarm, Pickup, PickupKind, Refuge, Reinforcement, ReinforcementTask, RoofKind, Safe,
};

use crate::support::{assert_problem, assert_valid, building, minimal};

#[test]
fn ids_are_unique_within_their_kind() {
    let mut raw = minimal();
    let b = building(&mut raw, "warehouse");
    b.rooms[1].id = "warehouse.hall".into();
    assert_problem(&raw, &["rooms[1]", "warehouse.hall", "повтор"]);
}

#[test]
fn same_id_in_different_kinds_is_allowed() {
    let mut raw = minimal();
    raw.outdoor.zones[1].id = "k1".into();
    assert_valid(&raw);
}

#[test]
fn building_entity_id_starts_with_building_id() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").stairs[0].id = "s1".into();
    assert_problem(
        &raw,
        &["buildings/warehouse.toml", "stairs[0]", "warehouse."],
    );
}

#[test]
fn entrance_door_is_a_door_of_its_building() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[0].door = Some("warehouse.d9".into());
    assert_problem(
        &raw,
        &["entrances[0]", "warehouse.v1", ".door", "warehouse.d9"],
    );
}

#[test]
fn door_and_balcony_entrances_need_a_door() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[0].door = None;
    assert_problem(&raw, &["warehouse.v1", ".door"]);
}

#[test]
fn entrance_leads_to_a_room_of_its_building() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").entrances[1].leads_to = "warehouse.attic".into();
    assert_problem(&raw, &["warehouse.v2", ".leads_to", "warehouse.attic"]);
}

#[test]
fn door_key_exists() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").doors[0].key = Some("k9".into());
    assert_problem(&raw, &["doors[0]", ".key", "k9"]);
}

#[test]
fn key_opens_existing_doors_that_name_it() {
    let mut raw = minimal();
    raw.placement.keys[0].opens = vec!["warehouse.d9".into()];
    assert_problem(&raw, &["placement.toml: keys[0]", ".opens", "warehouse.d9"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").doors[0].key = None;
    assert_problem(&raw, &["keys[0]", ".opens", "warehouse.d1"]);
}

#[test]
fn key_holder_is_a_guard_or_a_key_pickup() {
    let mut raw = minimal();
    raw.placement.keys[0].holder = KeyHolder::Guard("nobody".into());
    assert_problem(&raw, &["keys[0]", ".holder", "nobody"]);
    let mut raw = minimal();
    raw.placement.keys[0].holder = KeyHolder::Place("nowhere".into());
    assert_problem(&raw, &["keys[0]", ".holder", "nowhere"]);
    let mut raw = minimal();
    raw.placement.pickups[0].kind = PickupKind::Elixir;
    assert_problem(&raw, &["keys[0]", ".holder", "k1_nail"]);
    let mut raw = minimal();
    raw.placement.keys[0].holder = KeyHolder::Guard("fish_cutter".into());
    assert_valid(&raw);
}

#[test]
fn carried_key_exists() {
    let mut raw = minimal();
    raw.placement.guards[0].carries_key = Some("k9".into());
    assert_problem(&raw, &["guards[0]", "fish_cutter", ".carries_key", "k9"]);
}

#[test]
fn not_more_keys_than_navigation_layers() {
    let mut raw = minimal();
    for i in 0..MAX_KEYS {
        raw.placement.keys.push(Key {
            id: format!("extra_{i}"),
            holder: KeyHolder::Guard("fish_cutter".into()),
            opens: Vec::new(),
        });
    }
    assert_problem(&raw, &["placement.toml", "keys", "31"]);
}

fn refuge() -> Refuge {
    Refuge {
        id: "tower".into(),
        room: "warehouse.loft".into(),
        door: "warehouse.d1".into(),
        entrances: vec!["warehouse.v2".into()],
    }
}

#[test]
fn refuge_references_room_door_and_entrances() {
    let mut raw = minimal();
    raw.placement.refuges.push(refuge());
    raw.placement.guards[0].refuge = Some("tower".into());
    assert_valid(&raw);
    raw.placement.refuges[0] = Refuge {
        room: "warehouse.attic".into(),
        door: "warehouse.d9".into(),
        entrances: vec!["warehouse.v9".into()],
        ..refuge()
    };
    assert_problem(&raw, &["refuges[0]", ".room", "warehouse.attic"]);
    assert_problem(&raw, &["refuges[0]", ".door", "warehouse.d9"]);
    assert_problem(&raw, &["refuges[0]", ".entrances", "warehouse.v9"]);
    raw.placement.guards[0].refuge = Some("cellar".into());
    assert_problem(&raw, &["guards[0]", ".refuge", "cellar"]);
}

#[test]
fn conversation_speakers_are_guards_and_guards_name_their_conversations() {
    let mut raw = minimal();
    raw.placement.conversations.push(Conversation {
        id: "CONV_TEST".into(),
        speakers: vec!["fish_cutter".into(), "ghost".into()],
        meet_point: [5.0, 0.0, 4.0],
        hear_radius: 8.0,
    });
    raw.placement.guards[0].conversations = vec!["CONV_TEST".into(), "CONV_NONE".into()];
    assert_problem(&raw, &["conversations[0]", ".speakers", "ghost"]);
    assert_problem(&raw, &["guards[0]", ".conversations", "CONV_NONE"]);
}

#[test]
fn guard_in_a_conversation_is_its_speaker() {
    let mut raw = minimal();
    raw.placement.conversations.push(Conversation {
        id: "CONV_TEST".into(),
        speakers: Vec::new(),
        meet_point: [5.0, 0.0, 4.0],
        hear_radius: 8.0,
    });
    raw.placement.guards[0].conversations = vec!["CONV_TEST".into()];
    assert_problem(
        &raw,
        &["guards[0]", ".conversations", "CONV_TEST", "speakers"],
    );
}

#[test]
fn bell_runner_zones_and_reinforcement_archetypes_exist() {
    let mut raw = minimal();
    raw.placement.bells.push(Bell {
        id: "bell_1".into(),
        position: [1.0, 0.0, 1.0],
        runner_zones: vec!["street".into(), "plaza".into()],
        reinforcements: vec![Reinforcement {
            archetype: "knight".into(),
            spawn: [1.0, 0.0, 1.0],
            count: 2,
            task: ReinforcementTask::Search,
        }],
    });
    assert_problem(&raw, &["bells[0]", ".runner_zones", "plaza"]);
    assert_problem(
        &raw,
        &["bells[0]", "reinforcements[0]", ".archetype", "knight"],
    );
}

#[test]
fn guard_archetype_is_in_tuning() {
    let mut raw = minimal();
    raw.placement.guards[0].archetype = "knight".into();
    assert_problem(&raw, &["guards[0]", ".archetype", "knight"]);
}

#[test]
fn guard_stands_in_exactly_one_existing_zone_or_room() {
    let mut raw = minimal();
    raw.placement.guards[0].zone = Some("street".into());
    assert_problem(&raw, &["guards[0]", "zone", "room", "ровно одно"]);
    let mut raw = minimal();
    raw.placement.guards[0].room = None;
    assert_problem(&raw, &["guards[0]", "ровно одно"]);
    let mut raw = minimal();
    raw.placement.guards[0].room = Some("warehouse.attic".into());
    assert_problem(&raw, &["guards[0]", ".room", "warehouse.attic"]);
}

#[test]
fn light_hangs_in_exactly_one_existing_zone_or_room() {
    let mut raw = minimal();
    raw.lights.lights[0].in_room = Some("warehouse.hall".into());
    assert_problem(&raw, &["lights.toml: lights[0]", "ровно одно"]);
    let mut raw = minimal();
    raw.lights.lights[0].in_zone = Some("plaza".into());
    assert_problem(&raw, &["lights[0]", ".in_zone", "plaza"]);
}

/// Пресет светильника есть в `lamps.toml`: рендер и ядро берут числа лампы из одних данных.
#[test]
fn light_preset_is_in_lamps_tuning() {
    let mut raw = minimal();
    raw.lights.lights[1].preset = "ghost".into();
    assert_problem(&raw, &["lights[1]", ".preset", "нет пресета лампы «ghost»"]);
}

#[test]
fn post_has_one_point_and_patrol_at_least_two() {
    let mut raw = minimal();
    let extra = GuardPoint {
        position: [6.0, 0.0, 4.0],
        wait: 1.0,
        facing: None,
    };
    raw.placement.guards[0].points.push(extra);
    assert_problem(&raw, &["guards[0]", ".points", "одна"]);
    let mut raw = minimal();
    raw.placement.guards[0].kind = GuardKind::Patrol;
    assert_problem(&raw, &["guards[0]", ".points", "двух"]);
}

#[test]
fn note_key_only_on_notes_and_for_guard_only_on_throwables() {
    let mut raw = minimal();
    let note = Pickup {
        id: "z1".into(),
        kind: PickupKind::Note,
        position: [1.0, 0.0, 1.0],
        note_key: None,
        for_guard: Some("fish_cutter".into()),
    };
    raw.placement.pickups.push(note);
    assert_problem(&raw, &["pickups[1]", ".note_key"]);
    assert_problem(&raw, &["pickups[1]", ".for_guard"]);
    let mut raw = minimal();
    raw.placement.pickups.push(Pickup {
        id: "bottle".into(),
        kind: PickupKind::Throwable,
        position: [1.0, 0.0, 1.0],
        note_key: Some("NOTE".into()),
        for_guard: Some("ghost".into()),
    });
    assert_problem(&raw, &["pickups[1]", ".note_key"]);
    assert_problem(&raw, &["pickups[1]", ".for_guard", "ghost"]);
}

#[test]
fn safe_stands_in_an_existing_room() {
    let mut raw = minimal();
    raw.placement.safes.push(Safe {
        id: "c1".into(),
        room: "warehouse.office".into(),
        position: [1.0, 4.0, 1.0],
        code: "1234".into(),
    });
    assert_problem(&raw, &["safes[0]", ".room", "warehouse.office"]);
}

#[test]
fn search_point_is_in_exactly_one_existing_zone_or_room() {
    let mut raw = minimal();
    raw.placement
        .search_points
        .push(stealth_core::level::SearchPoint {
            id: "sp1".into(),
            zone: Some("plaza".into()),
            room: None,
            position: [1.0, 0.0, 1.0],
            roof_access: false,
        });
    assert_problem(&raw, &["search_points[0]", ".zone", "plaza"]);
}

#[test]
fn storey_numbers_used_by_building_entities_exist() {
    let mut raw = minimal();
    let b = building(&mut raw, "warehouse");
    b.rooms[0].level = 5;
    b.entrances[0].level = 6;
    b.stairs[0].to_level = 7;
    b.voids[0].from_level = 8;
    assert_problem(&raw, &["rooms[0]", ".level", "5"]);
    assert_problem(&raw, &["entrances[0]", ".level", "6"]);
    assert_problem(&raw, &["stairs[0]", ".to_level", "7"]);
    assert_problem(&raw, &["voids[0]", ".from_level", "8"]);
}

#[test]
fn ladder_landings_are_window_entrances() {
    let mut raw = minimal();
    building(&mut raw, "warehouse").ladders[0].landings = vec!["warehouse.v1".into()];
    assert_problem(&raw, &["ladders[0]", ".landings", "warehouse.v1", "окн"]);
    let mut raw = minimal();
    building(&mut raw, "warehouse").ladders[0].landings = vec!["warehouse.v9".into()];
    assert_problem(&raw, &["ladders[0]", ".landings", "warehouse.v9"]);
}

#[test]
fn street_hatch_references_and_place() {
    let mut raw = minimal();
    raw.outdoor.hatches[0].leads_to = "street".into();
    assert_valid(&raw);
    raw.outdoor.hatches[0].leads_to = "cellar".into();
    raw.outdoor.hatches[0].locked = Some("k9".into());
    assert_problem(&raw, &["outdoor.toml: hatches[0]", ".leads_to", "cellar"]);
    assert_problem(&raw, &["hatches[0]", ".locked", "k9"]);
    let mut raw = minimal();
    raw.outdoor.hatches[0].position = [20.5, 4.0, 0.0];
    raw.outdoor.zones[0].rect.max[0] = 20.0;
    assert_problem(&raw, &["hatches[0]", ".position", "street", "yard"]);
}

fn dormer() -> Dormer {
    Dormer {
        id: "warehouse.dormer".into(),
        entrance: "warehouse.v2".into(),
        width: 1.6,
        height: 1.8,
        depth: 1.2,
    }
}

#[test]
fn dormer_is_a_top_storey_window_on_a_pitched_roof() {
    let mut raw = minimal();
    let b = building(&mut raw, "warehouse");
    b.roof.kind = RoofKind::Pitched;
    b.dormers.push(dormer());
    assert_valid(&raw);

    let mut raw = minimal();
    building(&mut raw, "warehouse").dormers.push(dormer());
    assert_problem(&raw, &["dormers[0]", "pitched"]);

    let mut raw = minimal();
    let b = building(&mut raw, "warehouse");
    b.roof.kind = RoofKind::Pitched;
    b.dormers.push(Dormer {
        entrance: "warehouse.v1".into(),
        ..dormer()
    });
    assert_problem(&raw, &["dormers[0]", ".entrance", "warehouse.v1", "окн"]);
    assert_problem(&raw, &["dormers[0]", ".entrance", "верхн"]);

    let mut raw = minimal();
    let b = building(&mut raw, "warehouse");
    b.roof.kind = RoofKind::Pitched;
    b.dormers.push(Dormer {
        entrance: "warehouse.v9".into(),
        ..dormer()
    });
    assert_problem(&raw, &["dormers[0]", ".entrance", "warehouse.v9"]);
}

#[test]
fn refuge_room_door_and_entrances_are_of_one_building() {
    let mut raw = minimal();
    let mut shed = building(&mut raw, "warehouse").clone();
    shed.id = "shed".into();
    shed.footprint.min[0] += 20.0;
    shed.footprint.max[0] += 20.0;
    shed.rooms = vec![stealth_core::level::Room {
        id: "shed.room".into(),
        ..shed.rooms[0].clone()
    }];
    shed.rooms[0].rect = shed.footprint;
    shed.doors = vec![stealth_core::level::Door {
        id: "shed.d1".into(),
        key: None,
        ..shed.doors[0].clone()
    }];
    shed.entrances.clear();
    shed.voids.clear();
    shed.stairs.clear();
    shed.ladders.clear();
    shed.blocks.clear();
    raw.buildings.push(shed);
    assert_valid(&raw);
    raw.placement.refuges.push(Refuge {
        door: "shed.d1".into(),
        ..refuge()
    });
    assert_problem(&raw, &["refuges[0]", ".door", "shed.d1", "warehouse"]);
    raw.placement.refuges[0] = Refuge {
        room: "shed.room".into(),
        door: "shed.d1".into(),
        ..refuge()
    };
    assert_problem(&raw, &["refuges[0]", ".entrances", "warehouse.v2", "shed"]);
}

/// Профиль маскирующего источника берётся из `noise.toml [masking]` поставляемых настроек.
#[test]
fn masking_source_profile_is_in_tuning() {
    let source = |profile: &str| MaskingSource {
        id: "harbor_crane".into(),
        profile: profile.into(),
        position: [1.0, 0.0, 1.0],
    };
    let mut raw = minimal();
    raw.placement.masking_sources.push(source("crane"));
    assert_valid(&raw);

    let mut raw = minimal();
    raw.placement.masking_sources.push(source("foghorn"));
    assert_problem(
        &raw,
        &[
            "placement.toml: masking_sources[0] \"harbor_crane\".profile",
            "foghorn",
            "noise.toml [masking]",
        ],
    );
}

/// Поле, которое игра ещё не исполняет, не пропадает молча: задача при тревоге —
/// отказ при загрузке, пока её не исполняет мозг охраны.
#[test]
fn guard_on_alarm_is_refused_until_executed() {
    let mut raw = minimal();
    raw.placement.guards[0].on_alarm = Some(OnAlarm {
        goto: [5.0, 0.0, 4.0],
        face: [0.0, 1.0],
    });
    assert_problem(&raw, &["guards[0]", "on_alarm", "не исполняется"]);
}
