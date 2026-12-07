//! Интерфейс вызова между ядром и `rules.wasm`.
//!
//! Ядро вызывает экспорт `rf_call` с JSON [`Call`] и получает JSON [`Reply`].
//! Кости бросает только ядро: система просит бросок через импорт
//! `rustforge.roll` и получает [`Rolled`] с номером броска. В карточку чата
//! система кладёт номер, а не результат, поэтому подделать бросок нельзя.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Версия интерфейса вызова. Меняется только при несовместимых правках.
pub const ABI_VERSION: u32 = 1;

/// Запрос ядра к системе.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "camelCase")]
pub enum Call {
    /// Посчитать производные значения персонажа и карточку для ядра.
    Derive { actor: ActorView },
    /// Проверить и исправить данные персонажа (новый или после правки).
    Sanitize { actor: ActorView },
    /// Что персонаж может сделать сейчас.
    Actions { ctx: Context },
    /// Разрешить действие: броски, изменения, карточка чата.
    Resolve {
        ctx: Context,
        action: String,
        #[serde(default)]
        targets: Vec<String>,
    },
    /// Начало хода участника в бою.
    TurnStart { ctx: Context },
    /// Конец хода участника в бою.
    TurnEnd { ctx: Context },
    /// Отдых (`short`, `long` или свой вид системы).
    Rest { ctx: Context, kind: String },
    /// Мастер или правило меняют хиты токена.
    ChangeHp {
        ctx: Context,
        token: String,
        change: HpChange,
    },
}

/// Ответ системы: `{"ok": …}` или `{"err": "причина"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reply {
    Ok(Value),
    Err(String),
}

/// Персонаж глазами системы.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActorView {
    pub id: String,
    /// `hero` — герой игрока, `npc` — персонаж мастера.
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub owner: Option<String>,
    /// Данные системы (то, что описывает схема персонажа).
    #[serde(default)]
    pub data: Value,
}

/// Кто действует.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub master: bool,
}

/// Хиты токена.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hp {
    pub current: u16,
    pub max: u16,
    #[serde(default)]
    pub temp: u16,
}

/// Токен на активной сцене, который видит действующий.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenView {
    pub id: String,
    pub name: String,
    /// Персонаж токена.
    #[serde(default)]
    pub actor: Option<String>,
    pub col: i32,
    pub row: i32,
    #[serde(default)]
    pub hp: Option<Hp>,
    #[serde(default)]
    pub conditions: Vec<String>,
    /// Данные системы на самом токене (у существ мастера без персонажа).
    #[serde(default)]
    pub data: Value,
    /// Открытые значения персонажа токена ([`Derived::public`]): их видит
    /// каждый, кто видит токен, даже без доступа к листу.
    #[serde(default)]
    pub public: Value,
}

/// Бой на сцене.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CombatView {
    pub round: u32,
    /// Токен, чей сейчас ход.
    #[serde(default)]
    pub current: Option<String>,
}

/// Всё, что система знает при вызове. Ядро кладёт сюда только то, к чему
/// у действующего есть доступ: его персонажа, видимые ему токены и листы,
/// которые он и так может открыть.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    pub user: User,
    /// Персонаж, от имени которого действие.
    pub actor: ActorView,
    /// Токен этого персонажа на активной сцене.
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub tokens: Vec<TokenView>,
    /// Другие персонажи, доступные действующему (например, его спутники).
    #[serde(default)]
    pub actors: Vec<ActorView>,
    #[serde(default)]
    pub combat: Option<CombatView>,
}

impl Context {
    pub fn token(&self, id: &str) -> Option<&TokenView> {
        self.tokens.iter().find(|t| t.id == id)
    }

    /// Токен действующего персонажа.
    pub fn own_token(&self) -> Option<&TokenView> {
        self.token.as_deref().and_then(|id| self.token(id))
    }

    pub fn actor(&self, id: &str) -> Option<&ActorView> {
        if self.actor.id == id {
            return Some(&self.actor);
        }
        self.actors.iter().find(|a| a.id == id)
    }
}

/// Изменение хитов.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HpChange {
    Damage(u16),
    Heal(u16),
    SetTemp(u16),
    SetMax(u16),
}

/// Что ядро знает о персонаже после [`Call::Derive`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    /// Строка в списке героев («Воин 3»).
    #[serde(default)]
    pub line: String,
    #[serde(default)]
    pub level: u8,
    /// Хиты для полоски токена.
    #[serde(default)]
    pub hp: Option<Hp>,
    /// Подпись состояния («Без сознания»).
    #[serde(default)]
    pub health: Option<String>,
    /// Тёмное зрение, футы.
    #[serde(default)]
    pub darkvision: u16,
    /// Скорость, футы за ход.
    #[serde(default)]
    pub speed: u16,
    /// Бонус к инициативе.
    #[serde(default)]
    pub initiative: i32,
}

/// Ответ на [`Call::Derive`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Derived {
    pub card: Card,
    /// Производные значения для листа (как их назовёт система).
    #[serde(default)]
    pub values: Value,
    /// Значения, которые видны всем, кто видит токен персонажа (например,
    /// защита для атаки). Лист целиком получают только владелец и мастер.
    #[serde(default)]
    pub public: Value,
}

/// Действие в списке [`Call::Actions`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub hint: String,
    /// Сколько целей нужно выбрать (0 — без цели).
    #[serde(default)]
    pub targets: u8,
}

/// Изменение данных персонажа: новые данные системы целиком.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActorPatch {
    pub id: String,
    pub data: Value,
}

/// Изменение токена.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenPatch {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp: Option<Hp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<Vec<String>>,
}

/// Строка карточки чата.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CardLine {
    Text {
        text: String,
    },
    /// Бросок ядра по номеру из [`Rolled::index`].
    Roll {
        #[serde(default)]
        label: Option<String>,
        roll: u32,
    },
}

/// Итог действия: что изменить и что написать в чат.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    #[serde(default)]
    pub actors: Vec<ActorPatch>,
    #[serde(default)]
    pub tokens: Vec<TokenPatch>,
    #[serde(default)]
    pub chat: Vec<CardLine>,
}

impl Outcome {
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.chat.push(CardLine::Text { text: text.into() });
        self
    }

    pub fn roll(mut self, label: impl Into<String>, roll: &Rolled) -> Self {
        self.chat.push(CardLine::Roll {
            label: Some(label.into()),
            roll: roll.index,
        });
        self
    }
}

/// Запрос броска (импорт `rustforge.roll`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollRequest {
    pub formula: String,
}

/// Результат броска ядра.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rolled {
    /// Номер броска в этом вызове.
    pub index: u32,
    /// Нормализованная формула.
    pub formula: String,
    pub total: i32,
}
