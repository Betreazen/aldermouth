//! Сборка миссии из данных уровня и касание капсулы.

use glam::Vec3;

use super::*;
use crate::level::{LevelData, Objective, ObjectiveKind, RawLevel, load_dir};
use crate::test_support;

fn fixture() -> RawLevel {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/levels/minimal");
    load_dir(&dir).unwrap_or_else(|e| panic!("фикстура: {e}"))
}

fn level(raw: RawLevel) -> LevelData {
    LevelData::from_raw(raw, &test_support::tuning()).unwrap_or_else(|e| panic!("проверка: {e}"))
}

#[test]
fn mission_is_built_from_level_with_extraction_box() {
    let mut raw = fixture();
    raw.mission.objectives.insert(
        0,
        Objective {
            id: "kill".into(),
            title: "HUD_OBJECTIVE_ELIMINATE".into(),
            kind: ObjectiveKind::Eliminate,
            required: false,
            requires: Vec::new(),
            target: Some("fish_cutter".into()),
            item: None,
            area: None,
        },
    );
    raw.mission.objectives[1].requires = vec!["kill".into()];
    let extraction = raw.level.extraction;
    let mission = Mission::from_level(&level(raw)).expect("миссия");
    assert_eq!(mission.id, ContentId::new("minimal_main"));
    assert_eq!(
        mission.objectives,
        [
            ObjectiveDef {
                id: ContentId::new("kill"),
                required: false,
                requires: Vec::new(),
                goal: Goal::Eliminate {
                    target: ContentId::new("fish_cutter"),
                },
            },
            ObjectiveDef {
                id: ContentId::new("extract"),
                required: true,
                requires: vec![0],
                goal: Goal::Reach {
                    area: Area {
                        id: ContentId::new("extraction"),
                        min: Vec3::from_array(extraction.min),
                        max: Vec3::from_array(extraction.max),
                    },
                },
            },
        ]
    );
}

#[test]
fn capsule_touches_box_by_radius_and_height() {
    let (min, max) = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 3.0, 2.0));
    let at = |feet: Vec3| PlayerCapsule {
        feet,
        radius: 0.4,
        height: 1.8,
    };
    assert!(at(Vec3::new(1.0, 0.0, 1.0)).touches(min, max), "внутри");
    assert!(at(Vec3::new(2.3, 0.0, 1.0)).touches(min, max), "бок в зоне");
    assert!(
        !at(Vec3::new(2.3, 0.0, 2.3)).touches(min, max),
        "угол: 0,42 м > 0,4"
    );
    assert!(!at(Vec3::new(2.5, 0.0, 1.0)).touches(min, max), "сбоку");
    assert!(
        at(Vec3::new(1.0, -1.5, 1.0)).touches(min, max),
        "голова в зоне"
    );
    assert!(!at(Vec3::new(1.0, 3.1, 1.0)).touches(min, max), "над зоной");
}
