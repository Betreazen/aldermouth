//! Тихое убийство: можно ли его выполнить и кого выбрать.
//!
//! Решение «прощающее»: игрок выбирает момент, а не пиксель.
//! - Кандидат выбирается по конусу взгляда игрока и горизонтальной дистанции, а не по ближайшим
//!   ступням.
//! - Сектор «со спины» шире конуса зрения охранника.
//! - Между грудью игрока и жертвы не должно быть геометрии: через забор не убить.
//! - Нажатие помнится `input_buffer_time`, кандидат держится `grace_time` после потери геометрических
//!   условий (охранник начал поворот), а смена кандидата требует выигрыша `switch_margin`.
//! - По нажатию игрок подтягивается в позу на `pose_distance` от жертвы вдоль линии подхода.
//! - В подкате дальность больше (`slide_engage_distance`): подкат в спину или бок охраннику
//!   открывает убийство раньше. Правило «со спины» и тревога действуют как обычно.
//!
//! Снимки охранников даёт мир ядра (`world::player`, агенты мира), исполняет результат Godot;
//! правила и память выбора — здесь.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::awareness::AwarenessState;
use crate::config::TakedownTuning;
use crate::traversal::{BodyShape, SpatialQuery};

/// Почему тихое убийство невозможно: подсказка в интерфейсе, отказ устранения (событие ядра
/// `TakedownRefused`, метрики испытаний), отладка. Коды — для Godot, порядок стабилен.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TakedownBlock {
    /// Дальше досягаемости по горизонтали (или в досягаемости никого).
    TooFar,
    NotBehind,
    VictimAlerted,
    /// Между грудью игрока и жертвы геометрия: через забор не убить.
    Obstructed,
    /// Тело игрока не помещается в позе убийства.
    NoRoom,
    /// Жертва ближе `engage_distance` по горизонтали и на том же этаже (`attempt_height_delta`), но
    /// перепад высоты ступней больше `max_height_delta`: уступ, лестница. Если жертва ещё
    /// и дальше `engage_distance`, причина — `TooFar`: сначала расстояние, потом высота.
    HeightGap,
}

impl TakedownBlock {
    pub const fn code(self) -> i64 {
        match self {
            Self::TooFar => 1,
            Self::NotBehind => 2,
            Self::VictimAlerted => 3,
            Self::Obstructed => 4,
            Self::NoRoom => 5,
            Self::HeightGap => 6,
        }
    }

    /// Причина по коду из Godot. `None` — неизвестный код.
    pub const fn from_code(code: i64) -> Option<Self> {
        match code {
            1 => Some(Self::TooFar),
            2 => Some(Self::NotBehind),
            3 => Some(Self::VictimAlerted),
            4 => Some(Self::Obstructed),
            5 => Some(Self::NoRoom),
            6 => Some(Self::HeightGap),
            _ => None,
        }
    }
}

/// Одна проверка тихого убийства для одной жертвы — то же правило, по которому идёт выбор
/// (`Assessment::verdict`): досягаемость, луч «грудь — грудь», тревога жертвы, сектор «со спины»,
/// место для позы. Взгляд игрока не учитывается: проверка смотрит на жертву. `index` плана — 0.
///
/// Это проверка **без грейса и буфера**. Исход нажатия решает [`TakedownAssist`]: он держит
/// кандидата `grace_time` после потери геометрии и помнит нажатие `input_buffer_time`. Поэтому
/// `check` (и `Guard.can_be_taken_down_from`, `TakedownSolver.check` в Godot) на время грейса
/// строже исхода нажатия: жертва, которая начала поворачиваться, здесь уже `NotBehind`, а нажатие
/// её ещё устранит.
pub fn check(
    world: &impl SpatialQuery,
    rules: &TakedownRules<'_>,
    attacker: &Attacker,
    victim: &Victim,
) -> Result<TakedownPlan, TakedownBlock> {
    let facing_victim = Attacker {
        look: victim.chest - attacker.chest,
        ..*attacker
    };
    let reach = reach_of(rules.tuning, &facing_victim, victim);
    let (pose_feet, face) = measure(world, rules, &facing_victim, victim, reach).verdict()?;
    Ok(TakedownPlan {
        index: 0,
        pose_feet,
        face,
    })
}

