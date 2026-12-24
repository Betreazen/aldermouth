//! Исполнитель распорядка: патруль по маршруту с ожиданием в точках или стояние дома, если
//! маршрута нет. После другой цели — возврат к ближайшей точке маршрута.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::{BrainInput, GuardIntent, GuardMode, PatrolPoint, arrived, idle, near};
use crate::config::BehaviourProfile;

/// На сколько метров впереди по `facing` ставится точка взгляда. Движок поворачивает к точке от
/// своего положения в кадре, а не от позы начала такта; дальняя точка держит направление при
/// сдвиге тела на сантиметры (5 см — меньше 0,3°).
const FACING_LOOK_DISTANCE: f32 = 10.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Routine {
    route: Vec<PatrolPoint>,
    /// Где стоять, если маршрут пуст.
    home: Vec3,
    index: usize,
    /// Сколько ещё стоять в точке, с; `None` — не стоит.
    wait: Option<f32>,
    /// Идёт обратно на маршрут после другой цели.
    returning: bool,
}

impl Routine {
    pub(super) fn new(route: Vec<PatrolPoint>, home: Vec3) -> Self {
        Self {
            route,
            home,
            index: 0,
            wait: None,
            returning: false,
        }
    }

    pub(super) fn mode(&self) -> GuardMode {
        if self.returning {
            GuardMode::Return
        } else {
            GuardMode::Patrol
        }
    }

    /// Распорядок снова выбран после другой цели: идти к ближайшей точке маршрута.
    pub(super) fn resume(&mut self, position: Vec3) {
        self.index = self.nearest_point(position);
        self.wait = None;
        self.returning = true;
    }

    pub(super) fn pursue(&mut self, b: &BehaviourProfile, input: &BrainInput) -> GuardIntent {
        let move_target = self.step(b, input);
        GuardIntent {
            mode: self.mode(),
            move_target,
            speed: b.patrol_speed,
            look_at: self.facing_look(b, input),
            ..idle()
        }
    }

    /// Шаг распорядка: куда идти (`None` — стоять). Стоянка считается с прибытия.
    fn step(&mut self, b: &BehaviourProfile, input: &BrainInput) -> Option<Vec3> {
        let Some(point) = self.route.get(self.index).copied() else {
            self.returning = false;
            return (!arrived(b, input, self.home)).then_some(self.home);
        };

        if let Some(left) = self.wait {
            let left = left - input.dt;
            if left > 0.0 {
                self.wait = Some(left);
                return None;
            }
            self.wait = None;
            self.index = (self.index + 1) % self.route.len();
        } else if arrived(b, input, point.position) {
            self.returning = false;
            self.wait = Some(point.wait);
            return None;
        }

        self.route.get(self.index).map(|p| p.position)
    }

    /// Взгляд по `facing` точки маршрута, пока охранник у этой точки. Обычно это стоянка:
    /// она начинается на кадре прибытия (ближе `arrive_distance`). Дистанция без стоянки нужна
    /// только на кадре ухода к точке, у которой охранник уже стоит: у поста (стоянка кончилась,
    /// цель — своя же точка) и у двух точек маршрута в одном месте (взгляд сразу на `facing`
    /// второй). Флаг движка «дошёл» не в счёт: на кадре ухода он может держаться от прошлой цели.
    /// На подходе и без `facing` — `None`: лицом по ходу. Поворачивает движок со скоростью
    /// `turn_speed` намерения; стоянка от поворота не удлиняется, и при короткой охранник уходит,
    /// не довернув.
    fn facing_look(&self, b: &BehaviourProfile, input: &BrainInput) -> Option<Vec3> {
        let point = self.route.get(self.index)?;
        let dir = point.facing?.try_normalize()?;
        let at_point = self.wait.is_some() || near(b, input.position, point.position);
        at_point.then(|| input.position + Vec3::new(dir.x, 0.0, dir.y) * FACING_LOOK_DISTANCE)
    }

    fn nearest_point(&self, position: Vec3) -> usize {
        self.route
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                a.position
                    .distance_squared(position)
                    .total_cmp(&b.position.distance_squared(position))
            })
            .map_or(0, |(i, _)| i)
    }
}
