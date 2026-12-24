//! Тесты мира целиком: такт, команды, события, повторяемость, сериализация.

use std::sync::Arc;

use glam::Vec3;

use super::*;
use crate::noise::{NoiseEvent, NoiseThreat};
use crate::test_support;

fn world(seed: u64) -> World {
    World::new(Arc::new(test_support::tuning()), RunSeed(seed))
}

fn pose(x: f32) -> Pose {
    Pose {
        position: Vec3::new(x, 0.0, 0.0),
        forward: Vec3::NEG_Z,
    }
}

fn step() -> TickDelta {
    TickDelta::unscaled(1.0 / 60.0).expect("шаг такта")
}

fn spawn(world: &mut World, content: &str, archetype: &str) -> Result<AgentIndex, WorldError> {
    world.spawn_agent(
        ContentId::new(content),
        ArchetypeId::new(archetype),
        pose(1.0),
        Vec::new(),
    )
}

#[test]
fn spawn_emits_agent_spawned_and_rejects_unknown_archetype() {
    let mut w = world(1);
    let sergeant = spawn(&mut w, "sergeant", "guard").expect("архетип guard есть");
    assert_eq!(
        spawn(&mut w, "ghost", "dragon"),
        Err(WorldError::UnknownArchetype {
            content: ContentId::new("ghost"),
            archetype: ArchetypeId::new("dragon"),
        })
    );
    assert_eq!(
        spawn(&mut w, "sergeant", "noble"),
        Err(WorldError::DuplicateContent(ContentId::new("sergeant")))
    );
    assert_eq!(w.agents().len(), 1);
    let events = w.drain_events();
    assert_eq!(
        events,
        [EventRecord {
            seq: 0,
            tick: Tick(0),
            event: WorldEvent::AgentSpawned {
                agent: sergeant,
                content: ContentId::new("sergeant"),
                archetype: ArchetypeId::new("guard"),
                pose: pose(1.0),
            },
        }]
    );
    assert!(w.drain_events().is_empty(), "очередь отдана и пуста");
}

#[test]
fn noise_command_becomes_noise_event_next_tick() {
    let mut w = world(1);
    let tuning = test_support::tuning();
    let at = Vec3::new(3.0, 0.0, 4.0);
    w.push(Command::EmitNoise {
        event: NoiseEvent::BodyFall,
        position: at,
        radius: None,
        source: None,
    })
    .expect("падение тела — шум от Godot");
    assert!(w.drain_events().is_empty(), "команда ждёт такта");

    w.tick(step(), &test_support::BoxWorld::default());
    assert_eq!(
        w.drain_events(),
        [EventRecord {
            seq: 0,
            tick: Tick(1),
            event: WorldEvent::Noise {
                event: NoiseEvent::BodyFall,
                position: at,
                radius: tuning.noise.events["body_fall"],
                threat: Some(tuning.noise.threat["body_fall"]),
                source: None,
            },
        }]
    );
    w.tick(step(), &test_support::BoxWorld::default());
    assert!(w.drain_events().is_empty(), "команда применяется один раз");
    assert_eq!(w.clock().tick(), Tick(2));
}

#[test]
fn shout_is_core_only_and_unknown_source_is_rejected() {
    let mut w = world(1);
    let shout = Command::EmitNoise {
        event: NoiseEvent::Shout,
        position: Vec3::ZERO,
        radius: None,
        source: None,
    };
    assert_eq!(
        w.push(shout),
        Err(WorldError::CoreOnlyNoise(NoiseEvent::Shout))
    );
    let stranger = AgentIndex::new(5);
    let takedown = Command::EmitNoise {
        event: NoiseEvent::Takedown,
        position: Vec3::ZERO,
        radius: None,
        source: Some(stranger),
    };
    assert_eq!(w.push(takedown), Err(WorldError::UnknownAgent(stranger)));
    w.tick(step(), &test_support::BoxWorld::default());
    assert!(
        w.drain_events().is_empty(),
        "отвергнутые команды не применяются"
    );
}

