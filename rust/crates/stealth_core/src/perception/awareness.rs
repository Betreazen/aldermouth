//! Модель осведомлённости наблюдателя: шкала подозрения и состояние тревоги.
//!
//! Модель отвечает только на вопрос «что охранник знает и насколько уверен». Что он при этом делает
//! (идёт проверять, бежит, ищет), решает [`crate::ai::brain`].
//!
//! Принципы, которые держат стелс честным:
//! - подозрение растёт быстро, а падает медленно и только после паузы;
//! - звук не переводит сразу в тревогу: максимум в поиск у источника;
//! - минорный звук (шаги) — «что-то»: подозрение не выше `minor_cap`, внимание переключается не
//!   чаще `refocus_interval`, поэтому охранник не «ведёт» игрока по шагам, как радар;
//! - тревога (`Alerted`) значит «вижу нарушителя или только что видел».

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::config::{AwarenessTuning, HearingTuning};
use crate::noise::NoiseThreat;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AwarenessState {
    /// Спокоен, занят своим делом.
    Unaware,
    /// Что-то заметил или услышал, идёт проверить.
    Suspicious,
    /// Видит нарушителя (или потерял его из виду совсем недавно).
    Alerted,
    /// Знает, что нарушитель где-то рядом, обыскивает местность.
    Searching,
}

impl AwarenessState {
    /// Числовой код для передачи в Godot. Порядок стабилен: на него опираются сцены и HUD.
    pub const fn code(self) -> i64 {
        match self {
            Self::Unaware => 0,
            Self::Suspicious => 1,
            Self::Alerted => 2,
            Self::Searching => 3,
        }
    }

    /// Состояние по коду из Godot. `None` — неизвестный код.
    pub const fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Unaware),
            1 => Some(Self::Suspicious),
            2 => Some(Self::Alerted),
            3 => Some(Self::Searching),
            _ => None,
        }
    }
}

/// Раздражитель за один шаг обновления.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Stimulus {
    /// Видит нарушителя. `rate` — подозрение в секунду (см. [`crate::vision::sight_rate`]).
    Sight { rate: f32, position: Vec3 },
    /// Услышал подозрительный звук. `amount` — разовая прибавка подозрения.
    Sound {
        amount: f32,
        position: Vec3,
        threat: NoiseThreat,
    },
    /// Союзник кричит «тревога» и указывает место.
    Alarm { position: Vec3 },
    /// Нашёл тело.
    BodyFound { position: Vec3 },
}

/// Снимок состояния для чтения поведением, HUD и отладкой.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AwarenessSnapshot {
    pub state: AwarenessState,
    pub suspicion: f32,
    /// Куда направлено внимание: место звука, последняя известная позиция нарушителя.
    pub focus: Option<Vec3>,
    /// Растёт, когда появилось новое место для проверки. Поведение сравнивает со своим значением.
    pub focus_revision: u32,
    /// Растёт при событиях, о которых охранник должен крикнуть союзникам.
    pub alarm_revision: u32,
    /// Видел ли нарушителя в последнем обновлении.
    pub sees_intruder: bool,
    pub time_in_state: f32,
}

/// Переход между состояниями, случившийся за обновление.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition {
    pub from: AwarenessState,
    pub to: AwarenessState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AwarenessModel {
    state: AwarenessState,
    suspicion: f32,
    focus: Option<Vec3>,
    focus_revision: u32,
    alarm_revision: u32,
    sees_intruder: bool,
    since_stimulus: f32,
    since_sight: f32,
    search_left: f32,
    /// Секунд с тех пор, как звук в последний раз переключил внимание.
    since_sound_focus: f32,
    /// Прибавка подозрения от звука, который в последний раз переключил внимание.
    last_sound_amount: f32,
    time_in_state: f32,
}

impl Default for AwarenessModel {
    fn default() -> Self {
        Self::new()
    }
}

impl AwarenessModel {
    pub const fn new() -> Self {
        Self {
            state: AwarenessState::Unaware,
            suspicion: 0.0,
            focus: None,
            focus_revision: 0,
            alarm_revision: 0,
            sees_intruder: false,
            since_stimulus: f32::INFINITY,
            since_sight: f32::INFINITY,
            search_left: 0.0,
            since_sound_focus: f32::INFINITY,
            last_sound_amount: 0.0,
            time_in_state: 0.0,
        }
    }

    pub fn snapshot(&self) -> AwarenessSnapshot {
        AwarenessSnapshot {
            state: self.state,
            suspicion: self.suspicion,
            focus: self.focus,
            focus_revision: self.focus_revision,
            alarm_revision: self.alarm_revision,
            sees_intruder: self.sees_intruder,
            time_in_state: self.time_in_state,
        }
    }

