//! Герой в общем списке: то, что ядро показывает всем (выбор при входе,
//! занятые портреты). Лист героя — данные игровой системы.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Герой в общем списке (видят все): для выбора при входе и занятых портретов.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HeroSummary {
    pub id: String,
    pub name: String,
    pub color: String,
    pub portrait: Option<Portrait>,
    /// «Эльф · Следопыт 5».
    pub line: String,
    pub level: u8,
    pub owner: Option<String>,
    pub draft: bool,
    /// Мастер подтвердил героя для игры.
    #[serde(default = "approved_default")]
    pub approved: bool,
    /// Папка в каталоге «Персонажи» (её задаёт ядро, не система).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
    /// Как герой выглядит на токене сейчас, если не как на портрете
    /// (например, в другой форме). Портрет при этом остаётся портретом героя.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub look: Option<Portrait>,
    /// Круг действия умения вокруг токена, футы (аура паладина); 0 — нет.
    #[serde(default, skip_serializing_if = "no_aura")]
    #[ts(as = "Option<u16>", optional)]
    pub aura: u16,
}

fn no_aura(feet: &u16) -> bool {
    *feet == 0
}

/// Старые миры не хранили подтверждение: их герои уже играли.
fn approved_default() -> bool {
    true
}

/// Портрет героя.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum Portrait {
    /// Из встроенной галереи (`systems/dnd5e/content/portraits.json`); закрепляется за героем.
    Gallery { id: String },
    /// Своя картинка, уже обрезанная в круг (ассет мира).
    Upload { asset: String },
    /// Иллюстрация статьи системы (`monster/wolf`): облик формы или существа.
    Art { article: String },
}
