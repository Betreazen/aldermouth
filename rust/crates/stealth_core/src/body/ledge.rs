//! Уступ для укладки тела (п. 7): ящик, ниша, борт лодки. Площадку перед героем меряет
//! движок, правило «можно ли положить сюда» — здесь. Пол подходит всегда, это правило — для
//! уступа.

use crate::config::GameTuning;

/// Площадка перед героем, как её измерил движок по направлению взгляда.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LedgeSpot {
    /// Высота площадки над полом под ступнями героя, м.
    pub height: f32,
    /// Глубина площадки по взгляду от переднего края, м.
    pub depth: f32,
    /// Свободно вдоль края слева и справа от точки укладки, м.
    pub free_left: f32,
    pub free_right: f32,
    /// По горизонтали от оси героя до переднего края площадки по взгляду, м.
    pub edge_distance: f32,
}

/// Можно ли положить тело на эту площадку: высота в `[carry.ledge_min_height,
/// carry.ledge_max_height]`, глубина не меньше `carry.ledge_min_depth`, с каждой стороны свободно не
/// меньше `carry.ledge_side_clearance`, а передний край не дальше, чем герой дотягивается при
/// подъёме на уступ (`body.radius + abilities.mantle.forward_reach`). Полная длина тела не нужна:
/// тело может свисать с краёв, ящик 1 × 1 м подходит.
pub fn can_lay_on_ledge(spot: &LedgeSpot, t: &GameTuning) -> bool {
    let c = &t.player.carry;
    let reach = t.player.body.radius + t.abilities.mantle.forward_reach;
    (c.ledge_min_height..=c.ledge_max_height).contains(&spot.height)
        && spot.depth >= c.ledge_min_depth
        // По отдельности: `f32::min` вернул бы второе число вместо NaN.
        && spot.free_left >= c.ledge_side_clearance
        && spot.free_right >= c.ledge_side_clearance
        && spot.edge_distance <= reach
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::tuning;

    /// Ящик 1 × 1 м высотой 1 м вплотную перед героем: точка укладки — середина ближней грани.
    const CRATE: LedgeSpot = LedgeSpot {
        height: 1.0,
        depth: 1.0,
        free_left: 0.5,
        free_right: 0.5,
        edge_distance: 0.5,
    };

    fn fits(spot: LedgeSpot) -> bool {
        can_lay_on_ledge(&spot, &tuning())
    }

    #[test]
    fn crate_1x1_fits() {
        assert!(fits(CRATE));
    }

    /// Границы высоты включены: 0,3 и 1,7 м подходят, 0,29 и 1,71 — нет.
    #[test]
    fn height_limits_are_inclusive() {
        assert!(fits(LedgeSpot {
            height: 0.3,
            ..CRATE
        }));
        assert!(fits(LedgeSpot {
            height: 1.7,
            ..CRATE
        }));
    }

    #[test]
    fn too_low_0_29() {
        assert!(!fits(LedgeSpot {
            height: 0.29,
            ..CRATE
        }));
    }

    #[test]
    fn too_high_1_71() {
        assert!(!fits(LedgeSpot {
            height: 1.71,
            ..CRATE
        }));
    }

    /// Глубина от 0,75 м: 0,75 подходит, 0,74 — мелко.
    #[test]
    fn too_shallow_0_74() {
        assert!(fits(LedgeSpot {
            depth: 0.75,
            ..CRATE
        }));
        assert!(!fits(LedgeSpot {
            depth: 0.74,
            ..CRATE
        }));
    }

    /// Сбоку свободно по 0,25 м с каждой стороны.
    #[test]
    fn side_blocked_0_24() {
        assert!(fits(LedgeSpot {
            free_left: 0.25,
            free_right: 0.25,
            ..CRATE
        }));
        assert!(!fits(LedgeSpot {
            free_left: 0.24,
            ..CRATE
        }));
        assert!(!fits(LedgeSpot {
            free_right: 0.24,
            ..CRATE
        }));
    }

    /// Неизмеренный зазор (NaN) — не «свободно»: укладки нет, с какой бы стороны он ни был.
    #[test]
    fn nan_side_gap_does_not_fit() {
        assert!(!fits(LedgeSpot {
            free_left: f32::NAN,
            ..CRATE
        }));
        assert!(!fits(LedgeSpot {
            free_right: f32::NAN,
            ..CRATE
        }));
    }

    /// Дотянуться дальше, чем при подъёме на уступ, нельзя: край в `радиус + forward_reach`
    /// (0,4 + 0,7 м) подходит, на сантиметр дальше — нет.
    #[test]
    fn too_far() {
        let t = tuning();
        let reach = t.player.body.radius + t.abilities.mantle.forward_reach;
        assert!(fits(LedgeSpot {
            edge_distance: reach,
            ..CRATE
        }));
        assert!(!fits(LedgeSpot {
            edge_distance: reach + 0.01,
            ..CRATE
        }));
    }
}