/// Лента входов: появление охраны, шумы с источником и без, такты.
fn run_tape(seed: u64) -> (Vec<EventRecord>, String) {
    let mut w = world(seed);
    let mut events = Vec::new();
    let sergeant = spawn(&mut w, "sergeant", "guard").expect("охранник");
    spawn(&mut w, "lady", "noble").expect("дворянка");
    for frame in 0..30_u8 {
        let x = f32::from(frame);
        if frame % 7 == 0 {
            w.push(Command::EmitNoise {
                event: NoiseEvent::Takedown,
                position: Vec3::new(x, 0.0, 1.0),
                radius: None,
                source: Some(sergeant),
            })
            .expect("устранение");
        }
        if frame % 11 == 0 {
            w.push(Command::EmitNoise {
                event: NoiseEvent::BlinkArrival,
                position: Vec3::new(0.0, x, 2.0),
                radius: None,
                source: None,
            })
            .expect("прибытие телепорта");
        }
        w.tick(step(), &test_support::BoxWorld::default());
        events.extend(w.drain_events());
    }
    let json = serde_json::to_string(&w).expect("сериализация мира");
    (events, json)
}

#[test]
fn same_seed_and_tape_give_same_events() {
    let (events_a, json_a) = run_tape(42);
    let (events_b, json_b) = run_tape(42);
    assert_eq!(events_a, events_b);
    assert_eq!(json_a, json_b);
    let seqs: Vec<u64> = events_a.iter().map(|e| e.seq).collect();
    let expected: Vec<u64> = (0..).take(events_a.len()).collect();
    assert_eq!(seqs, expected, "сквозной номер без пропусков");
    let noises = events_a
        .iter()
        .filter(|e| matches!(e.event, WorldEvent::Noise { .. }))
        .count();
    assert_eq!(
        noises,
        5 + 3,
        "устранения на кадрах 0, 7, 14, 21, 28 и прибытия на 0, 11, 22"
    );
}

#[test]
fn different_seed_changes_agent_streams() {
    let (events_a, json_a) = run_tape(1);
    let (events_b, json_b) = run_tape(2);
    assert_eq!(events_a, events_b, "в скелете события от зерна не зависят");
    assert_ne!(json_a, json_b, "потоки ГСЧ агентов зависят от зерна");
}

#[test]
fn world_serializes_without_tuning() {
    let mut w = world(9);
    spawn(&mut w, "sergeant", "guard").expect("охранник");
    let json: serde_json::Value = serde_json::to_value(&w).expect("сериализация мира");
    let fields = json.as_object().expect("мир — объект");
    for key in ["clock", "rng", "agents", "inbox", "events"] {
        assert!(fields.contains_key(key), "в снимке есть {key}");
    }
    assert!(!fields.contains_key("tuning"), "настройки не сохраняются");
    assert_eq!(json["agents"][0]["content"], "sergeant");
    assert_eq!(json["rng"]["seed"], 9);
    assert_eq!(w.seed(), RunSeed(9));
}

#[test]
fn every_suspicious_noise_has_radius_source_and_threat_class() {
    // Неизвестного вида шума не бывает: настройки дают класс каждому подозрительному
    // виду, а радиус — каждому событию с радиусом из `[events]`.
    let tuning = test_support::tuning();
    for event in crate::noise::suspicious() {
        assert!(
            tuning.noise.threat_of(event).is_some(),
            "у {} есть класс угрозы",
            event.key()
        );
        assert_eq!(
            tuning.noise.event_radius(event).is_some(),
            event.has_event_radius(),
            "радиус {} — из [events] или от модели",
            event.key()
        );
    }
}

fn noise(event: NoiseEvent, radius: Option<f32>) -> Command {
    Command::EmitNoise {
        event,
        position: Vec3::ZERO,
        radius,
        source: None,
    }
}

#[test]
fn body_noise_needs_model_radius() {
    let mut w = world(1);
    let footstep = NoiseEvent::Footstep;
    assert_eq!(
        w.push(noise(footstep, None)),
        Err(WorldError::NoiseWithoutRadius(footstep))
    );
    assert_eq!(
        w.push(noise(footstep, Some(-1.0))),
        Err(WorldError::InvalidNoiseRadius {
            event: footstep,
            radius: -1.0
        })
    );
    assert!(matches!(
        w.push(noise(footstep, Some(f32::NAN))),
        Err(WorldError::InvalidNoiseRadius { .. })
    ));
    assert!(matches!(
        w.push(noise(footstep, Some(f32::INFINITY))),
        Err(WorldError::InvalidNoiseRadius { .. })
    ));
    w.push(noise(footstep, Some(3.5)))
        .expect("шаг с радиусом модели");
    w.tick(step(), &test_support::BoxWorld::default());
    let events = w.drain_events();
    assert!(
        matches!(
            events.as_slice(),
            [EventRecord {
                event: WorldEvent::Noise {
                    event: NoiseEvent::Footstep,
                    threat: Some(NoiseThreat::Minor),
                    source: None,
                    ..
                },
                ..
            }]
        ),
        "{events:?}"
    );
    assert!(matches!(
        events[0].event,
        WorldEvent::Noise { radius, .. } if (radius - 3.5).abs() < f32::EPSILON
    ));
}

