//! Бюджет восприятия: какие наблюдатели обновляются на этом кадре.
//!
//! Охраннику не нужно «смотреть» 60 раз в секунду. Планировщик распределяет обновления по кадрам по
//! кругу так, чтобы каждый наблюдатель обновлялся `sensor_update_hz` раз в секунду. Нагрузка ровная
//! и не зависит от частоты кадров.
//!
//! Частота не падает с числом агентов: `max_sensor_updates_per_tick` — не правило,
//! а предохранитель выше худшего случая (80 × 12 / 60 = 16). Если он всё же ограничил план,
//! [`Plan::fuse_tripped`] сообщает об этом, чтобы движок записал дефект, а не замедлял охрану молча.

use serde::{Deserialize, Serialize};

use crate::config::PerceptionBudget;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RoundRobinScheduler {
    cursor: usize,
    credit: f32,
}

/// План кадра.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Индексы наблюдателей для обновления, по кругу.
    pub indices: Vec<usize>,
    /// Сколько обновлений набрал кредит частоты: больше `indices.len()` — сработал предохранитель.
    pub wanted: usize,
}

impl Plan {
    pub fn fuse_tripped(&self) -> bool {
        self.wanted > self.indices.len()
    }
}

impl RoundRobinScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Индексы наблюдателей для обновления на этом кадре.
    pub fn plan(&mut self, budget: &PerceptionBudget, count: usize, dt: f32) -> Vec<usize> {
        self.plan_fused(budget, count, dt).indices
    }

    /// План кадра с признаком срабатывания предохранителя.
    pub fn plan_fused(&mut self, budget: &PerceptionBudget, count: usize, dt: f32) -> Plan {
        if count == 0 {
            self.cursor = 0;
            self.credit = 0.0;
            return Plan {
                indices: Vec::new(),
                wanted: 0,
            };
        }
        let count_f = count as f32;
        self.credit = (self.credit + count_f * budget.sensor_update_hz * dt).min(count_f);
        let allowed = (budget.max_sensor_updates_per_tick as usize).min(count);
        let wanted = self.credit.floor() as usize;
        let n = wanted.min(allowed);
        self.credit -= n as f32;

        let start = self.cursor % count;
        self.cursor = (start + n) % count;
        Plan {
            indices: (0..n).map(|i| (start + i) % count).collect(),
            wanted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(hz: f32, max: u32) -> PerceptionBudget {
        PerceptionBudget {
            sensor_update_hz: hz,
            max_sensor_updates_per_tick: max,
            max_vision_rays_per_tick: u32::MAX,
            max_hearing_rays_per_tick: u32::MAX,
        }
    }

    #[test]
    fn each_sensor_updates_at_target_rate() {
        let mut s = RoundRobinScheduler::new();
        let mut counts = [0usize; 5];
        for _ in 0..60 {
            for i in s.plan(&budget(10.0, 100), 5, 1.0 / 60.0) {
                counts[i] += 1;
            }
        }
        for c in counts {
            assert!(
                (9..=11).contains(&c),
                "за секунду ~10 обновлений, получили {c}"
            );
        }
    }

    #[test]
    fn respects_per_tick_cap() {
        let mut s = RoundRobinScheduler::new();
        let planned = s.plan(&budget(1000.0, 3), 50, 1.0);
        assert_eq!(planned.len(), 3);
    }

    #[test]
    fn empty_world_plans_nothing() {
        let mut s = RoundRobinScheduler::new();
        assert!(s.plan(&budget(10.0, 4), 0, 1.0).is_empty());
    }

    #[test]
    fn fused_plan_reports_when_cap_binds() {
        let mut s = RoundRobinScheduler::new();
        let plan = s.plan_fused(&budget(12.0, 8), 80, 1.0 / 60.0);
        assert_eq!(plan.indices.len(), 8);
        assert_eq!(plan.wanted, 16, "80 × 12 / 60");
        assert!(plan.fuse_tripped());

        let mut s = RoundRobinScheduler::new();
        let plan = s.plan_fused(&budget(12.0, 20), 80, 1.0 / 60.0);
        assert_eq!(plan.indices.len(), 16);
        assert!(
            !plan.fuse_tripped(),
            "потолок выше худшего случая не срабатывает"
        );
    }

    /// до 40 наблюдателей потолок 8 и потолок-предохранитель 20 дают один и тот же план —
    /// поведение демо не меняется. Шаги физики 1/60 и 1/120: за кадр кредит ≤ 40 × 12 × dt ≤ 8, и
    /// потолок 8 не связывает. Шаг длиннее 1/60 (физика ниже 60 Гц) проект не использует.
    #[test]
    fn up_to_forty_sensors_old_cap_and_fuse_plan_alike() {
        for dt in [1.0 / 60.0, 1.0 / 120.0] {
            for count in [1, 2, 4, 17, 40] {
                let mut old = RoundRobinScheduler::new();
                let mut new = RoundRobinScheduler::new();
                for frame in 0..600 {
                    let a = old.plan(&budget(12.0, 8), count, dt);
                    let b = new.plan_fused(&budget(12.0, 20), count, dt);
                    assert_eq!(a, b.indices, "dt {dt}, {count} датчиков, кадр {frame}");
                    assert!(!b.fuse_tripped());
                }
            }
        }
    }
}
