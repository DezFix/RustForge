//! Разметка листа персонажа и предмета от игровой системы.
//!
//! Система описывает лист данными (`sheets/actor.json` в пакете), а клиент
//! рисует его одним общим компонентом: шапка с показателями, вкладки, поля,
//! списки, счётчики и кнопки действий. Ядро не знает, что значат поля:
//! оно читает значения по путям и шлёт системе её же намерения.
//!
//! **Пути** (`path`, `items`, `max`) — через точку от корня данных системы
//! в записи (`derived.hpMax`, `sheet.inventory`). У правимых полей путь
//! считается от `data` (корня правимых данных).
//!
//! **Шаблоны** (`value`, `title`, `detail`, подписи) — текст с подстановками
//! `{путь}`; `{row.путь}` — поле строки списка. `{путь|signed}` выводит число
//! со знаком.
//!
//! **Намерения** (`click`, `edit`, `use`) — JSON, который клиент отправляет
//! как намерение системы. Строка целиком вида `"$actor"`, `"$data"`,
//! `"$row.id"`, `"$action"`, `"$target"`, `"$placement"` заменяется значением;
//! если значения нет, ключ убирается.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Разметка листа.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetLayout {
    /// Корень правимых данных в записи (`data`, `sheet`); пусто — вся запись.
    #[serde(default)]
    pub data: String,
    /// Намерение правки листа (`"$data"` — правимые данные целиком).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub edit: Option<Value>,
    #[serde(default)]
    pub header: SheetHeader,
    /// Колонка слева от вкладок, видна всегда (хиты, защита, состояния).
    /// Пусто — лист без колонки, показатели шапки сверху.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub side: Vec<SheetWidget>,
    #[serde(default)]
    pub tabs: Vec<SheetTab>,
    /// Откуда берутся действия персонажа и как их выполнять.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub actions: Option<SheetActions>,
    /// Намерение, когда на лист бросают предмет из каталога
    /// (`"$item"` — id статьи предмета); нет — лист предметы не принимает.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub drop: Option<Value>,
}

/// Шапка листа: подзаголовок и плашки показателей.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetHeader {
    /// Путь к портрету: имя картинки мира или объект `{ asset, … }`.
    #[serde(default)]
    pub portrait: String,
    /// Шаблон строки под именем.
    #[serde(default)]
    pub subtitle: String,
    /// Шаблон значка на портрете (уровень).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub badge: String,
    /// Подсказка к значку («Уровень 3»).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub badge_hint: String,
    #[serde(default)]
    pub stats: Vec<SheetCell>,
}

/// Вкладка листа.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetTab {
    pub id: String,
    /// Название или ключ перевода.
    pub label: String,
    #[serde(default)]
    pub fields: Vec<SheetWidget>,
    /// Показать на вкладке список действий персонажа.
    #[serde(default)]
    pub actions: bool,
}

/// Ячейка: подпись, значение и, по желанию, бросок по щелчку.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetCell {
    pub label: String,
    /// Шаблон значения.
    pub value: String,
    /// Шаблон мелкой подписи под значением.
    #[serde(default)]
    pub sub: String,
    /// Шаблон подсказки.
    #[serde(default)]
    pub hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub click: Option<Value>,
    /// Показать, только если значение по пути истинно (`!путь` — ложно).
    #[serde(default)]
    pub when: String,
    /// Шаблон второй мелкой строки (спасбросок под характеристикой).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Выделить ячейку, если значение по пути истинно (владение).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mark: String,
}

/// Отбор строк: подпись и условие на строку (`row.group=weapon`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetFilter {
    pub label: String,
    #[serde(default)]
    pub when: String,
}

/// Кнопка в строке списка.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetButton {
    /// Шаблон надписи.
    pub label: String,
    #[ts(type = "unknown")]
    pub click: Value,
    /// Показать кнопку, только если значение по этому пути истинно
    /// (`!путь` — если ложно).
    #[serde(default)]
    pub when: String,
    /// Кнопка только для мастера.
    #[serde(default)]
    pub master: bool,
    /// Основная кнопка: её нажимает двойной щелчок по предмету в сетке.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub primary: bool,
    /// Что спросить перед отправкой (значение подставляется как `"$input"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub input: Option<SheetInput>,
}

