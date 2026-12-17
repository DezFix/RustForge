//! Намерения D&D 5e от клиента. По сети идут как обычные сообщения
//! (`{ "type": "createCharacter", ... }`); ядро передаёт их системе как есть.

use crate::economy;
use crate::sheet::Sheet;
use rustforge_protocol::{Audience, ServerMsg, TokenDraft, combat};

use crate::actions::{
    BattleAction, BattleVisual, CharacterStart, CombatReward, EconomyAction, InventoryAction,
    ProgressAction, SheetRoll,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Намерение игровой системы D&D 5e. Права проверяет сервер.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum Dnd5eMsg {
    CastTargets {
        center: Option<[i32; 2]>,
        hero: String,
        spell: String,
        targets: Vec<String>,
        circle: Option<u8>,
        /// Выбранный вариант («deafened» у «Слепоты/глухоты»).
        #[serde(default)]
        #[ts(optional)]
        variant: Option<String>,
    },
    // --- герои (свой герой или мастер) ---
    /// Создать героя. Игрок становится его владельцем, у мастера герой свободен.
    CreateCharacter {
        id: Option<String>,
        start: CharacterStart,
    },
    /// Новый лист героя целиком; сервер проверит выбор и пересчитает.
    UpdateCharacter {
        id: String,
        sheet: Box<Sheet>,
    },
    /// Сгенерировать случайного героя заново (на месте этого).
    RerollCharacter {
        id: String,
    },
    /// Бросить 4d6 ×6 для способа «Броски».
    RollAbilities {
        id: String,
    },
    /// Завершить конструктор (если всё выбрано).
    FinishCharacter {
        id: String,
    },
    /// Мастер подтверждает героя игрока для игры.
    ApproveCharacter {
        id: String,
    },
    DeleteCharacter {
        id: String,
    },
    /// Игрок берёт свободного героя себе.
    ClaimCharacter {
        id: String,
    },
    /// Игрок отказывается от героя (герой становится свободным).
    ReleaseCharacter {
        id: String,
    },
    /// Мастер отдаёт героя игроку (`None` — забрать).
    AssignCharacter {
        id: String,
        owner: Option<String>,
    },
    /// Мастер временно управляет героем игрока.
    SetCharacterControl {
        id: String,
        master_controlled: bool,
    },
    /// Бросить кость хитов следующего уровня. Бросок один: он запоминается
    /// в листе и войдёт в повышение.
    RollLevelHp {
        id: String,
    },
    /// Начальный уровень героя (1–20) в конструкторе: хиты за уровни —
    /// среднее кости хитов, опыт — порог уровня; выбор того, что дают
    /// уровни, делается на шагах конструктора.
    SetStartLevel {
        id: String,
        level: u8,
    },
    /// Повысить уровень; хиты — среднее или бросок кости хитов (брошенная
    /// заранее кость важнее).
    LevelUp {
        id: String,
        roll_hp: bool,
        /// Подкласс, если герой выбирает его на этом уровне (с 3-го).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        subclass: Option<String>,
        /// Новые заговоры и заклинания, выбранные в окне прокачки.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        cantrips: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        spells: Option<Vec<String>>,
        /// Новое распределение характеристик (повышение или черта).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        base: Option<[u8; 6]>,
        /// Все черты героя вместе с новыми: черта уровня и боевой стиль.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        feats: Option<Vec<crate::sheet::FeatPick>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        expertise: Option<Vec<crate::srd::Skill>>,
        /// Все навыки героя вместе с новыми.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        skills: Option<Vec<crate::srd::Skill>>,
        /// Всё оружие «Оружейного мастерства» вместе с новым.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        masteries: Option<Vec<String>>,
    },
    /// Бросок с листа героя: формулу считает сервер.
    SheetRoll {
        id: String,
        roll: SheetRoll,
        audience: Audience,
    },
    /// Действие героя из общего списка (`derived.actions`): атака,
    /// заклинание или предмет. Цель — токен, область — шаблон на карте.
    UseAction {
        hero: String,
        action: String,
        #[serde(default)]
        #[ts(optional)]
        target: Option<String>,
        #[serde(default)]
        #[ts(optional)]
        placement: Option<combat::PlacedArea>,
        /// Клетка для призыва: `[столбец, строка]`.
        #[serde(default)]
        #[ts(optional)]
        cell: Option<[i32; 2]>,
        /// Что выбрано из `choices` действия (существо призыва).
        #[serde(default)]
        #[ts(optional)]
        choice: Option<String>,
    },
    /// Отпустить призванное существо (владелец героя или мастер).
    Dismiss {
        token: String,
    },
    /// Узнать КЗ и скорость токена (ответ — событие `tokenDefense`).
    TokenDefense {
        token: String,
    },
    /// Сменить форму героя (`None` — вернуть свой облик). Владелец или мастер;
    /// в бою стоит бонусное действие.
    ChangeForm {
        hero: String,
        #[serde(default)]
        #[ts(optional)]
        form: Option<String>,
    },
    /// Действие с инвентарём героя.
    Inventory {
        hero: String,
        action: InventoryAction,
    },

    // --- игра ---
    /// Домашнее правило мира: повышать уровень только после долгого отдыха
    /// (по SRD 5.2.1 такого ограничения нет). Меняет только мастер.
    SetLevelAfterRest {
        enabled: bool,
    },
    /// Домашнее правило мира: заклинания с галочкой мастерской можно творить
    /// вместо атаки по возможности. Меняет только мастер.
    SetSpellOpportunity {
        enabled: bool,
    },
    /// Магазины, сундуки, рецепты.
    Economy {
        action: Box<EconomyAction>,
    },
    /// Правила ловушки на заметке мастера (`None` — снять).
    SetTrap {
        note: String,
        rule: Option<crate::traps::TrapRule>,
    },
    /// Атаки и заклинания в бою.
    Battle {
        action: Box<BattleAction>,
    },
    /// Награды за бой, отдых, траты ресурсов.
    Progress {
        action: ProgressAction,
    },

    /// Ответить на запрос броска своим героем (мастер — любым).
    AnswerRequest {
        entry: u32,
        hero: String,
    },

    // --- только мастер ---
    /// Попросить героев бросить проверку или спасбросок; пустой `heroes` —
    /// вся группа на активной сцене.
    RequestRoll {
        roll: SheetRoll,
        #[serde(default)]
        #[ts(optional)]
        dc: Option<i32>,
        #[serde(default)]
        hide_dc: bool,
        #[serde(default)]
        heroes: Vec<String>,
    },
    /// Задать формы героя целиком.
    SetForms {
        hero: String,
        forms: Vec<crate::sheet::HeroForm>,
    },
    /// Добавить герою форму по существу бестиария (`wolf`).
    AddBeastForm {
        hero: String,
        beast: String,
    },
    /// Поставить героя из библиотеки на сцену.
    PlaceLibraryHero {
        scene_id: String,
        id: String,
        sheet: Box<Sheet>,
        token: TokenDraft,
    },
}

/// Событие D&D 5e для клиента. По сети идёт как обычное сообщение сервера.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "dnd5e/")]
pub enum Dnd5eEvent {
    /// Предложенная награда за бой (мастеру).
    CombatReward { reward: CombatReward },
    /// Полёт снаряда или вспышка заклинания на сцене.
    BattleVisual {
        scene_id: String,
        visual: BattleVisual,
    },
    /// Кого заденет площадное заклинание (ответ на запрос предпросмотра).
    BattleAreaPreview {
        scene_id: String,
        request: u32,
        area: combat::PlacedArea,
        targets: Vec<String>,
    },
    /// КЗ и скорость токена с причинами (ответ на `tokenDefense`).
    TokenDefense {
        token: String,
        defense: crate::actions::TokenDefense,
    },
    /// Рецепты для игры и включена ли экономика мира.
    Recipes {
        recipes: Vec<economy::Recipe>,
        economy_active: bool,
    },
    /// Включено ли домашнее правило «уровень только после долгого отдыха».
    LevelRule { level_after_rest: bool },
    /// Включено ли домашнее правило «заклинания вместо атаки по возможности».
    OpportunityRule { spell_opportunity: bool },
}

impl From<Dnd5eEvent> for ServerMsg {
    fn from(event: Dnd5eEvent) -> Self {
        ServerMsg::System(serde_json::to_value(event).expect("событие D&D сериализуется"))
    }
}

#[cfg(test)]
mod tests {
    use rustforge_protocol::ClientMsg;

    use super::{Dnd5eEvent, Dnd5eMsg};

    /// По сети намерение D&D выглядит как раньше, а ядро принимает его как системное.
    #[test]
    fn system_message_passes_through_core() {
        let json = r#"{"type":"levelUp","id":"hero","rollHp":false}"#;
        let core: ClientMsg = serde_json::from_str(json).unwrap();
        let ClientMsg::System(value) = &core else {
            panic!("ядро не должно знать намерение D&D: {core:?}");
        };
        let msg: Dnd5eMsg = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(
            msg,
            Dnd5eMsg::LevelUp {
                id: "hero".into(),
                roll_hp: false,
                subclass: None,
                cantrips: None,
                spells: None,
                base: None,
                feats: None,
                expertise: None,
                skills: None,
                masteries: None,
            }
        );
        assert_eq!(ClientMsg::from(msg), core);
        assert_eq!(
            serde_json::to_value(&core).unwrap(),
            serde_json::from_str::<serde_json::Value>(json).unwrap()
        );
        // Сообщения ядра по-прежнему разбираются как свои.
        let next: ClientMsg = serde_json::from_str(r#"{"type":"nextTurn"}"#).unwrap();
        assert_eq!(next, ClientMsg::NextTurn);
    }

    /// Событие D&D по сети выглядит как обычное сообщение сервера.
    #[test]
    fn system_event_passes_through_core() {
        let event = Dnd5eEvent::Recipes {
            recipes: Vec::new(),
            economy_active: true,
        };
        let core = rustforge_protocol::ServerMsg::from(event.clone());
        let json = serde_json::to_value(&core).unwrap();
        assert_eq!(json["type"], "recipes");
        assert_eq!(json["economyActive"], true);
        let back: rustforge_protocol::ServerMsg = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, core);
        assert_eq!(serde_json::from_value::<Dnd5eEvent>(json).unwrap(), event);
    }
}