/// Жертва ниже героя: для `HeightGap` это подсказка удара сверху, для жертвы выше —
/// подсказки нет.
pub fn victim_below(attacker: &Attacker, victim: &Victim) -> bool {
    victim.feet.y < attacker.feet.y
}

/// Правило тихого убийства по настройкам: тело игрока стоя и зазор над полом, как у уступов.
pub fn player_rules(tuning: &crate::GameTuning) -> TakedownRules<'_> {
    TakedownRules {
        tuning: &tuning.abilities.takedown,
        body: BodyShape {
            radius: tuning.player.body.radius,
            height: tuning.player.body.stand_height,
        },
        skin: tuning.abilities.ledge.surface_skin,
    }
}

/// Нажатие устранения, которое за время буфера так и не стало планом, при намеченной жертве.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TakedownRefusal {
    /// Намеченная жертва — id из снимка охранников.
    pub victim: i64,
    pub reason: TakedownBlock,
}

/// Настройки и тело игрока, нужные для выбора жертвы.
#[derive(Debug, Clone, Copy)]
pub struct TakedownRules<'a> {
    pub tuning: &'a TakedownTuning,
    /// Капсула игрока: должна помещаться в позе убийства.
    pub body: BodyShape,
    /// Зазор над полом при проверке размещения тела.
    pub skin: f32,
}

/// Игрок: ступни, грудь (откуда виден охранник), горизонтальный взгляд камеры и подкат.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attacker {
    pub feet: Vec3,
    pub chest: Vec3,
    pub look: Vec3,
    /// Игрок в подкате: дальность выбора — `slide_engage_distance`.
    pub sliding: bool,
}

impl Attacker {
    /// Горизонтальная дальность выбора жертвы для этого игрока сейчас.
    fn engage_distance(&self, t: &TakedownTuning) -> f32 {
        if self.sliding {
            t.slide_engage_distance
        } else {
            t.engage_distance
        }
    }
}

/// Снимок охранника. `id` устойчив между кадрами (в Godot — id экземпляра).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Victim {
    pub id: i64,
    pub feet: Vec3,
    pub chest: Vec3,
    pub forward: Vec3,
    pub state: AwarenessState,
}

/// Убийство пора выполнять: игрок подтягивается в `pose_feet` и поворачивается к `face`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TakedownPlan {
    /// Индекс жертвы в массиве этого кадра.
    pub index: usize,
    pub pose_feet: Vec3,
    pub face: Vec3,
}

/// Что показать игроку.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakedownHint {
    None,
    /// Можно убить жертву с этим индексом.
    Ready(usize),
    /// Жертва в конусе взгляда и в досягаемости, но убийство невозможно по причине.
    Blocked(usize, TakedownBlock),
}

impl TakedownHint {
    /// Коды вида подсказки для Godot (`TakedownSolver.HINT_*`, `PlayerReportView.takedown_hint`).
    pub const NONE_CODE: i64 = 0;
    pub const READY_CODE: i64 = 1;
    pub const BLOCKED_CODE: i64 = 2;
}

/// Оценка одной жертвы на этом кадре.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Assessment {
    /// Горизонтальная дальность, перепад высот и конус взгляда игрока.
    in_reach: bool,
    /// Рядом по горизонтали и в конусе, но на другой высоте того же этажа.
    height_gap: bool,
    /// Между грудью игрока и жертвы нет геометрии.
    visible: bool,
    allowed_state: bool,
    behind: bool,
    /// Поза и направление взгляда, если тело в позе помещается.
    pose: Option<(Vec3, Vec3)>,
    /// Меньше — лучше.
    score: f32,
}

impl Assessment {
    /// Правило тихого убийства для одной жертвы, по порядку причин: досягаемость, луч «грудь —
    /// грудь», тревога, «со спины», место для позы. `Ok` — поза и направление взгляда.
    fn verdict(&self) -> Result<(Vec3, Vec3), TakedownBlock> {
        if self.height_gap {
            Err(TakedownBlock::HeightGap)
        } else if !self.in_reach {
            Err(TakedownBlock::TooFar)
        } else if !self.visible {
            Err(TakedownBlock::Obstructed)
        } else if !self.allowed_state {
            Err(TakedownBlock::VictimAlerted)
        } else if !self.behind {
            Err(TakedownBlock::NotBehind)
        } else {
            self.pose.ok_or(TakedownBlock::NoRoom)
        }
    }

