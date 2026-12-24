//! Шум (`noise.toml`): распространение, шаги, подкат, приземление, события, классы угрозы и
//! профили маскирующих источников.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::validate::{Scope, Validate};
use crate::noise::{self, NoiseEvent, NoiseThreat};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NoiseTuning {
    pub propagation: PropagationTuning,
    pub footsteps: FootstepTuning,
    pub slide: SlideNoiseTuning,
    pub landing: LandingTuning,
    /// Радиусы дискретных событий по ключу [`NoiseEvent::key`]: тихое убийство, прибытие
    /// телепорта, крик тревоги, …
    pub events: BTreeMap<String, f32>,
    /// Класс угрозы каждого подозрительного шума по ключу [`NoiseEvent::key`].
    pub threat: BTreeMap<String, NoiseThreat>,
    /// Профили маскирующих источников по имени: на них ссылается
    /// `placement.toml [[masking_sources]].profile`.
    pub masking: BTreeMap<String, MaskingProfile>,
}

impl NoiseTuning {
    /// Радиус события из `[events]`. `None` у шумов тела (их радиус считает модель игрока).
    pub fn event_radius(&self, event: NoiseEvent) -> Option<f32> {
        self.events.get(event.key()).copied()
    }

    /// Класс угрозы из `[threat]`. В проверенных настройках есть у каждого подозрительного вида.
    pub fn threat_of(&self, event: NoiseEvent) -> Option<NoiseThreat> {
        self.threat.get(event.key()).copied()
    }
}

/// Маскирующий источник: цикл «предупреждение → звук → тишина». Пока звучит, минорный шум игрока в
/// радиусе глушится (правило — в ядре).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MaskingProfile {
    /// Предупреждение перед звуком, с: игрок успевает приготовиться.
    pub warning_time: f32,
    /// Сколько длится звук, с.
    pub active_time: f32,
    /// Паузы тишины между звуками, с: берутся по кругу. Хотя бы одна.
    pub rest_times: Vec<f32>,
    /// Радиус маскировки, м. Форму источника (точка, кромка воды) задаёт уровень.
    pub radius: f32,
}

impl Validate for MaskingProfile {
    fn validate(&self, s: &mut Scope<'_>) {
        s.positive("warning_time", self.warning_time);
        s.positive("active_time", self.active_time);
        s.positive("radius", self.radius);
        if self.rest_times.is_empty() {
            s.fail("rest_times", "нужна хотя бы одна пауза");
        }
        for (i, &rest) in self.rest_times.iter().enumerate() {
            s.positive(&format!("rest_times[{i}]"), rest);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PropagationTuning {
    /// Во сколько раз сокращается радиус, если между источником и слушателем стена.
    pub occlusion_factor: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FootstepTuning {
    /// Доля скорости ходьбы, ниже которой игрок считается стоящим (шагов нет).
    pub min_speed_ratio: f32,
    pub slow_walk_stride: f32,
    pub walk_stride: f32,
    pub run_stride: f32,
    pub crouch_stride: f32,
    pub slow_walk_radius: f32,
    pub walk_radius: f32,
    pub run_radius: f32,
    pub crouch_radius: f32,
    /// С телом радиус шага любой походки умножается на это. Рывка с телом нет.
    pub carry_radius_factor: f32,
    /// Присед с телом: своя база радиуса, м, а не `crouch_radius` × множитель.
    pub carry_crouch_radius: f32,
}

/// Шум подката: первый — в момент начала, дальше — через каждые `interval` метров.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SlideNoiseTuning {
    pub radius: f32,
    /// Путь между шумами подката, м.
    pub interval: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LandingTuning {
    /// Высота падения от вершины полёта (м), начиная с которой приземление шумит.
    pub min_fall_height: f32,
    /// Радиус шума на метр падения сверх порога.
    pub radius_per_meter: f32,
    pub max_radius: f32,
}

impl Validate for NoiseTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        s.scope("propagation")
            .unit("occlusion_factor", self.propagation.occlusion_factor);
        let f = &self.footsteps;
        let mut sf = s.scope("footsteps");
        sf.unit("min_speed_ratio", f.min_speed_ratio);
        sf.positive("slow_walk_stride", f.slow_walk_stride);
        sf.positive("walk_stride", f.walk_stride);
        sf.positive("run_stride", f.run_stride);
        sf.positive("crouch_stride", f.crouch_stride);
        sf.non_negative("slow_walk_radius", f.slow_walk_radius);
        sf.non_negative("walk_radius", f.walk_radius);
        sf.non_negative("run_radius", f.run_radius);
        sf.non_negative("crouch_radius", f.crouch_radius);
        sf.at_least("carry_radius_factor", f.carry_radius_factor, 1.0);
        sf.non_negative("carry_crouch_radius", f.carry_crouch_radius);
        // Присед с телом не тише приседа без тела.
        sf.ordered(
            ("crouch_radius", f.crouch_radius),
            ("carry_crouch_radius", f.carry_crouch_radius),
        );
        let sd = &self.slide;
        let mut ssd = s.scope("slide");
        ssd.non_negative("radius", sd.radius);
        ssd.positive("interval", sd.interval);
        let l = &self.landing;
        let mut sl = s.scope("landing");
        sl.non_negative("min_fall_height", l.min_fall_height);
        sl.non_negative("radius_per_meter", l.radius_per_meter);
        sl.non_negative("max_radius", l.max_radius);
        for kind in NoiseEvent::ALL.into_iter().filter(|e| e.has_event_radius()) {
            match self.event_radius(kind) {
                Some(r) => s.scope("events").non_negative(kind.key(), r),
                None => s.fail(
                    "events",
                    format!("нет радиуса для события «{}»", kind.key()),
                ),
            }
        }
        for kind in noise::suspicious() {
            if self.threat_of(kind).is_none() {
                s.fail(
                    "threat",
                    format!("нет класса угрозы для шума «{}»", kind.key()),
                );
            }
        }
        for kind in self.threat.keys() {
            if !noise::suspicious().any(|k| k.key() == kind) {
                s.fail("threat", format!("неизвестный шум «{kind}»"));
            }
        }
        for (name, profile) in &self.masking {
            profile.validate(&mut s.scope(&format!("masking.{name}")));
        }
    }
}
