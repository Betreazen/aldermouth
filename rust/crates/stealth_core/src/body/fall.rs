//! Падение тела и шум, с которым тело оставляет руки героя.
//!
//! Правила — чистые функции: событие гибели и счёт убийства в мире подключит перенос.

use crate::config::GameTuning;
use crate::noise::NoiseEvent;
use crate::world::DownKind;

/// Как падает тело: на плечах героя или само. Пороги гибели у этих случаев разные.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carriage {
    /// Тело на плечах разделяет падение героя (п. 6): гибнет от `fall_damage.min_height`
    /// (8 м), как начинается урон героя. Ниже тело цело — спрыгнуть с телом на этаж ниже можно.
    OnShoulders,
    /// Тело падает само — сброшено с рук или упало у края: гибнет от
    /// `carry.fatal_drop_height` (3 м).
    Alone,
}

/// Вид тела после падения с высоты `height`, м.
///
/// Высоту считает вызывающий: от места, откуда тело начинает падать, до места, где оно легло
/// (п. 1). Тело, опущенное с края, стартует у ступней героя. Тело на плечах падает вместе с
/// героем — его высота та же, что у падения героя.
///
/// Оглушённый с порога и выше погибает: это убийство героя — вид `Kill`, тот же, что у
/// тихого убийства; его считают цель «устранить» и итог. Порог — по `carriage`. Труп остаётся
/// трупом. Вода падение не гасит: мелкая вода гавани не подушка (п. 1). Утопления нет: лежать в
/// воде оглушённому не опасно.
pub fn body_after_fall(
    kind: DownKind,
    height: f32,
    carriage: Carriage,
    t: &GameTuning,
) -> DownKind {
    debug_assert!(height.is_finite(), "высота падения тела: {height}");
    let fatal = match carriage {
        Carriage::OnShoulders => t.player.fall_damage.min_height,
        Carriage::Alone => t.player.carry.fatal_drop_height,
    };
    match kind {
        DownKind::KnockOut if height >= fatal => DownKind::Kill,
        DownKind::Kill | DownKind::KnockOut => kind,
    }
}

/// Как тело оставило руки героя.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Release {
    /// Положил тихо — на пол, на уступ или в воду (п. 1).
    Lowered { into_water: bool },
    /// Бросил, в том числе в воду; `fall_height` — с какой высоты тело упало до места, где
    /// легло, м (считает вызывающий, как для [`body_after_fall`]).
    Thrown { fall_height: f32 },
}

/// Вид шума, с которым тело оставило руки: положить тихо — `body_drop_soft`, в воду —
/// `body_water_soft`, бросить — `body_throw`, а если брошенное тело упало с `carry.loud_drop_height`
/// и выше — `body_fall_high`. Короткое падение брошенного тела слышно броском: он громче
/// `body_fall`. Радиус и класс — `noise.toml`.
pub fn release_noise(release: Release, t: &GameTuning) -> NoiseEvent {
    match release {
        Release::Lowered { into_water: false } => NoiseEvent::BodyDropSoft,
        Release::Lowered { into_water: true } => NoiseEvent::BodyWaterSoft,
        Release::Thrown { fall_height } if fall_height >= t.player.carry.loud_drop_height => {
            NoiseEvent::BodyFallHigh
        }
        Release::Thrown { .. } => NoiseEvent::BodyThrow,
    }
}