    fn ready(&self) -> bool {
        self.verdict().is_ok()
    }

    /// Потеряно только взаимное положение (дальность, перепад высоты, конус, угол со спины):
    /// кандидат может пережить время грейса. Тревога, стена и непомещающаяся поза обрывают сразу,
    /// в тот же кадр.
    fn graceable(&self) -> bool {
        self.visible && self.allowed_state && self.pose.is_some()
    }

    /// Причина подсказки и отказа нажатия: только для жертвы в досягаемости или рядом на другой
    /// высоте; дальних подсказка не называет.
    fn block(&self) -> Option<TakedownBlock> {
        if self.in_reach || self.height_gap {
            self.verdict().err()
        } else {
            None
        }
    }
}

/// Выбор жертвы без памяти: лучший готовый кандидат с оценкой и подсказка.
pub fn select(
    world: &impl SpatialQuery,
    rules: &TakedownRules<'_>,
    attacker: &Attacker,
    victims: &[Victim],
) -> (Option<(usize, f32)>, TakedownHint) {
    let assessments = assess_all(world, rules, attacker, victims, None);
    let best = best_ready(&assessments);
    (best, hint_for(&assessments, best.map(|(i, _)| i)))
}

/// Память выбора между кадрами: гистерезис, грейс и буфер нажатия.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct TakedownAssist {
    current: Option<i64>,
    grace_left: f32,
    buffer_left: f32,
    /// Отказ, который ещё не забрали (`take_refusal`).
    refusal: Option<TakedownRefusal>,
}

impl TakedownAssist {
    pub fn new() -> Self {
        Self::default()
    }

    /// Шаг выбора. `pressed` — нажатие на этом кадре. Возвращает подсказку и план, если пора
    /// выполнять убийство (после плана память сбрасывается). Если буфер нажатия истёк без плана,
    /// отказ с причиной ждёт [`Self::take_refusal`].
    pub fn step(
        &mut self,
        world: &impl SpatialQuery,
        rules: &TakedownRules<'_>,
        attacker: &Attacker,
        victims: &[Victim],
        pressed: bool,
        dt: f32,
    ) -> (TakedownHint, Option<TakedownPlan>) {
        let t = rules.tuning;
        let was_pressed = self.buffer_left > 0.0;
        self.buffer_left = if pressed {
            t.input_buffer_time
        } else {
            (self.buffer_left - dt).max(0.0)
        };

        let current_index = self
            .current
            .and_then(|id| victims.iter().position(|v| v.id == id));
        let assessments = assess_all(world, rules, attacker, victims, current_index);
        let chosen = self.choose(t, &assessments, current_index, dt);
        self.current = chosen.map(|i| victims[i].id);

        let hint = hint_for(&assessments, chosen);
        // Нажатие живо, если буфер был до этого кадра: в кадр истечения план считается так же, как
        // в последний кадр буфера, и готовая жертва не теряется между планом и отказом.
        let armed = pressed || was_pressed;
        let plan = match (chosen, armed) {
            (Some(index), true) => {
                assessments[index]
                    .and_then(|a| a.pose)
                    .map(|(pose_feet, face)| TakedownPlan {
                        index,
                        pose_feet,
                        face,
                    })
            }
            _ => None,
        };
        if plan.is_some() {
            *self = Self::default();
        } else if was_pressed && self.buffer_left <= 0.0 {
            // Одна попытка на окно буфера: отказ — один раз, когда буфер истёк, с причиной
            // на этот момент; без намеченной жертвы нажатие — не попытка.
            self.refusal = refusal_at(rules, attacker, victims, hint);
        }
        (hint, plan)
    }

    /// Отказ нажатия, буфер которого истёк без плана; отдаётся один раз.
    pub fn take_refusal(&mut self) -> Option<TakedownRefusal> {
        self.refusal.take()
    }

