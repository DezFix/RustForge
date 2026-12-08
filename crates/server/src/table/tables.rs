//! Таблицы случайных результатов мира: мастер их пишет и бросает в чат,
//! встречи карты мира бросают их сами.

use rustforge_protocol::tables::{RollTable, RollTableDraft};
use rustforge_protocol::{Audience, ChatBody, ClientMsg, MASTER_ID, ServerMsg};

use super::{Outbound, Table, Visibility};

type R = Result<(), String>;

const MAX_TABLES: usize = 300;
const MAX_ROWS: usize = 200;
const MAX_NAME: usize = 80;
const MAX_ROW_TEXT: usize = 300;

impl Table {
    pub(super) fn tables_act(&self, msg: ClientMsg) -> R {
        match msg {
            ClientMsg::SaveRollTable { id, table } => self.save_roll_table(id, table),
            ClientMsg::DeleteRollTable { id } => {
                let mut inner = self.lock();
                let before = inner.roll_tables.len();
                inner.roll_tables.retain(|t| t.id != id);
                if before == inner.roll_tables.len() {
                    return Err("Такой таблицы нет.".into());
                }
                inner.persist(|s| s.delete_roll_table(&id));
                drop(inner);
                self.send_roll_tables();
                Ok(())
            }
            ClientMsg::RollOnTable { id, audience } => self.roll_on_table(&id, audience),
            _ => Ok(()),
        }
    }

    fn save_roll_table(&self, id: Option<String>, d: RollTableDraft) -> R {
        let name: String = d.name.trim().chars().take(MAX_NAME).collect();
        if name.is_empty() {
            return Err("У таблицы должно быть название.".into());
        }
        rustforge_core::dice::Formula::parse(&d.formula)?;
        let formula: String = d.formula.trim().chars().take(40).collect();
        if d.rows.is_empty() || d.rows.len() > MAX_ROWS {
            return Err(format!("В таблице должно быть от 1 до {MAX_ROWS} строк."));
        }
        let mut rows = d.rows;
        for r in &mut rows {
            r.text = r.text.trim().chars().take(MAX_ROW_TEXT).collect();
            if r.text.is_empty() || r.from > r.to {
                return Err("У каждой строки — текст и диапазон «от ≤ до».".into());
            }
        }
        rows.sort_by_key(|r| r.from);
        if rows.windows(2).any(|w| w[0].to >= w[1].from) {
            return Err("Диапазоны строк не должны пересекаться.".into());
        }
        let mut inner = self.lock();
        let id = match id {
            Some(id) if inner.roll_tables.iter().any(|t| t.id == id) => id,
            other => inner.fresh_id(other)?,
        };
        let folder = inner
            .roll_tables
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.folder.clone());
        if folder.is_none()
            && !inner.roll_tables.iter().any(|t| t.id == id)
            && inner.roll_tables.len() >= MAX_TABLES
        {
            return Err(format!("Таблиц в мире не больше {MAX_TABLES}."));
        }
        let table = RollTable {
            id,
            name,
            formula,
            rows,
            folder,
        };
        inner.persist(|s| s.save_roll_table(&table));
        match inner.roll_tables.iter_mut().find(|t| t.id == table.id) {
            Some(slot) => *slot = table,
            None => inner.roll_tables.push(table),
        }
        drop(inner);
        self.send_roll_tables();
        Ok(())
    }

    fn roll_on_table(&self, id: &str, audience: Audience) -> R {
        let mut inner = self.lock();
        let table = inner
            .roll_tables
            .iter()
            .find(|t| t.id == id)
            .cloned()
            .ok_or("Такой таблицы нет.")?;
        let roll = rustforge_core::dice::Formula::parse(&table.formula)?.roll(&mut inner.rng);
        drop(inner);
        let text = table
            .row(roll.total)
            .map_or_else(|| "ничего не выпало".to_owned(), |r| r.text.clone());
        let label: String = format!("{} → {text}", table.name)
            .chars()
            .take(400)
            .collect();
        self.post(
            MASTER_ID,
            audience,
            ChatBody::Roll {
                label: Some(label),
                roll,
                effect: None,
            },
        )
    }

    pub(super) fn send_roll_tables(&self) {
        let tables = self.lock().roll_tables.clone();
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::RollTables { tables },
        ));
    }
}
