//! Общие механизмы ядра без правил игры: кубы, генератор подземелий, геометрия зрения.

pub mod dice;
pub mod dungeon;
pub mod vision;

/// id из латиницы, цифр и дефиса (для записей контента и выбора клиента).
pub fn is_simple_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}
