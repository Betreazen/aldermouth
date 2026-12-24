//! Восприятие (`perception.toml`): профили наблюдателей и профили целей.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::validate::{Scope, Validate};
use crate::body::BODY_POINTS;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PerceptionTuning {
    /// Профили восприятия наблюдателей (охранник, цель миссии, …).
    pub profiles: BTreeMap<String, PerceptionProfile>,
    /// Профили того, кого видят: игрок, тело.
    pub targets: BTreeMap<String, TargetProfile>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PerceptionProfile {
    pub vision: VisionTuning,
    pub hearing: HearingTuning,
    pub awareness: AwarenessTuning,
}

/// Зрение: ближний широкий конус, дальний узкий конус и «чутьё» вплотную со всех сторон.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VisionTuning {
    pub near_range: f32,
    pub near_half_angle_deg: f32,
    /// Подозрение в секунду при полностью видимой цели в ближнем конусе.
    pub near_gain: f32,
    pub far_range: f32,
    pub far_half_angle_deg: f32,
    /// Подозрение в секунду на ближней границе дальнего конуса; к дальней границе падает до нуля.
    pub far_gain: f32,
    pub peripheral_range: f32,
    pub peripheral_gain: f32,
    /// Широкая периферия: дальность, м. Пока её читает скрипт метрик уровня (окно патруля М18,
    /// изовисты М19); зрение ядра возьмёт её с переносом.
    pub wide_range: f32,
    /// Широкая периферия: полуугол, градусы.
    pub wide_half_angle_deg: f32,
}

impl VisionTuning {
    pub fn max_range(&self) -> f32 {
        self.near_range
            .max(self.far_range)
            .max(self.peripheral_range)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HearingTuning {
    /// Множитель к радиусу слышимости шумов.
    pub sensitivity: f32,
    /// Подозрение, добавляемое шумом интенсивности 1 (у самого источника).
    pub gain: f32,
    /// Потолок подозрения от минорных звуков: шаги сами по себе не доводят до поиска.
    pub minor_cap: f32,
    /// Минорный звук переключает внимание не чаще, чем раз в столько секунд (если не громче прошлого).
    pub refocus_interval: f32,
    /// На сколько секунд минорный звук продлевает идущий поиск (не до полного времени поиска).
    pub minor_search_extension: f32,
    /// Доля `gain`, которую даёт услышанный шум движения героя у самого края радиуса: шаг и
    /// скрежет подката, см. `NoiseEvent::is_hero_movement`. Каждый такой услышанный шум
    /// заметен. К источнику вклад растёт до полного `gain`; прочие шумы — с линейным спадом до нуля.
    /// До поле звалось `footstep_edge_gain`: старое имя в данных — ошибка разбора «unknown
    /// field» (`deny_unknown_fields`).
    pub movement_edge_gain: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AwarenessTuning {
    /// С этого уровня подозрения охранник настораживается и идёт проверять.
    pub suspicious_threshold: f32,
    /// На этом уровне охранник поднимает тревогу.
    pub alert_threshold: f32,
    /// Ниже этого уровня настороженный охранник успокаивается.
    pub calm_threshold: f32,
    /// Сколько секунд после последнего раздражителя подозрение не убывает.
    pub decay_delay: f32,
    /// Скорость убывания подозрения, ед./с.
    pub decay_rate: f32,
    /// Через сколько секунд без визуального контакта тревога переходит в поиск.
    pub lose_target_time: f32,
    /// Длительность поиска, с.
    pub search_duration: f32,
    /// Уровень подозрения после окончания поиска.
    pub post_search_suspicion: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TargetProfile {
    /// Веса точек цели по именам узлов-меток. Сумма весов — полная видимость.
    pub samples: BTreeMap<String, f32>,
    /// Что значит увидеть эту цель.
    pub kind: TargetKind,
    /// Для тел: доля видимости, начиная с которой тело считается обнаруженным.
    pub discovery_visibility: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    /// Нарушитель: зрение копит подозрение.
    Intruder,
    /// Тело: обнаружение сразу запускает поиск и тревогу.
    Body,
}

impl Validate for VisionTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        s.positive("near_range", self.near_range);
        s.angle("near_half_angle_deg", self.near_half_angle_deg, 180.0);
        s.non_negative("near_gain", self.near_gain);
        s.ordered(
            ("near_range", self.near_range),
            ("far_range", self.far_range),
        );
        s.angle("far_half_angle_deg", self.far_half_angle_deg, 180.0);
        s.non_negative("far_gain", self.far_gain);
        s.non_negative("peripheral_range", self.peripheral_range);
        s.non_negative("peripheral_gain", self.peripheral_gain);
        s.non_negative("wide_range", self.wide_range);
        s.angle("wide_half_angle_deg", self.wide_half_angle_deg, 180.0);
    }
}

impl Validate for AwarenessTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        s.unit("calm_threshold", self.calm_threshold);
        s.unit("suspicious_threshold", self.suspicious_threshold);
        s.unit("alert_threshold", self.alert_threshold);
        s.ordered(
            ("calm_threshold", self.calm_threshold),
            ("suspicious_threshold", self.suspicious_threshold),
        );
        s.ordered(
            ("suspicious_threshold", self.suspicious_threshold),
            ("alert_threshold", self.alert_threshold),
        );
        s.non_negative("decay_delay", self.decay_delay);
        s.positive("decay_rate", self.decay_rate);
        s.positive("lose_target_time", self.lose_target_time);
        s.positive("search_duration", self.search_duration);
        s.unit("post_search_suspicion", self.post_search_suspicion);
        // Строго меньше: иначе по окончании поиска охранник сразу начнёт новый поиск и не успокоится.
        s.less(
            ("post_search_suspicion", self.post_search_suspicion),
            ("alert_threshold", self.alert_threshold),
        );
    }
}

impl Validate for PerceptionTuning {
    fn validate(&self, s: &mut Scope<'_>) {
        if self.profiles.is_empty() {
            s.fail("profiles", "нужен хотя бы один профиль");
        }
        for (id, p) in &self.profiles {
            let mut sp = s.scope(&format!("profiles.{id}"));
            p.vision.validate(&mut sp.scope("vision"));
            let mut sh = sp.scope("hearing");
            sh.non_negative("sensitivity", p.hearing.sensitivity);
            sh.non_negative("gain", p.hearing.gain);
            sh.unit("minor_cap", p.hearing.minor_cap);
            sh.less(
                ("minor_cap", p.hearing.minor_cap),
                ("awareness.alert_threshold", p.awareness.alert_threshold),
            );
            sh.non_negative("refocus_interval", p.hearing.refocus_interval);
            sh.non_negative("minor_search_extension", p.hearing.minor_search_extension);
            sh.up_to("movement_edge_gain", p.hearing.movement_edge_gain, 1.0);
            p.awareness.validate(&mut sp.scope("awareness"));
        }
        for (id, t) in &self.targets {
            let mut st = s.scope(&format!("targets.{id}"));
            if t.samples.is_empty() {
                st.fail("samples", "нужна хотя бы одна точка");
            } else if t.kind == TargetKind::Body {
                for point in BODY_POINTS
                    .into_iter()
                    .filter(|p| !t.samples.contains_key(*p))
                {
                    st.fail(
                        "samples",
                        format!(
                            "нет точки «{point}» — у тела три точки: {}",
                            BODY_POINTS.join(", ")
                        ),
                    );
                }
            }
            for (name, weight) in &t.samples {
                st.positive(&format!("samples.{name}"), *weight);
            }
            st.unit("discovery_visibility", t.discovery_visibility);
        }
    }
}
