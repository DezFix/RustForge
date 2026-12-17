//! Рисунки на сцене (слой «Рисунки»): линии от руки, фигуры и подписи.
//!
//! Рисовать могут все участники: игрок — только на активной сцене. Свой рисунок
//! автор стирает сам, мастер стирает любые. Координаты — пиксели сцены.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Наибольшее число точек в линии.
pub const MAX_POINTS: usize = 2000;
/// Наибольшая длина подписи (символов).
pub const MAX_TEXT: usize = 200;
/// Наибольшее число рисунков на сцене.
pub const MAX_PER_SCENE: usize = 2000;

/// Вид рисунка.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DrawingShape {
    /// Линия от руки по точкам.
    Free,
    /// Прямоугольник по двум углам.
    Rect,
    /// Эллипс, вписанный в прямоугольник по двум углам.
    Ellipse,
    /// Подпись в первой точке.
    Text,
}

/// Что присылает клиент.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DrawingDraft {
    pub shape: DrawingShape,
    pub points: Vec<[f32; 2]>,
    /// Толщина линии в пикселях сцены.
    pub width: f32,
    #[serde(default)]
    pub text: String,
    /// Цвет линии `#rrggbb`; нет — цвет автора.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub color: Option<String>,
}

/// Рисунок на сцене.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Drawing {
    pub id: String,
    /// Кто нарисовал (id игрока или `master`).
    pub author: String,
    /// Цвет автора, `#rrggbb`.
    pub color: String,
    pub shape: DrawingShape,
    pub points: Vec<[f32; 2]>,
    pub width: f32,
    #[serde(default)]
    pub text: String,
}

impl DrawingDraft {
    /// Проверить черновик и сделать из него рисунок.
    pub fn into_drawing(
        self,
        id: String,
        author: String,
        color: String,
    ) -> Result<Drawing, String> {
        let need = match self.shape {
            DrawingShape::Free => 2,
            DrawingShape::Rect | DrawingShape::Ellipse => 2,
            DrawingShape::Text => 1,
        };
        if self.points.len() < need || self.points.len() > MAX_POINTS {
            return Err("Рисунок не подходит по числу точек.".into());
        }
        if self
            .points
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || v.abs() > 1e6)
        {
            return Err("Точка рисунка вне сцены.".into());
        }
        if !self.width.is_finite() || !(0.5..=60.0).contains(&self.width) {
            return Err("Неверная толщина линии.".into());
        }
        let text = self.text.trim().to_owned();
        if text.chars().count() > MAX_TEXT {
            return Err(format!("Подпись длиннее {MAX_TEXT} символов."));
        }
        if self.shape == DrawingShape::Text && text.is_empty() {
            return Err("Пустая подпись.".into());
        }
        let color = match self.color {
            Some(c) => {
                let hex = c.len() == 7
                    && c.starts_with('#')
                    && c[1..].chars().all(|ch| ch.is_ascii_hexdigit());
                if !hex {
                    return Err("Цвет рисунка должен быть в виде #rrggbb.".into());
                }
                c
            }
            None => color,
        };
        let points = match self.shape {
            DrawingShape::Free => self.points,
            DrawingShape::Rect | DrawingShape::Ellipse => self.points[..2].to_vec(),
            DrawingShape::Text => self.points[..1].to_vec(),
        };
        Ok(Drawing {
            id,
            author,
            color,
            shape: self.shape,
            points,
            width: self.width,
            text: if self.shape == DrawingShape::Text {
                text
            } else {
                String::new()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(shape: DrawingShape, n: usize) -> DrawingDraft {
        DrawingDraft {
            shape,
            points: (0..n).map(|i| [i as f32, 1.0]).collect(),
            width: 3.0,
            text: "Сюда".into(),
            color: None,
        }
    }

    #[test]
    fn drafts_are_checked() {
        let d = draft(DrawingShape::Free, 5)
            .into_drawing("a".into(), "p".into(), "#fff000".into())
            .unwrap();
        assert_eq!(d.points.len(), 5);
        assert!(d.text.is_empty(), "у линии подписи нет");
        let r = draft(DrawingShape::Rect, 4)
            .into_drawing("b".into(), "p".into(), "#fff000".into())
            .unwrap();
        assert_eq!(r.points.len(), 2, "у фигуры два угла");
        assert!(
            draft(DrawingShape::Free, 1)
                .into_drawing("c".into(), "p".into(), "#fff000".into())
                .is_err()
        );
        let mut bad = draft(DrawingShape::Free, 3);
        bad.points[1] = [f32::NAN, 0.0];
        assert!(
            bad.into_drawing("d".into(), "p".into(), "#fff".into())
                .is_err()
        );
        let mut empty = draft(DrawingShape::Text, 1);
        empty.text = "  ".into();
        assert!(
            empty
                .into_drawing("e".into(), "p".into(), "#fff".into())
                .is_err()
        );
    }
}