/// Ввод к кнопке: число, текст или выбор из списка.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetInput {
    /// `number`, `text` или `choice`.
    pub kind: String,
    #[serde(default)]
    pub label: String,
    /// Для выбора: `heroes` — другие персонажи мира, `list:<имя>` — список
    /// системы из `SystemSheets::lists`.
    #[serde(default)]
    pub options: String,
    /// Шаблон значения по умолчанию (для числа — наибольшее, например `{qty}`).
    #[serde(default)]
    pub max: String,
}

/// Пункт списка выбора.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetOption {
    pub id: String,
    pub name: String,
    /// Подпись справа (круг заклинания и т. п.).
    #[serde(default)]
    pub hint: String,
}

/// Элемент вкладки.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum SheetWidget {
    /// Правимое число.
    Number {
        path: String,
        #[serde(default)]
        label: String,
        /// Править может только мастер.
        #[serde(default)]
        master: bool,
    },
    /// Правимый флажок.
    Toggle {
        path: String,
        #[serde(default)]
        label: String,
        /// Править может только мастер.
        #[serde(default)]
        master: bool,
    },
    /// Правимый текст.
    Text {
        path: String,
        #[serde(default)]
        label: String,
    },
    /// Правимый счётчик «значение из наибольшего» (`max` — путь от корня записи).
    Counter {
        path: String,
        #[serde(default)]
        label: String,
        #[serde(default)]
        max: String,
    },
    /// Заголовок раздела с необязательной подписью справа.
    Heading {
        label: String,
        #[serde(default)]
        hint: String,
        #[serde(default)]
        when: String,
    },
    /// Строка «подпись — значение», по щелчку — бросок.
    Value(SheetCell),
    /// Плитки (характеристики, спасброски).
    Grid { cells: Vec<SheetCell> },
    /// Отметки «потрачено из наибольшего» (ячейки, заряды).
    Pips {
        label: String,
        /// Путь к числу потраченных (от `data`: щелчок тратит и возвращает).
        used: String,
        /// Путь к наибольшему.
        max: String,
    },
    /// Набранные отметки: щелчок ставит или снимает (спасброски от смерти).
    Marks {
        label: String,
        /// Путь к числу отметок (от `data`).
        path: String,
        /// Сколько отметок всего.
        max: u8,
        /// Цвет: `good` (зелёный) или `bad` (красный).
        #[serde(default)]
        tone: String,
        /// Править может только мастер.
        #[serde(default)]
        master: bool,
        #[serde(default)]
        when: String,
    },
    /// Список строк из массива в данных.
    List {
        /// Путь к массиву.
        items: String,
        #[serde(default)]
        label: String,
        /// Шаблоны строки.
        title: String,
        #[serde(default)]
        detail: String,
        #[serde(default)]
        value: String,
        /// Бросок по щелчку на строку.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "unknown")]
        click: Option<Value>,
        #[serde(default)]
        buttons: Vec<SheetButton>,
        /// Текст пустого списка.
        #[serde(default)]
        empty: String,
        #[serde(default)]
        when: String,
        /// Щелчок по строке раскрывает её лист предмета (`sheets.item`):
        /// запись — сама строка, `"$actor"` — персонаж.
        #[serde(default)]
        open: bool,
        /// Строки кнопками в две колонки (навыки).
        #[serde(default)]
        compact: bool,
        /// Выделить строку, если значение по пути истинно (владение).
        #[serde(default)]
        mark: String,
        /// Описание строки: щелчок по названию раскрывает его под строкой
        /// (умения, черты).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        note: Option<String>,
    },
    /// Полоса «значение из наибольшего» (хиты, нагрузка). С `path` —
    /// поле «−/+» правит значение (путь от `data`).
    Bar {
        #[serde(default)]
        label: String,
        /// Путь к значению от корня записи.
        value: String,
        /// Путь к наибольшему.
        max: String,
        /// Шаблон подписи справа (временные хиты).
        #[serde(default)]
        extra: String,
        #[serde(default)]
        path: String,
        /// Цвет: `hp` (красный) или `load` (зелёный, краснеет при переполнении).
        #[serde(default)]
        tone: String,
        #[serde(default)]
        when: String,
    },
    /// Чипы из массива строк (состояния, концентрация).
    Chips {
        items: String,
        title: String,
        #[serde(default)]
        when: String,
    },
    /// Сетка предметов с картинками, ряд надетого и карточка выбранного.
    Items {
        /// Путь к массиву предметов. Поля строки: `id`, `name`, `qty`,
        /// `image` (картинка мира), `art` (ключ иллюстрации), `kind`,
        /// `info`, `meta`, `charges`.
        items: String,
        #[serde(default)]
        filters: Vec<SheetFilter>,
        /// Ряд надетого: в ячейке — первая строка, подходящая под условие.
        #[serde(default)]
        slots: Vec<SheetFilter>,
        /// Шаблон подписи справа от ряда надетого.
        #[serde(default)]
        tally: String,
        /// Кнопки карточки; двойной щелчок — первая видимая основная (`primary`).
        #[serde(default)]
        buttons: Vec<SheetButton>,
        /// Перетащили на чужого героя (`"$to"` — его id).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "unknown")]
        give: Option<Value>,
        /// Перетащили на карту.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "unknown")]
        ground: Option<Value>,
        /// Сколько ячеек показывать хотя бы (пустые — свободное место).
        #[serde(default)]
        cells: u16,
        #[serde(default)]
        empty: String,
    },
    /// Ряд кнопок (на листе предмета).
    Buttons { buttons: Vec<SheetButton> },
    /// Действия персонажа (все или указанных разделов).
    Actions {
        #[serde(default)]
        groups: Vec<String>,
    },
}