    /// Обновляет модель на `dt` секунд с раздражителями, собранными за этот промежуток.
    /// `h` — слух наблюдателя: правила минорных звуков.
    pub fn update(
        &mut self,
        t: &AwarenessTuning,
        h: &HearingTuning,
        dt: f32,
        stimuli: &[Stimulus],
    ) -> Option<Transition> {
        let before = self.state;
        self.time_in_state += dt;
        self.since_stimulus += dt;
        self.since_sound_focus += dt;
        self.sees_intruder = false;

        for stimulus in stimuli {
            self.absorb(t, h, dt, *stimulus);
        }

        if self.sees_intruder {
            self.since_sight = 0.0;
        } else {
            self.since_sight += dt;
        }

        self.decay(t, dt);
        self.advance_state(t, dt);

        (self.state != before).then_some(Transition {
            from: before,
            to: self.state,
        })
    }

    fn absorb(&mut self, t: &AwarenessTuning, h: &HearingTuning, dt: f32, stimulus: Stimulus) {
        match stimulus {
            Stimulus::Sight { rate, position } => {
                // Цель с нулевой заметностью не считается раздражителем и не держит подозрение.
                if rate <= 0.0 {
                    return;
                }
                self.since_stimulus = 0.0;
                self.sees_intruder = true;
                self.suspicion = (self.suspicion + rate * dt).min(1.0);
                // Во время тревоги фокус следует за нарушителем непрерывно и не считается новым местом.
                if self.state != AwarenessState::Alerted {
                    self.set_focus(position);
                } else {
                    self.focus = Some(position);
                }
            }
            Stimulus::Sound {
                amount,
                position,
                threat,
            } => {
                self.since_stimulus = 0.0;
                self.hear(t, h, amount, position, threat);
            }
            Stimulus::Alarm { position } => {
                self.since_stimulus = 0.0;
                self.begin_search(t, position);
            }
            Stimulus::BodyFound { position } => {
                self.since_stimulus = 0.0;
                self.begin_search(t, position);
                self.alarm_revision = self.alarm_revision.wrapping_add(1);
            }
        }
    }

    /// Звук сам по себе не доводит до тревоги (потолок — порог тревоги, у минорного — `minor_cap`),
    /// но и не снижает подозрение, набранное зрением.
    fn hear(
        &mut self,
        t: &AwarenessTuning,
        h: &HearingTuning,
        amount: f32,
        position: Vec3,
        threat: NoiseThreat,
    ) {
        let minor = threat == NoiseThreat::Minor;
        let ceiling = if minor {
            h.minor_cap.min(t.alert_threshold)
        } else {
            t.alert_threshold
        };
        self.suspicion = self.suspicion.max((self.suspicion + amount).min(ceiling));

        // Минорный звук переключает внимание не чаще refocus_interval, если он не громче прошлого:
        // охранник оборачивается на шаги, но не следит за ними, как радар.
        let may_refocus = !minor
            || self.focus.is_none()
            || self.since_sound_focus >= h.refocus_interval
            || amount > self.last_sound_amount;
        if self.state != AwarenessState::Alerted && may_refocus {
            self.set_focus(position);
            self.since_sound_focus = 0.0;
            self.last_sound_amount = amount;
        }

        // Свежая зацепка во время поиска продлевает поиск: мажорная — до полного времени, минорная —
        // на minor_search_extension.
        if self.state == AwarenessState::Searching {
            self.search_left = if minor {
                (self.search_left + h.minor_search_extension).min(t.search_duration)
            } else {
                self.search_left.max(t.search_duration)
            };
        }
    }

    fn set_focus(&mut self, position: Vec3) {
        self.focus = Some(position);
        self.focus_revision = self.focus_revision.wrapping_add(1);
    }

    fn begin_search(&mut self, t: &AwarenessTuning, position: Vec3) {
        if self.state == AwarenessState::Alerted {
            return;
        }
        self.set_focus(position);
        self.suspicion = self.suspicion.max(t.alert_threshold);
        self.search_left = t.search_duration;
        self.enter(AwarenessState::Searching);
    }

    fn decay(&mut self, t: &AwarenessTuning, dt: f32) {
        let calm_states = matches!(
            self.state,
            AwarenessState::Unaware | AwarenessState::Suspicious
        );
        if calm_states && self.since_stimulus > t.decay_delay {
            self.suspicion = (self.suspicion - t.decay_rate * dt).max(0.0);
        }
    }

