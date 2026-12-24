//! Общие помощники тестов: поставляемые настройки и простой мир из коробок.

use std::path::PathBuf;

use glam::Vec3;

use crate::config::GameTuning;
use crate::traversal::{BodyShape, LineChannel, RayHit, SpatialQuery};

/// Каталог настроек, которые реально поставляются с игрой.
pub fn shipped_tuning_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../game/data/tuning")
}

/// Настройки игры из поставляемых файлов. Тесты ядра проверяют поведение на реальных числах.
pub fn tuning() -> GameTuning {
    GameTuning::load_dir(&shipped_tuning_dir())
        .unwrap_or_else(|e| panic!("поставляемые настройки не загрузились: {e}"))
}

/// Мир из осе-ориентированных коробок для проверки перемещений.
#[derive(Debug, Clone, Default)]
pub struct BoxWorld {
    boxes: Vec<(Vec3, Vec3)>,
}

impl BoxWorld {
    pub fn with_box(mut self, min: Vec3, max: Vec3) -> Self {
        self.boxes.push((min, max));
        self
    }

    fn contains(min: Vec3, max: Vec3, p: Vec3) -> bool {
        p.cmpgt(min).all() && p.cmplt(max).all()
    }

    /// Пересечение отрезка с коробкой методом плит: доля пути и нормаль грани входа.
    fn intersect(min: Vec3, max: Vec3, from: Vec3, dir: Vec3) -> Option<(f32, Vec3)> {
        let mut t_enter = 0.0_f32;
        let mut t_exit = 1.0_f32;
        let mut normal = Vec3::ZERO;
        for axis in 0..3 {
            let (o, d, lo, hi) = (from[axis], dir[axis], min[axis], max[axis]);
            if d.abs() < 1e-9 {
                if o < lo || o > hi {
                    return None;
                }
                continue;
            }
            let (mut t0, mut t1) = ((lo - o) / d, (hi - o) / d);
            let mut n = Vec3::ZERO;
            n[axis] = -d.signum();
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            if t0 > t_enter {
                t_enter = t0;
                normal = n;
            }
            t_exit = t_exit.min(t1);
            if t_enter > t_exit {
                return None;
            }
        }
        (normal != Vec3::ZERO).then_some((t_enter, normal))
    }
}

impl SpatialQuery for BoxWorld {
    fn cast_ray(&self, from: Vec3, to: Vec3) -> Option<RayHit> {
        let dir = to - from;
        self.boxes
            .iter()
            .filter(|(min, max)| !Self::contains(*min, *max, from))
            .filter_map(|(min, max)| Self::intersect(*min, *max, from, dir))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(t, normal)| RayHit {
                point: from + dir * t,
                normal,
            })
    }

    fn body_fits(&self, feet: Vec3, body: BodyShape) -> bool {
        let lo = feet - Vec3::new(body.radius, 0.0, body.radius);
        let hi = feet + Vec3::new(body.radius, body.height, body.radius);
        !self
            .boxes
            .iter()
            .any(|(min, max)| lo.cmplt(*max).all() && hi.cmpgt(*min).all())
    }

    /// Коробки перекрывают все каналы одинаково.
    fn line_blocked(&self, from: Vec3, to: Vec3, _channel: LineChannel) -> bool {
        self.cast_ray(from, to).is_some()
    }
}

#[test]
fn box_world_blocks_lines_through_boxes_on_every_channel() {
    let world = BoxWorld::default().with_box(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 2.0, 1.0));
    for channel in [LineChannel::Vision, LineChannel::Hearing] {
        let through =
            world.line_blocked(Vec3::new(-3.0, 1.0, 0.0), Vec3::new(3.0, 1.0, 0.0), channel);
        let over = world.line_blocked(Vec3::new(-3.0, 3.0, 0.0), Vec3::new(3.0, 3.0, 0.0), channel);
        assert!(through, "сквозь коробку перекрыто ({channel:?})");
        assert!(!over, "над коробкой свободно ({channel:?})");
    }
}