/// Шум тела, упавшего само (соскользнуло, столкнули с края, упало у края), с высоты `height`, м
/// (п. 2; высоту считает вызывающий, как для [`body_after_fall`]):
/// - от `carry.loud_drop_height` (2 м) — `body_fall_high`;
/// - от `carry.quiet_drop_height` (0,5 м) — `body_fall`, тот же звук и класс, что у тела, опущенного
///   при устранении: одно событие «тело упало» — один звук;
/// - ниже — без шума, тело оседает.
pub fn fall_noise(height: f32, t: &GameTuning) -> Option<NoiseEvent> {
    debug_assert!(height.is_finite(), "высота падения тела: {height}");
    let c = &t.player.carry;
    if height >= c.loud_drop_height {
        Some(NoiseEvent::BodyFallHigh)
    } else if height >= c.quiet_drop_height {
        Some(NoiseEvent::BodyFall)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{HideKind, body_exposure};
    use crate::noise::NoiseThreat;
    use crate::test_support::tuning;

    /// Радиус и класс шума из поставляемого `noise.toml`.
    fn heard(event: NoiseEvent) -> (Option<f32>, Option<NoiseThreat>) {
        let t = tuning();
        (t.noise.event_radius(event), t.noise.threat_of(event))
    }

    fn released(release: Release) -> NoiseEvent {
        release_noise(release, &tuning())
    }

    fn fallen(kind: DownKind, height: f32, carriage: Carriage) -> DownKind {
        body_after_fall(kind, height, carriage, &tuning())
    }

    fn alone(height: f32) -> DownKind {
        fallen(DownKind::KnockOut, height, Carriage::Alone)
    }

    fn carried(height: f32) -> DownKind {
        fallen(DownKind::KnockOut, height, Carriage::OnShoulders)
    }

    /// п. 1: положить тихо — минорный 1,5 м, на пол и на уступ.
    #[test]
    fn soft_drop_is_quiet_minor() {
        let noise = released(Release::Lowered { into_water: false });
        assert_eq!(noise, NoiseEvent::BodyDropSoft);
        assert_eq!(heard(noise), (Some(1.5), Some(NoiseThreat::Minor)));
    }

    /// п. 2: бросить — мажорный 6 м; бросок в воду — так же (вода шум броска не меняет).
    #[test]
    fn thrown_body_is_major_noise() {
        let noise = released(Release::Thrown { fall_height: 0.0 });
        assert_eq!(noise, NoiseEvent::BodyThrow);
        assert_eq!(heard(noise), (Some(6.0), Some(NoiseThreat::Major)));
    }

    /// опустить тело в воду — минорный 3 м (плеск).
    #[test]
    fn body_lowered_into_water_is_minor_noise() {
        let noise = released(Release::Lowered { into_water: true });
        assert_eq!(noise, NoiseEvent::BodyWaterSoft);
        assert_eq!(heard(noise), (Some(3.0), Some(NoiseThreat::Minor)));
    }

    /// п. 2: тело упало с 2 м и выше — мажорный 7 м вместо броска; ниже — бросок.
    #[test]
    fn body_falling_from_2m_is_loud() {
        assert_eq!(
            released(Release::Thrown { fall_height: 1.99 }),
            NoiseEvent::BodyThrow
        );
        let high = released(Release::Thrown { fall_height: 2.0 });
        assert_eq!(high, NoiseEvent::BodyFallHigh);
        assert_eq!(heard(high), (Some(7.0), Some(NoiseThreat::Major)));
        assert_eq!(fall_noise(2.0, &tuning()), Some(NoiseEvent::BodyFallHigh));
    }

    /// п. 2: тело, упавшее само с 0,5–2 м, шумит `body_fall` (2,5 м, тот же звук и класс, что
    /// при устранении); ниже 0,5 м оседает без шума; от 2 м — `body_fall_high`.
    #[test]
    fn short_fall_sounds_like_takedown_body_fall() {
        let t = tuning();
        assert_eq!(fall_noise(0.49, &t), None);
        assert_eq!(fall_noise(0.5, &t), Some(NoiseEvent::BodyFall));
        assert_eq!(fall_noise(1.99, &t), Some(NoiseEvent::BodyFall));
        assert_eq!(fall_noise(2.0, &t), Some(NoiseEvent::BodyFallHigh));
        assert_eq!(
            heard(NoiseEvent::BodyFall),
            (Some(2.5), Some(NoiseThreat::Major))
        );
    }

    /// оглушённый, упавший сам с 3 м и выше, погибает; с 2,99 м — жив.
    #[test]
    fn unconscious_dies_from_3m() {
        assert_eq!(alone(3.0), DownKind::Kill);
        assert_eq!(alone(2.99), DownKind::KnockOut);
    }

    /// в мелкой воде оглушённый не тонет — опущенный в воду остаётся оглушённым, а вода
    /// прячет его.
    #[test]
    fn unconscious_survives_water() {
        assert_eq!(
            released(Release::Lowered { into_water: true }),
            NoiseEvent::BodyWaterSoft
        );
        assert_eq!(alone(0.0), DownKind::KnockOut, "опущен, а не сброшен");
        assert_eq!(body_exposure(Some(HideKind::Water)), 0.0, "в воде спрятан");
    }

    /// п. 6: тело на плечах разделяет падение героя — прыжок с 6 м (выше порога 3 м для тела,
    /// упавшего само) оглушённый переживает; 7,99 м — тоже.
    #[test]
    fn carried_unconscious_survives_6m_jump() {
        let t = tuning();
        assert!(6.0 > t.player.carry.fatal_drop_height, "сам с 6 м погиб бы");
        assert_eq!(alone(6.0), DownKind::Kill);
        assert_eq!(carried(6.0), DownKind::KnockOut);
        assert_eq!(carried(7.99), DownKind::KnockOut);
    }

    /// п. 6: с плечами от `fall_damage.min_height` (8 м) оглушённый погибает — убийство от
    /// падения.
    #[test]
    fn carried_unconscious_dies_from_8m() {
        assert_eq!(tuning().player.fall_damage.min_height, 8.0);
        assert_eq!(carried(8.0), DownKind::Kill);
    }

    /// гибель от падения — убийство героя: вид `Kill`, который считают цель «устранить»
    /// (`Life::Down { kind: Kill, .. }`) и итог.
    #[test]
    fn fatal_drop_counts_as_kill() {
        for kind in [alone(3.0), carried(8.0)] {
            assert_eq!(kind, DownKind::Kill);
            assert_eq!(DownKind::from_code(kind.code()), Some(DownKind::Kill));
        }
    }

    /// Труп остаётся трупом с любой высоты; оглушённые не приходят в себя.
    #[test]
    fn corpse_stays_corpse() {
        for (height, carriage) in [(0.0, Carriage::Alone), (20.0, Carriage::OnShoulders)] {
            assert_eq!(fallen(DownKind::Kill, height, carriage), DownKind::Kill);
        }
        assert_eq!(alone(0.0), DownKind::KnockOut);
    }
}
