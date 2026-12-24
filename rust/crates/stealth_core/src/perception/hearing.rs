//! Слух: услышал ли слушатель шум и насколько громко.

use glam::Vec3;

use crate::config::{HearingTuning, PropagationTuning};
use crate::noise::{Noise, NoiseEvent};

/// Интенсивность услышанного шума в (0, 1]: 1 у самого источника, к краю радиуса падает до нуля.
/// `None`, если шум не слышен. `occluded` сообщает движок: есть ли стена между источником и ухом.
pub fn perceived_intensity(
    propagation: &PropagationTuning,
    hearing: &HearingTuning,
    listener: Vec3,
    noise: &Noise,
    occluded: bool,
) -> Option<f32> {
    let occlusion = if occluded {
        propagation.occlusion_factor
    } else {
        1.0
    };
    let effective_radius = noise.radius * hearing.sensitivity * occlusion;
    if effective_radius <= 0.0 {
        return None;
    }
    let distance = listener.distance(noise.position);
    (distance <= effective_radius).then(|| (1.0 - distance / effective_radius).max(f32::EPSILON))
}

/// Максимальная дистанция, на которой слушатель вообще может услышать шум. Нужна движку, чтобы не
/// пускать лучи заглушения к заведомо далёким слушателям.
pub fn audible_distance(hearing: &HearingTuning, noise: &Noise) -> f32 {
    noise.radius * hearing.sensitivity
}

/// Сколько подозрения добавляет услышанный шум интенсивности `intensity` вида `event`.
///
/// Прочие шумы — линейный спад: `gain` у источника, ноль у края радиуса. Шум движения героя
/// ([`NoiseEvent::is_hero_movement`]: шаг —, скрежет подката) — событие с заметным
/// вкладом: у края `movement_edge_gain × gain`, к источнику растёт до `gain`. Стены (`occluded` в
/// [`perceived_intensity`]) сокращают радиус, пол относится к сокращённому краю.
pub fn suspicion_from(hearing: &HearingTuning, intensity: f32, event: NoiseEvent) -> f32 {
    let share = if event.is_hero_movement() {
        let edge = hearing.movement_edge_gain;
        edge + (1.0 - edge) * intensity
    } else {
        intensity
    };
    hearing.gain * share
}

