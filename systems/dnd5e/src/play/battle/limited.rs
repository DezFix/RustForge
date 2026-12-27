//! Умения существ со счётом (SRD 5.2.1): «Перезарядка 5–6» — к6 в начале
//! хода, «N/день» — до долгого отдыха. Предел написан в самом блоке: в
//! названии умения или в списке заклинаний. Потраченное хранит токен.
use super::*;
use crate::actions::AbilityUses;
use std::collections::BTreeMap;

/// Сколько раз умение потрачено: название (или `spell/<id>`) → число.
pub(crate) const SPENT: &str = "spent";

/// Когда умение возвращается.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refill {
    /// В начале хода, если к6 не меньше числа; и после любого отдыха.
    Die(u8),
    /// После короткого или долгого отдыха.
    Rest,
    /// После долгого отдыха.
    Day,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Limit {
    uses: u8,
    /// Предел в логове; без логова — тот же.
    lair: u8,
    refill: Refill,
}

/// Предел из названия умения или строки списка заклинаний.
fn limit_of(title: &str) -> Option<Limit> {
    let title = title.to_lowercase();
    let number = |text: &str| -> Option<u8> {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        digits.parse().ok()
    };
    if let Some((_, rest)) = title.split_once("(перезарядка") {
        let refill = if rest.contains("отдых") {
            Refill::Rest
        } else {
            Refill::Die(number(
                &rest.chars().find(char::is_ascii_digit)?.to_string(),
            )?)
        };
        return Some(Limit {
            uses: 1,
            lair: 1,
            refill,
        });
    }
    let mut counts = title.split("/день").map(|part| {
        let from = part.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| {
            i + part[i..].chars().next().map_or(1, char::len_utf8)
        });
        number(&part[from..])
    });
    let uses = counts.next()??;
    let lair = counts.next().flatten().unwrap_or(uses).max(uses);
    title.contains("/день").then_some(Limit {
        uses,
        lair,
        refill: Refill::Day,
    })
}

/// Заклинания существа с пределом: ключ счётчика, предел и заклинания под ним.
fn spells(t: &Token) -> Vec<(String, Limit, Vec<String>)> {
    let Some(m) = monster(t) else {
        return Vec::new();
    };
    let named = |text: &str| -> Vec<String> {
        text.split('*')
            .skip(1)
            .step_by(2)
            .filter_map(|name| crate::content::monster_spell(m, name))
            .map(|sp| sp.id.clone())
            .collect()
    };
    let mut free = Vec::new();
    let mut list: Vec<(String, Limit, Vec<String>)> = Vec::new();
    for a in reaction::spellcasting(m) {
        if let Some(limit) = limit_of(&a.name) {
            // «Защитная магия (3/день)»: счёт общий на все её заклинания.
            list.push((a.name.clone(), limit, named(&a.text.replace("**", ""))));
            continue;
        }
        // «**1/день каждое:** *Полёт*, *Молния*» — счёт у каждого свой.
        let mut limit = None;
        for (i, part) in a.text.split("**").enumerate() {
            if i % 2 == 1 {
                limit = limit_of(part);
                continue;
            }
            match limit {
                Some(limit) => list.extend(
                    named(part)
                        .into_iter()
                        .map(|id| (format!("spell/{id}"), limit, vec![id])),
                ),
                None => free.extend(named(part)),
            }
        }
    }
    // Что существо творит без предела хоть одним способом, счёта не требует.
    for (_, _, ids) in &mut list {
        ids.retain(|id| !free.contains(id));
    }
    list.retain(|(key, _, ids)| !key.starts_with("spell/") || !ids.is_empty());
    list
}

fn counts(t: &Token) -> BTreeMap<String, i8> {
    t.system.get(SPENT).unwrap_or_default()
}

fn store(t: &mut Token, counts: &BTreeMap<String, i8>) {
    t.system.set(SPENT, (!counts.is_empty()).then_some(counts));
}

/// Предел с учётом логова.
fn most(t: &Token, limit: Limit) -> u8 {
    if super::legendary::in_lair(t) {
        limit.lair
    } else {
        limit.uses
    }
}

fn left(t: &Token, key: &str, limit: Limit) -> u8 {
    let spent = counts(t).get(key).copied().unwrap_or(0);
    let max = i16::from(most(t, limit));
    (max - i16::from(spent)).clamp(0, max) as u8
}

