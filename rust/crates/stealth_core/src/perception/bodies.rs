//! Тела: когда охранник замечает тело и засчитывает находку.
//!
//! Видимость тела (доля его «площади», [`crate::vision::visible_fraction`]) считает зрение; здесь —
//! правила, что из этого следует.

use std::collections::BTreeSet;

use crate::awareness::AwarenessState;

/// Замечает ли охранник тело в этот такт: в погоне на тела не отвлекаются, и тела должно быть
/// видно не меньше `discovery_visibility` (доля «площади»).
pub fn notices_body(
    observer: AwarenessState,
    seen_fraction: f32,
    discovery_visibility: f32,
) -> bool {
    observer != AwarenessState::Alerted && seen_fraction >= discovery_visibility
}

/// Находка тела: замечено ([`notices_body`]) и ещё не найдено этим охранником. Каждое тело
/// засчитывается один раз; незамеченное не запоминается, его можно найти позже.
pub fn discover_body<Id: Ord>(
    known: &mut BTreeSet<Id>,
    body: Id,
    observer: AwarenessState,
    seen_fraction: f32,
    discovery_visibility: f32,
) -> bool {
    notices_body(observer, seen_fraction, discovery_visibility) && known.insert(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Тело видно целиком при пороге 0,3.
    fn find(known: &mut BTreeSet<i64>, body: i64, observer: AwarenessState) -> bool {
        discover_body(known, body, observer, 1.0, 0.3)
    }

    #[test]
    fn alerted_guard_ignores_bodies() {
        assert!(!notices_body(AwarenessState::Alerted, 1.0, 0.3));
    }

    #[test]
    fn body_needs_enough_visible_area() {
        assert!(!notices_body(AwarenessState::Unaware, 0.29, 0.3));
        assert!(notices_body(AwarenessState::Unaware, 0.3, 0.3));
        assert!(notices_body(AwarenessState::Searching, 0.5, 0.3));
    }

    #[test]
    fn body_is_found_once() {
        let mut known = BTreeSet::new();
        assert!(find(&mut known, 5, AwarenessState::Suspicious));
        assert!(!find(&mut known, 5, AwarenessState::Suspicious));
        assert!(find(&mut known, 6, AwarenessState::Suspicious));
    }

    #[test]
    fn unnoticed_body_is_not_remembered() {
        let mut known = BTreeSet::new();
        assert!(!find(&mut known, 5, AwarenessState::Alerted));
        assert!(known.is_empty());
        assert!(find(&mut known, 5, AwarenessState::Unaware));
    }
}
