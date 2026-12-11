//! «Галерея»: мастер выбирает картинку, сервер рассылает её клиентским частям.
//! Картинка передаётся как data URL, поэтому не нужен доступ к медиатеке мира.

use rustforge_plugin_sdk::{Ctx, Effect, Plugin, Value, export_plugin, json};

/// Максимальный размер data URL после сжатия в браузере.
#[allow(dead_code)]
const MAX_IMAGE: usize = 8 * 1024 * 1024;

#[allow(dead_code)]
struct Gallery;

impl Plugin for Gallery {
    fn command(&self, _ctx: &Ctx, command: &str, args: &Value) -> Result<Vec<Effect>, String> {
        match command {
            "pick" => Ok(vec![Effect::Client {
                event: json!({ "kind": "pick" }),
            }]),
            "hide" => Ok(vec![Effect::Client {
                event: json!({ "kind": "hide" }),
            }]),
            "show" => {
                let image = args
                    .get("image")
                    .and_then(Value::as_str)
                    .filter(|s| s.starts_with("data:image/"))
                    .ok_or("Не удалось прочитать картинку.")?;
                if image.len() > MAX_IMAGE {
                    return Err("Картинка слишком большая.".into());
                }
                let title = args
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Картинка")
                    .chars()
                    .take(120)
                    .collect::<String>();
                Ok(vec![Effect::Client {
                    event: json!({ "kind": "show", "image": image, "title": title }),
                }])
            }
            _ => Err("Неизвестная команда галереи.".into()),
        }
    }
}

export_plugin!(Gallery);