    fn choose(
        &mut self,
        t: &TakedownTuning,
        assessments: &[Option<Assessment>],
        current: Option<usize>,
        dt: f32,
    ) -> Option<usize> {
        let best = best_ready(assessments);
        let current_state = current.and_then(|i| assessments[i].map(|a| (i, a)));
        let chosen = match (current_state, best) {
            // Текущий годен: меняем, только если другой заметно лучше.
            (Some((i, a)), Some((b, score))) if a.ready() => {
                if score < a.score - t.switch_margin {
                    Some(b)
                } else {
                    Some(i)
                }
            }
            (Some((i, a)), None) if a.ready() => Some(i),
            // Текущий потерял только геометрию, а замены нет: держится время грейса.
            (Some((i, a)), None) if a.graceable() && self.grace_left - dt > 0.0 => {
                self.grace_left -= dt;
                return Some(i);
            }
            _ => best.map(|(b, _)| b),
        };
        if chosen.is_some() {
            self.grace_left = t.grace_time;
        }
        chosen
    }
}

/// Позиция ступней при подтягивании в позу убийства: ease-out `snap_ease_power` — быстро в начале,
/// мягко в позе.
pub fn approach_point(from: Vec3, pose: Vec3, tuning: &TakedownTuning, progress: f32) -> Vec3 {
    from.lerp(
        pose,
        crate::traversal::ease_out(progress, tuning.snap_ease_power),
    )
}

fn assess_all(
    world: &impl SpatialQuery,
    rules: &TakedownRules<'_>,
    attacker: &Attacker,
    victims: &[Victim],
    always: Option<usize>,
) -> Vec<Option<Assessment>> {
    victims
        .iter()
        .enumerate()
        .map(|(i, v)| assess(world, rules, attacker, v, always == Some(i)))
        .collect()
}

/// Досягаемость жертвы без лучей: дальность, перепад высот и конус взгляда игрока.
#[derive(Debug, Clone, Copy)]
struct Reach {
    in_reach: bool,
    /// Ближе `engage_distance` по горизонтали и в конусе, перепад ступней больше `max_height_delta`,
    /// но не больше `attempt_height_delta`.
    height_gap: bool,
    aim_angle: f32,
    distance: f32,
    engage_distance: f32,
}
impl Reach {
    /// Оценка кандидата: меньше — лучше.
    fn score(&self, t: &TakedownTuning) -> f32 {
        t.aim_score_weight * self.aim_angle / t.aim_half_angle_deg
            + t.distance_score_weight * self.distance / self.engage_distance
    }
}

fn reach_of(t: &TakedownTuning, attacker: &Attacker, victim: &Victim) -> Reach {
    let to_victim = flat(victim.chest - attacker.chest);
    let look = flat(attacker.look).normalize_or_zero();
    let aim_angle = match to_victim.try_normalize() {
        Some(dir) if look != Vec3::ZERO => look.angle_between(dir).to_degrees(),
        _ => 0.0,
    };
    let engage_distance = attacker.engage_distance(t);
    let distance = flat(victim.feet - attacker.feet).length();
    let near = distance <= engage_distance && aim_angle <= t.aim_half_angle_deg;
    let rise = (attacker.feet.y - victim.feet.y).abs();
    Reach {
        in_reach: near && rise <= t.max_height_delta,
        height_gap: near && rise > t.max_height_delta && rise <= t.attempt_height_delta,
        aim_angle,
        distance,
        engage_distance,
    }
}

/// Оценивает жертву. Дальние жертвы (вне досягаемости) пропускаются без лучей, кроме `force`.
fn assess(
    world: &impl SpatialQuery,
    rules: &TakedownRules<'_>,
    attacker: &Attacker,
    victim: &Victim,
    force: bool,
) -> Option<Assessment> {
    let reach = reach_of(rules.tuning, attacker, victim);
    (reach.in_reach || reach.height_gap || force)
        .then(|| measure(world, rules, attacker, victim, reach))
}

/// Полная оценка жертвы: лучи и место для позы.
fn measure(
    world: &impl SpatialQuery,
    rules: &TakedownRules<'_>,
    attacker: &Attacker,
    victim: &Victim,
    reach: Reach,
) -> Assessment {
    let t = rules.tuning;
    Assessment {
        in_reach: reach.in_reach,
        height_gap: reach.height_gap,
        visible: world.cast_ray(attacker.chest, victim.chest).is_none(),
        allowed_state: t.allowed_states.contains(&victim.state),
        behind: is_behind(t, attacker.feet, victim.feet, victim.forward),
        pose: pose_for(world, rules, attacker, victim),
        score: reach.score(t),
    }
}

