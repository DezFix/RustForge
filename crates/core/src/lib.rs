//! Модели предметной области и правила: кубы, контент SRD, расчёт героя.

pub mod dice;
pub mod dungeon;
pub mod hero;
pub mod rules;
pub mod vision;

/// id из латиницы, цифр и дефиса (для записей контента и выбора клиента).
pub fn is_simple_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}