    fn advance_state(&mut self, t: &AwarenessTuning, dt: f32) {
        use AwarenessState::*;

        if self.sees_intruder && self.suspicion >= t.alert_threshold {
            if self.state != Alerted {
                self.alarm_revision = self.alarm_revision.wrapping_add(1);
            }
            self.enter(Alerted);
            return;
        }

        match self.state {
            Unaware | Suspicious if self.suspicion >= t.alert_threshold => {
                // Очень громко или очень долго подозрительно, но нарушителя не видно: обыскать.
                self.search_left = t.search_duration;
                self.enter(Searching);
            }
            Unaware if self.suspicion >= t.suspicious_threshold => self.enter(Suspicious),
            Suspicious if self.suspicion < t.calm_threshold => {
                self.focus = None;
                self.enter(Unaware);
            }
            Alerted if self.since_sight >= t.lose_target_time => {
                self.search_left = t.search_duration;
                self.enter(Searching);
            }
            Searching => {
                self.search_left -= dt;
                if self.search_left <= 0.0 {
                    self.suspicion = t.post_search_suspicion;
                    self.since_stimulus = 0.0;
                    self.enter(Suspicious);
                }
            }
            Unaware | Suspicious | Alerted => {}
        }
    }

    fn enter(&mut self, state: AwarenessState) {
        if self.state != state {
            self.state = state;
            self.time_in_state = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AwarenessState::*;

    fn t() -> AwarenessTuning {
        AwarenessTuning {
            suspicious_threshold: 0.25,
            alert_threshold: 1.0,
            calm_threshold: 0.05,
            decay_delay: 1.0,
            decay_rate: 0.5,
            lose_target_time: 2.0,
            search_duration: 5.0,
            post_search_suspicion: 0.4,
        }
    }

    fn h() -> HearingTuning {
        HearingTuning {
            sensitivity: 1.0,
            gain: 0.5,
            minor_cap: 0.6,
            refocus_interval: 1.5,
            minor_search_extension: 2.0,
            movement_edge_gain: 0.6,
        }
    }

    const DT: f32 = 0.1;

    fn run(m: &mut AwarenessModel, seconds: f32, stimuli: &[Stimulus]) {
        let steps = (seconds / DT).round() as usize;
        for _ in 0..steps {
            m.update(&t(), &h(), DT, stimuli);
        }
    }

    fn sight(rate: f32) -> Stimulus {
        Stimulus::Sight {
            rate,
            position: Vec3::new(1.0, 0.0, 1.0),
        }
    }

    #[test]
    fn brief_glimpse_only_makes_suspicious() {
        let mut m = AwarenessModel::new();
        run(&mut m, 0.3, &[sight(1.0)]);
        assert_eq!(m.snapshot().state, Suspicious);
    }

    #[test]
    fn sustained_sight_raises_alert_and_alarm() {
        let mut m = AwarenessModel::new();
        run(&mut m, 1.2, &[sight(1.0)]);
        let s = m.snapshot();
        assert_eq!(s.state, Alerted);
        assert!(s.sees_intruder);
        assert_eq!(s.alarm_revision, 1);
    }

    #[test]
    fn losing_sight_turns_alert_into_search_then_suspicion() {
        let mut m = AwarenessModel::new();
        run(&mut m, 1.2, &[sight(1.0)]);
        run(&mut m, 2.1, &[]);
        assert_eq!(m.snapshot().state, Searching);
        run(&mut m, 5.1, &[]);
        let s = m.snapshot();
        assert_eq!(s.state, Suspicious);
        assert!((s.suspicion - 0.4).abs() < 1e-5);
    }

    #[test]
    fn suspicion_decays_back_to_calm_after_delay() {
        let mut m = AwarenessModel::new();
        run(&mut m, 0.3, &[sight(1.0)]);
        assert_eq!(m.snapshot().state, Suspicious);
        run(&mut m, 0.9, &[]);
        assert_eq!(
            m.snapshot().state,
            Suspicious,
            "до паузы подозрение не падает"
        );
        run(&mut m, 2.0, &[]);
        assert_eq!(m.snapshot().state, Unaware);
        assert!(m.snapshot().focus.is_none());
    }

    #[test]
    fn loud_sound_never_alerts_directly() {
        let mut m = AwarenessModel::new();
        let sound = Stimulus::Sound {
            amount: 5.0,
            position: Vec3::X,
            threat: NoiseThreat::Major,
        };
        m.update(&t(), &h(), DT, &[sound]);
        let s = m.snapshot();
        assert_eq!(s.state, Searching);
        assert_eq!(s.focus, Some(Vec3::X));
    }

    #[test]
    fn quiet_sound_makes_suspicious_and_moves_focus() {
        let mut m = AwarenessModel::new();
        m.update(
            &t(),
            &h(),
            DT,
            &[Stimulus::Sound {
                amount: 0.3,
                position: Vec3::Z,
                threat: NoiseThreat::Minor,
            }],
        );
        let s = m.snapshot();
        assert_eq!(s.state, Suspicious);
        assert_eq!(s.focus, Some(Vec3::Z));
        assert_eq!(s.focus_revision, 1);
    }

    #[test]
    fn body_found_starts_search_and_alarm() {
        let mut m = AwarenessModel::new();
        m.update(&t(), &h(), DT, &[Stimulus::BodyFound { position: Vec3::Y }]);
        let s = m.snapshot();
        assert_eq!(s.state, Searching);
        assert_eq!(s.alarm_revision, 1);
    }

    #[test]
    fn alarm_from_ally_does_not_count_as_own_alarm() {
        let mut m = AwarenessModel::new();
        m.update(&t(), &h(), DT, &[Stimulus::Alarm { position: Vec3::Y }]);
        let s = m.snapshot();
        assert_eq!(s.state, Searching);
        assert_eq!(
            s.alarm_revision, 0,
            "иначе охранники будут перекрикивать друг друга бесконечно"
        );
    }

    #[test]
    fn spotting_during_search_realerts_quickly() {
        let mut m = AwarenessModel::new();
        m.update(&t(), &h(), DT, &[Stimulus::Alarm { position: Vec3::Y }]);
        m.update(&t(), &h(), DT, &[sight(0.5)]);
        assert_eq!(m.snapshot().state, Alerted);
    }

    #[test]
    fn invisible_target_does_not_hold_suspicion() {
        let mut m = AwarenessModel::new();
        run(&mut m, 0.3, &[sight(1.0)]);
        run(&mut m, 6.0, &[sight(0.0)]);
        assert_eq!(m.snapshot().state, Unaware);
    }

    #[test]
    fn transition_is_reported_once() {
        let mut m = AwarenessModel::new();
        let tr = m.update(
            &t(),
            &h(),
            DT,
            &[Stimulus::Sound {
                amount: 0.3,
                position: Vec3::Z,
                threat: NoiseThreat::Minor,
            }],
        );
        assert_eq!(
            tr,
            Some(Transition {
                from: Unaware,
                to: Suspicious
            })
        );
        assert_eq!(m.update(&t(), &h(), DT, &[]), None);
    }

    fn minor(amount: f32, position: Vec3) -> Stimulus {
        Stimulus::Sound {
            amount,
            position,
            threat: NoiseThreat::Minor,
        }
    }

    #[test]
    fn footsteps_alone_never_start_a_search() {
        let mut m = AwarenessModel::new();
        run(&mut m, 10.0, &[minor(0.4, Vec3::X)]);
        let s = m.snapshot();
        assert_eq!(s.state, Suspicious);
        assert!(s.suspicion <= h().minor_cap + 1e-6, "{}", s.suspicion);
    }

    #[test]
    fn minor_sounds_do_not_track_the_player_like_radar() {
        let mut m = AwarenessModel::new();
        m.update(&t(), &h(), DT, &[minor(0.3, Vec3::X)]);
        let first = m.snapshot().focus_revision;
        run(&mut m, 0.5, &[]);
        m.update(&t(), &h(), DT, &[minor(0.2, Vec3::Z)]);
        assert_eq!(
            m.snapshot().focus,
            Some(Vec3::X),
            "тихий шаг рядом не уводит внимание"
        );
        assert_eq!(m.snapshot().focus_revision, first);

        m.update(&t(), &h(), DT, &[minor(0.5, Vec3::Y)]);
        assert_eq!(
            m.snapshot().focus,
            Some(Vec3::Y),
            "громче прошлого — оборачивается"
        );

        run(&mut m, h().refocus_interval + 0.1, &[]);
        m.update(&t(), &h(), DT, &[minor(0.1, Vec3::Z)]);
        assert_eq!(
            m.snapshot().focus,
            Some(Vec3::Z),
            "после паузы — снова на звук"
        );
    }

    /// Поиск по крику союзника, почти закончившийся, и звук класса `threat` в этот момент.
    fn search_left_after_late_sound(threat: NoiseThreat) -> AwarenessState {
        let mut m = AwarenessModel::new();
        m.update(&t(), &h(), DT, &[Stimulus::Alarm { position: Vec3::Y }]);
        run(&mut m, t().search_duration - 1.0, &[]);
        let sound = Stimulus::Sound {
            amount: 0.1,
            position: Vec3::Y,
            threat,
        };
        m.update(&t(), &h(), DT, &[sound]);
        run(&mut m, h().minor_search_extension + 1.2, &[]);
        m.snapshot().state
    }

    #[test]
    fn minor_sound_extends_search_only_a_little() {
        assert_eq!(search_left_after_late_sound(NoiseThreat::Major), Searching);
        assert_ne!(search_left_after_late_sound(NoiseThreat::Minor), Searching);
    }
}