/// Действия персонажа: откуда список и какое намерение их выполняет.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetActions {
    /// Путь к списку действий в записи (`derived.actions`).
    #[serde(default)]
    pub items: String,
    /// Намерение «дай список действий», если его нет в записи. Ответ —
    /// событие `{"event": "actions", "actor", "actions"}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub request: Option<Value>,
    /// Намерение «выполнить действие».
    #[serde(rename = "use")]
    #[ts(rename = "use", type = "unknown")]
    pub run: Value,
    /// Разделы списка по порядку: id и название.
    #[serde(default)]
    pub groups: Vec<SheetGroup>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetGroup {
    pub id: String,
    pub label: String,
}

/// Листы системы и переводы её подписей — для клиента.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SystemSheets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub actor: Option<SheetLayout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub item: Option<SheetLayout>,
    /// Переводы подписей: ключ → строка (язык интерфейса — русский).
    #[serde(default)]
    pub lang: std::collections::BTreeMap<String, String>,
    /// Списки для выбора в кнопках (`list:<имя>`).
    #[serde(default)]
    pub lists: std::collections::BTreeMap<String, Vec<SheetOption>>,
    /// Шаги конструктора персонажа.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub builder: Option<BuilderLayout>,
}

/// Конструктор персонажа: шаги по порядку.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BuilderLayout {
    /// Где в правимых данных лежит номер текущего шага (с 1); пусто — шаг
    /// помнит только клиент.
    #[serde(default)]
    pub step: String,
    pub steps: Vec<BuilderStep>,
}

/// Шаг конструктора: готовый шаг клиента или поля разметки листа.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BuilderStep {
    pub id: String,
    pub label: String,
    /// Пояснение под названием шага.
    #[serde(default)]
    pub subtitle: String,
    /// Готовый шаг клиента (у D&D 5e — `dnd5e.species` и т. п.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub component: Option<String>,
    /// Поля шага (как во вкладке листа), если готового шага нет.
    #[serde(default)]
    pub fields: Vec<SheetWidget>,
    /// Что выбрано на шаге — подпись в списке шагов (шаблон).
    #[serde(default)]
    pub value: String,
}

impl SheetLayout {
    /// Все пути правимых полей (для проверки по схеме).
    pub fn edit_paths(&self) -> impl Iterator<Item = &str> {
        self.tabs
            .iter()
            .flat_map(|t| &t.fields)
            .filter_map(|w| match w {
                SheetWidget::Number { path, .. }
                | SheetWidget::Toggle { path, .. }
                | SheetWidget::Text { path, .. }
                | SheetWidget::Counter { path, .. } => Some(path.as_str()),
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_simple_layout_still_parses() {
        let layout: SheetLayout = serde_json::from_value(serde_json::json!({
            "tabs": [{ "id": "main", "label": "Главное", "actions": true, "fields": [
                { "path": "might", "kind": "number" },
                { "path": "hp", "kind": "counter", "max": "derived.maxHp" }
            ]}]
        }))
        .unwrap();
        assert_eq!(layout.edit_paths().collect::<Vec<_>>(), ["might", "hp"]);
        assert!(layout.tabs[0].actions);
    }
}