#[test]
fn shout_with_radius_and_non_finite_position_are_rejected() {
    let mut w = world(1);
    assert_eq!(
        w.push(noise(NoiseEvent::Shout, Some(5.0))),
        Err(WorldError::CoreOnlyNoise(NoiseEvent::Shout))
    );
    let nowhere = Command::EmitNoise {
        event: NoiseEvent::Takedown,
        position: Vec3::new(f32::NAN, 0.0, 0.0),
        radius: None,
        source: None,
    };
    assert!(matches!(
        w.push(nowhere),
        Err(WorldError::InvalidNoisePosition {
            event: NoiseEvent::Takedown,
            ..
        })
    ));
}

#[test]
fn model_radius_overrides_event_radius() {
    let mut w = world(1);
    w.push(noise(NoiseEvent::Takedown, Some(10.0)))
        .expect("громкий шум стенда");
    w.tick(step(), &test_support::BoxWorld::default());
    assert!(matches!(
        w.drain_events().as_slice(),
        [EventRecord {
            event: WorldEvent::Noise {
                radius,
                threat: Some(NoiseThreat::Major),
                ..
            },
            ..
        }] if (*radius - 10.0).abs() < f32::EPSILON
    ));
}

#[test]
fn noise_without_threat_class_is_rejected() {
    let mut tuning = test_support::tuning();
    tuning.noise.threat.remove("takedown");
    let mut w = World::new(Arc::new(tuning), RunSeed(1));
    assert_eq!(
        w.push(noise(NoiseEvent::Takedown, None)),
        Err(WorldError::NoiseWithoutThreat(NoiseEvent::Takedown))
    );
}

#[test]
fn retune_changes_event_radius() {
    let mut w = world(1);
    let mut louder = test_support::tuning();
    louder.noise.events.insert("takedown".into(), 7.0);
    w.retune(Arc::new(louder));
    assert_eq!(
        w.tuning().noise.event_radius(NoiseEvent::Takedown),
        Some(7.0)
    );
    w.push(noise(NoiseEvent::Takedown, None))
        .expect("устранение");
    w.tick(step(), &test_support::BoxWorld::default());
    assert!(matches!(
        w.drain_events().as_slice(),
        [EventRecord {
            event: WorldEvent::Noise { radius, .. },
            ..
        }] if (*radius - 7.0).abs() < f32::EPSILON
    ));
}

/// Части мира, которые войдут в сохранение, читаются обратно без потерь.
fn roundtrip<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_string(value).expect("сериализация");
    serde_json::from_str(&json).expect("чтение")
}

#[test]
fn world_parts_roundtrip() {
    let mut w = world(5);
    let sergeant = spawn(&mut w, "sergeant", "guard").expect("охранник");
    w.push(Command::EmitNoise {
        event: NoiseEvent::Takedown,
        position: Vec3::new(0.1, 0.2, 0.3),
        radius: None,
        source: Some(sergeant),
    })
    .expect("устранение");
    w.tick(
        TickDelta::new(0.1, 0.3).expect("шаг"),
        &test_support::BoxWorld::default(),
    );
    w.push(Command::EmitNoise {
        event: NoiseEvent::BodyFall,
        position: Vec3::new(1.0 / 3.0, 0.0, 0.0),
        radius: None,
        source: None,
    })
    .expect("падение тела");

    assert_eq!(roundtrip(&w.clock), w.clock);
    assert_eq!(roundtrip(&w.rng), w.rng);
    assert_eq!(roundtrip(&w.agents), w.agents);
    assert_eq!(roundtrip(&w.inbox), w.inbox);
    assert_eq!(roundtrip(&w.events), w.events);
}