/// Название без пометки «(Перезарядка 5–6)» или «(3/день)».
pub(super) fn bare(name: &str) -> &str {
    name.split(" (").next().unwrap_or(name)
}

/// Хватает ли использований умения `name`. Без предела — всегда.
pub(super) fn check(t: &Token, name: &str) -> R {
    match limit_of(name) {
        Some(limit) => available(t, name, name, limit),
        None => Ok(()),
    }
}

fn available(t: &Token, key: &str, title: &str, limit: Limit) -> R {
    if left(t, key, limit) > 0 {
        return Ok(());
    }
    let when = match limit.refill {
        Refill::Die(6) => "перезарядка: 6 на к6 в начале хода".to_owned(),
        Refill::Die(from) => format!("перезарядка: {from}–6 на к6 в начале хода"),
        Refill::Rest => "вернётся после отдыха".to_owned(),
        Refill::Day => "вернётся после долгого отдыха".to_owned(),
    };
    Err(format!("«{title}» уже потрачено, {when}."))
}

/// Потратить использование умения `name`; без предела ничего не меняется.
pub(super) fn spend(w: &World, edits: &mut Changes, token: &str, name: &str) {
    if limit_of(name).is_some() {
        charge(w, edits, token, name);
    }
}

fn charge(w: &World, edits: &mut Changes, token: &str, key: &str) {
    let Some(pos) = w.find_token(token) else {
        return;
    };
    let t = edits.token(w, pos);
    let mut now = counts(t);
    let n = now.entry(key.to_owned()).or_default();
    *n = n.saturating_add(1);
    now.retain(|_, n| *n != 0);
    store(t, &now);
}

/// «Легендарное сопротивление»: название из блока и сколько раз осталось.
pub(super) fn legendary(t: &Token) -> Option<(String, u8)> {
    let name = &monster(t)?
        .traits
        .iter()
        .find(|a| a.name.starts_with("Легендарное сопротивление"))?
        .name;
    Some((name.clone(), left(t, name, limit_of(name)?)))
}

/// Счётчик, из которого существо сотворит заклинание. `Ok(None)` — без предела.
pub(super) fn spell_source(t: &Token, spell: &str) -> R<Option<String>> {
    let mut refusal = None;
    for (key, limit, ids) in spells(t) {
        if !ids.iter().any(|id| id == spell) {
            continue;
        }
        let title = rules::spell(spell).map_or(spell, |s| s.name.as_str());
        match available(t, &key, title, limit) {
            Ok(()) => return Ok(Some(key)),
            Err(e) => refusal = Some(e),
        }
    }
    refusal.map_or(Ok(None), Err)
}

pub(super) fn spend_spell(w: &World, edits: &mut Changes, token: &str, source: Option<&str>) {
    if let Some(key) = source {
        charge(w, edits, token, key);
    }
}

/// Начало хода существа: к6 за каждое потраченное умение с перезарядкой.
pub(super) fn recharge(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
) -> R {
    let t = edits.token(w, pos).clone();
    if t.hp().is_some_and(|hp| hp.max > 0 && hp.current == 0) {
        return Ok(());
    }
    let mut now = counts(&t);
    for key in counts(&t).into_keys() {
        let Some(Refill::Die(from)) = limit_of(&key).map(|l| l.refill) else {
            continue;
        };
        let die = Formula::parse("1d6")?.roll(&mut w.rng).total;
        let ready = die >= i32::from(from);
        if ready {
            now.remove(&key);
        }
        let end = if ready {
            "снова готово"
        } else {
            "не перезарядилось"
        };
        let text = format!("{} · {key} · к6 = {die} · {end}", t.name);
        records.push(kinds::note(w, Audience::Master, text, records.len()));
    }
    store(edits.token(w, pos), &now);
    Ok(())
}

/// Отдых в кампании: перезарядку возвращает любой, «N/день» — долгий.
pub(crate) fn rest(w: &World, edits: &mut Changes, campaign: &str, long: bool) {
    for (si, sd) in w.scenes.iter().enumerate() {
        if sd.scene.campaign_id != campaign {
            continue;
        }
        for (ti, t) in sd.tokens.iter().enumerate() {
            let mut now = counts(t);
            if now.is_empty() {
                continue;
            }
            // Заклинания (`spell/…`) бывают только «N/день».
            now.retain(|key, _| {
                !long && limit_of(key).is_none_or(|limit| limit.refill == Refill::Day)
            });
            store(edits.token(w, (si, ti)), &now);
        }
    }
}