/// Слышит ли слушатель `listener` шум источника `source`: свой шум (крик тревоги) источник не
/// слышит. `None` — у шума нет источника среди слушателей.
pub fn hears_noise_from<Id: PartialEq>(listener: &Id, source: Option<&Id>) -> bool {
    source != Some(listener)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::awareness::{AwarenessModel, Stimulus};
    use crate::noise::{NoiseMeaning, NoiseThreat};
    use crate::test_support::tuning;

    const PROP: PropagationTuning = PropagationTuning {
        occlusion_factor: 0.5,
    };
    const EAR: HearingTuning = HearingTuning {
        sensitivity: 1.0,
        gain: 0.6,
        minor_cap: 0.6,
        refocus_interval: 1.5,
        minor_search_extension: 5.0,
        movement_edge_gain: 0.6,
    };

    fn noise(radius: f32) -> Noise {
        heard(NoiseEvent::BodyFall, NoiseThreat::Major, radius)
    }

    fn heard(event: NoiseEvent, threat: NoiseThreat, radius: f32) -> Noise {
        Noise {
            position: Vec3::ZERO,
            radius,
            meaning: NoiseMeaning::Suspicious { threat, event },
        }
    }

    /// Подозрение от шума `event` радиуса `radius` на расстоянии `distance`; `None` — не слышен.
    fn heard_amount(
        ear: &HearingTuning,
        event: NoiseEvent,
        radius: f32,
        distance: f32,
        occluded: bool,
    ) -> Option<f32> {
        let noise = heard(event, NoiseThreat::Minor, radius);
        let at = Vec3::new(distance, 0.0, 0.0);
        perceived_intensity(&PROP, ear, at, &noise, occluded)
            .map(|intensity| suspicion_from(ear, intensity, event))
    }

    fn amount(ear: &HearingTuning, event: NoiseEvent, radius: f32, distance: f32) -> f32 {
        heard_amount(ear, event, radius, distance, false).expect("слышен")
    }

    /// услышанный шаг даёт от `movement_edge_gain × gain` у края до `gain` у источника; шаги
    /// остаются минорными (потолок `minor_cap`); другой шум на том же расстоянии — прежний спад.
    #[test]
    fn heard_step_has_floor_gain() {
        let t = tuning();
        let profile = t.perception_profile("guard").expect("профиль guard");
        let ear = &profile.hearing;
        let radius = t.noise.footsteps.walk_radius;
        let floor = ear.movement_edge_gain * ear.gain;

        let at_edge = amount(ear, NoiseEvent::Footstep, radius, radius);
        assert!((at_edge - floor).abs() < 1e-5, "у края {at_edge} ≠ {floor}");
        // Стена сокращает радиус: у сокращённого края — тот же пол, за ним — тишина.
        let walled = radius * PROP.occlusion_factor;
        let behind_wall = heard_amount(ear, NoiseEvent::Footstep, radius, walled, true);
        assert!(
            behind_wall.is_some_and(|a| (a - floor).abs() < 1e-5),
            "за стеной у края {behind_wall:?}"
        );
        let past_wall = heard_amount(ear, NoiseEvent::Footstep, radius, walled + 0.1, true);
        assert_eq!(past_wall, None, "за стеной дальше края не слышно");
        let at_source = amount(ear, NoiseEvent::Footstep, radius, 0.0);
        assert!(
            (at_source - ear.gain).abs() < 1e-6,
            "у источника {at_source}"
        );
        let mid = amount(ear, NoiseEvent::Footstep, radius, radius * 0.5);
        assert!(at_edge < mid && mid < at_source, "ближе — громче: {mid}");

        // Другой минорный шум на том же расстоянии — линейный спад до нуля у края.
        let near_edge = radius * 0.9;
        let landing = amount(ear, NoiseEvent::Landing, radius, near_edge);
        let linear = ear.gain * (1.0 - near_edge / radius);
        assert!(
            (landing - linear).abs() < 1e-6,
            "приземление {landing} ≠ {linear}"
        );

        // Шаги у края раз за разом — подозрение не выше потолка минорных звуков.
        let mut mind = AwarenessModel::new();
        let step = Stimulus::Sound {
            amount: at_edge,
            position: Vec3::ZERO,
            threat: t.noise.threat_of(NoiseEvent::Footstep).expect("класс шага"),
        };
        for _ in 0..50 {
            mind.update(&profile.awareness, ear, 0.1, &[step]);
        }
        let suspicion = mind.snapshot().suspicion;
        assert!(
            suspicion <= ear.minor_cap + 1e-6,
            "шаги подняли до {suspicion}"
        );
    }

    /// скрежет подката — шум движения героя, как шаг: в 5 м за спиной охранника он даёт не
    /// меньше 0,15 (слух без направления — «за спиной» значит то же, что «в 5 м»). У края радиуса —
    /// пол `movement_edge_gain × gain`, у источника — `gain`.
    #[test]
    fn heard_slide_has_floor_gain() {
        const BEHIND: f32 = 5.0;
        const NOTICEABLE: f32 = 0.15;
        let t = tuning();
        let ear = &t
            .perception_profile("guard")
            .expect("профиль guard")
            .hearing;
        let radius = t.noise.slide.radius;
        let floor = ear.movement_edge_gain * ear.gain;

        let behind = amount(ear, NoiseEvent::Slide, radius, BEHIND);
        assert!(behind >= NOTICEABLE, "скрежет в {BEHIND} м даёт {behind}");
        let at_edge = amount(ear, NoiseEvent::Slide, radius, radius);
        assert!((at_edge - floor).abs() < 1e-5, "у края {at_edge} ≠ {floor}");
        let at_source = amount(ear, NoiseEvent::Slide, radius, 0.0);
        assert!(
            (at_source - ear.gain).abs() < 1e-6,
            "у источника {at_source}"
        );
    }

    #[test]
    fn hears_inside_radius_with_falloff() {
        let near = perceived_intensity(&PROP, &EAR, Vec3::new(1.0, 0.0, 0.0), &noise(10.0), false);
        let far = perceived_intensity(&PROP, &EAR, Vec3::new(9.0, 0.0, 0.0), &noise(10.0), false);
        assert!(near.unwrap() > far.unwrap());
    }

    #[test]
    fn does_not_hear_outside_radius() {
        assert!(
            perceived_intensity(&PROP, &EAR, Vec3::new(11.0, 0.0, 0.0), &noise(10.0), false)
                .is_none()
        );
    }

    #[test]
    fn wall_shrinks_radius() {
        let at = Vec3::new(6.0, 0.0, 0.0);
        assert!(perceived_intensity(&PROP, &EAR, at, &noise(10.0), false).is_some());
        assert!(perceived_intensity(&PROP, &EAR, at, &noise(10.0), true).is_none());
    }

    #[test]
    fn source_does_not_hear_itself() {
        assert!(!hears_noise_from(&7_i64, Some(&7)));
    }

    #[test]
    fn others_and_sourceless_noises_are_heard() {
        assert!(hears_noise_from(&7_i64, Some(&8)));
        assert!(hears_noise_from(&7_i64, None));
    }

    #[test]
    fn silent_noise_is_never_heard() {
        assert!(perceived_intensity(&PROP, &EAR, Vec3::ZERO, &noise(0.0), false).is_none());
    }
}