/// Где встаёт игрок: на `pose_distance` от жертвы вдоль линии подхода, лицом к жертве.
fn pose_for(
    world: &impl SpatialQuery,
    rules: &TakedownRules<'_>,
    attacker: &Attacker,
    victim: &Victim,
) -> Option<(Vec3, Vec3)> {
    let approach = flat(attacker.feet - victim.feet)
        .try_normalize()
        .or_else(|| (-flat(victim.forward)).try_normalize())?;
    let pose = victim.feet + approach * rules.tuning.pose_distance;
    world
        .body_fits(pose + Vec3::Y * rules.skin, rules.body)
        .then_some((pose, -approach))
}

fn best_ready(assessments: &[Option<Assessment>]) -> Option<(usize, f32)> {
    assessments
        .iter()
        .enumerate()
        .filter_map(|(i, a)| a.filter(Assessment::ready).map(|a| (i, a.score)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn hint_for(assessments: &[Option<Assessment>], chosen: Option<usize>) -> TakedownHint {
    if let Some(i) = chosen {
        return TakedownHint::Ready(i);
    }
    assessments
        .iter()
        .enumerate()
        .filter_map(|(i, a)| a.and_then(|a| a.block().map(|b| (i, a.score, b))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(TakedownHint::None, |(i, _, block)| {
            TakedownHint::Blocked(i, block)
        })
}

/// Отказ нажатия на момент, когда буфер истёк, по подсказке этого кадра.
/// - Подсказка «заблокировано» — жертва правила выбора в досягаемости или рядом на другой высоте и
///   её причина (`HeightGap`, `Obstructed`, `VictimAlerted`, `NotBehind`, `NoRoom`). Такая жертва
///   всегда и намеченная.
/// - Готовая жертва — не отказ (план в этот кадр уже посчитан).
/// - В досягаемости никого — `TooFar` для лучшей по той же оценке намеченной жертвы: в конусе
///   прицела, ближе `attempt_reach_factor` дальностей выбора и на том же этаже. Рядом на другой
///   высоте жертва уже в подсказке (`HeightGap`), поэтому здесь она дальше `engage_distance`: при
///   обоих нарушениях — `TooFar`. Намеченной нет — нажатие не попытка, отказа нет.
fn refusal_at(
    rules: &TakedownRules<'_>,
    attacker: &Attacker,
    victims: &[Victim],
    hint: TakedownHint,
) -> Option<TakedownRefusal> {
    match hint {
        TakedownHint::Blocked(i, reason) => Some(TakedownRefusal {
            victim: victims.get(i)?.id,
            reason,
        }),
        TakedownHint::Ready(_) => None,
        TakedownHint::None => {
            let t = rules.tuning;
            let (victim, _) = victims
                .iter()
                .map(|v| (v, reach_of(t, attacker, v)))
                .filter(|(v, reach)| intended(t, attacker, v, reach))
                .min_by(|a, b| a.1.score(t).total_cmp(&b.1.score(t)))?;
            Some(TakedownRefusal {
                victim: victim.id,
                reason: TakedownBlock::TooFar,
            })
        }
    }
}

/// Намеченная жертва: игрок явно целится в этого охранника — в конусе прицела (край
/// включён: «±40°»), строго ближе `attempt_reach_factor` дальностей выбора («ближе двух
/// дальностей») и на том же этаже (край включён: «не больше 2 м»).
fn intended(t: &TakedownTuning, attacker: &Attacker, victim: &Victim, reach: &Reach) -> bool {
    reach.aim_angle <= t.aim_half_angle_deg
        && reach.distance < t.attempt_reach_factor * reach.engage_distance
        && (attacker.feet.y - victim.feet.y).abs() <= t.attempt_height_delta
}

fn is_behind(t: &TakedownTuning, attacker: Vec3, victim: Vec3, victim_forward: Vec3) -> bool {
    let to_attacker = flat(attacker - victim).normalize_or_zero();
    let behind = -flat(victim_forward).normalize_or_zero();
    if to_attacker == Vec3::ZERO || behind == Vec3::ZERO {
        return false;
    }
    behind.angle_between(to_attacker).to_degrees() <= t.behind_half_angle_deg
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_height;