/// Все умения существа со счётом — для окна токена.
pub(super) fn list(w: &World, t: &Token) -> Vec<AbilityUses> {
    let own = w
        .npc(t)
        .filter(|_| beast_form(t).is_none())
        .map_or_else(Vec::new, |n| n.attacks);
    let block = monster(t).into_iter().flat_map(|m| {
        m.traits
            .iter()
            .chain(&m.actions)
            .chain(&m.bonus)
            .chain(&m.reactions)
            .map(|a| a.name.clone())
    });
    let spells = spells(t);
    let mut rows: Vec<(String, Limit, Vec<String>)> = Vec::new();
    for name in block.chain(own.into_iter().map(|a| a.name)) {
        if let Some(limit) = limit_of(&name)
            && !rows.iter().any(|(key, ..)| *key == name)
        {
            let covers = spells.iter().find(|(key, ..)| *key == name);
            rows.push((
                name,
                limit,
                covers.map_or_else(Vec::new, |(.., ids)| ids.clone()),
            ));
        }
    }
    for row in spells {
        if !rows.iter().any(|(key, ..)| *key == row.0) {
            rows.push(row);
        }
    }
    rows.into_iter()
        .map(|(key, limit, spells)| AbilityUses {
            left: left(t, &key, limit),
            max: most(t, limit),
            die: match limit.refill {
                Refill::Die(from) => Some(from),
                _ => None,
            },
            key,
            spells,
        })
        .collect()
}

impl Ctx<'_> {
    /// Мастер поправил остаток.
    pub(super) fn set_uses(&self, token: &str, ability: &str, left: u8) -> R {
        if ability == super::legendary::LEGENDARY {
            return self.set_legendary(token, left);
        }
        let mut w = self.lock();
        let pos = w.find_token(token).ok_or("Такого токена нет.")?;
        let t = &w.scenes[pos.0].tokens[pos.1];
        let row = list(&w, t)
            .into_iter()
            .find(|row| row.key == ability)
            .ok_or("У существа нет такого счётчика.")?;
        if left > row.max {
            return Err(format!("Больше {} использований не бывает.", row.max));
        }
        let mut now = counts(t);
        now.insert(ability.into(), row.max as i8 - left as i8);
        now.retain(|_, n| *n != 0);
        let mut edits = Changes::default();
        store(edits.token(&w, pos), &now);
        self.commit_battle(&mut w, edits, &[], None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(uses: u8, lair: u8, refill: Refill) -> Option<Limit> {
        Some(Limit { uses, lair, refill })
    }

    #[test]
    fn limits_are_read_from_titles() {
        for (title, expected) in [
            (
                "Огненное дыхание (Перезарядка 5-6)",
                limit(1, 1, Refill::Die(5)),
            ),
            ("Дыхание (перезарядка 4–6)", limit(1, 1, Refill::Die(4))),
            ("Паутина (Перезарядка\u{a0}6)", limit(1, 1, Refill::Die(6))),
            (
                "Облик (перезарядка после короткого или долгого отдыха)",
                limit(1, 1, Refill::Rest),
            ),
            ("Подчинение (2/день)", limit(2, 2, Refill::Day)),
            ("Сбор (1/День; Требует мешок душ)", limit(1, 1, Refill::Day)),
            (
                "Легендарное сопротивление (3/День, или 4/День в логове)",
                limit(3, 4, Refill::Day),
            ),
            ("2/день каждое:", limit(2, 2, Refill::Day)),
            ("По желанию:", None),
            ("Мультиатака", None),
        ] {
            assert_eq!(limit_of(title), expected, "{title}");
        }
    }

    /// Каждая пометка блока «перезарядка» и «N/день» понята.
    #[test]
    fn every_mark_in_the_bestiary_is_understood() {
        let mut found = 0;
        for m in crate::content::monsters() {
            let all = m.traits.iter().chain(&m.actions);
            for a in all.chain(&m.bonus).chain(&m.reactions).chain(&m.legendary) {
                let name = a.name.to_lowercase();
                let marked = name.contains("перезаряд") || name.contains("день");
                assert_eq!(limit_of(&a.name).is_some(), marked, "{}: {}", m.id, a.name);
                found += usize::from(marked);
            }
        }
        assert!(found > 130, "{found}");
    }
}
