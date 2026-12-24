//! Проверка настроек: `Validator` копит ошибки списком, `Scope` добавляет к ним путь до поля,
//! `Validate` реализуют все типы настроек.

use crate::error::{ConfigError, ConfigResult};

/// Собирает все ошибки сразу, чтобы геймдизайнер видел полный список, а не по одной за запуск.
#[derive(Default)]
pub struct Validator {
    problems: Vec<String>,
}

impl Validator {
    /// Раздел проверки с путём `path` (`player`, `guards.archetypes.guard`): ошибки в нём получают
    /// этот путь перед именем поля.
    pub fn scope(&mut self, path: &str) -> Scope<'_> {
        Scope {
            v: self,
            path: path.to_owned(),
        }
    }

    /// `Ok`, если ошибок нет, иначе [`ConfigError::Invalid`] со всеми ошибками по порядку.
    pub fn finish(self) -> ConfigResult<()> {
        if self.problems.is_empty() {
            Ok(())
        } else {
            Err(ConfigError::Invalid(self.problems))
        }
    }
}

/// Раздел проверки: путь до раздела и общий список ошибок [`Validator`].
pub struct Scope<'a> {
    v: &'a mut Validator,
    path: String,
}

impl Scope<'_> {
    /// Вложенный раздел: путь `<путь>.<child>`.
    pub fn scope(&mut self, child: &str) -> Scope<'_> {
        Scope {
            path: format!("{}.{child}", self.path),
            v: self.v,
        }
    }

    /// Записывает ошибку `<путь>.<field>: <message>`.
    pub fn fail(&mut self, field: &str, message: impl Into<String>) {
        self.v
            .problems
            .push(format!("{}.{field}: {}", self.path, message.into()));
    }

    /// Конечное число > 0.
    pub fn positive(&mut self, field: &str, value: f32) {
        if !(value.is_finite() && value > 0.0) {
            self.fail(field, format!("должно быть > 0, сейчас {value}"));
        }
    }

    /// Конечное число ≥ 0.
    pub fn non_negative(&mut self, field: &str, value: f32) {
        if !(value.is_finite() && value >= 0.0) {
            self.fail(field, format!("должно быть ≥ 0, сейчас {value}"));
        }
    }

    /// Конечное число в [0, 1].
    pub fn unit(&mut self, field: &str, value: f32) {
        if !(value.is_finite() && (0.0..=1.0).contains(&value)) {
            self.fail(field, format!("должно быть в [0, 1], сейчас {value}"));
        }
    }

    /// Строго внутри (0, 1).
    pub fn open_unit(&mut self, field: &str, value: f32) {
        if !(value.is_finite() && value > 0.0 && value < 1.0) {
            self.fail(field, format!("должно быть в (0, 1), сейчас {value}"));
        }
    }

    /// Конечное число в (0, `max`].
    pub fn up_to(&mut self, field: &str, value: f32, max: f32) {
        if !(value.is_finite() && value > 0.0 && value <= max) {
            self.fail(field, format!("должно быть в (0, {max}], сейчас {value}"));
        }
    }

    /// Не меньше `min` (и конечное число).
    pub fn at_least(&mut self, field: &str, value: f32, min: f32) {
        if !(value.is_finite() && value >= min) {
            self.fail(field, format!("должно быть ≥ {min}, сейчас {value}"));
        }
    }

    /// Угол в градусах в (0, `max`].
    pub fn angle(&mut self, field: &str, degrees: f32, max: f32) {
        if !(degrees.is_finite() && degrees > 0.0 && degrees <= max) {
            self.fail(
                field,
                format!("угол должен быть в (0, {max}]°, сейчас {degrees}"),
            );
        }
    }

    /// `lower` строго меньше `upper`; ошибка пишется на поле `upper`. Пары — (имя, значение).
    pub fn less(&mut self, lower: (&str, f32), upper: (&str, f32)) {
        if lower.1 >= upper.1 {
            self.fail(
                upper.0,
                format!("должно быть > {} ({} ≥ {})", lower.0, lower.1, upper.1),
            );
        }
    }

    /// `lower` не больше `upper`; ошибка пишется на поле `upper`. Пары — (имя, значение).
    pub fn ordered(&mut self, lower: (&str, f32), upper: (&str, f32)) {
        if lower.1 > upper.1 {
            self.fail(
                upper.0,
                format!("должно быть ≥ {} ({} > {})", lower.0, lower.1, upper.1),
            );
        }
    }
}

/// Проверка одного типа настроек: ошибки с путём до поля копятся в `Scope`.
pub(crate) trait Validate {
    fn validate(&self, s: &mut Scope<'_>);
}
