//! Общие службы ядра: ГСЧ, планировщик, помощники тестов.

pub mod rng;
pub mod scheduler;
#[cfg(test)]
pub(crate) mod test_support;
