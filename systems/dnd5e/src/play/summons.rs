//! Призыв: герой сотворяет заклинание призыва, выбирает существо и клетку.
//! Сервер проверяет заклинание, ячейку (или ритуал вне боя), дальность и
//! свободную клетку, ставит связанный токен существа и записывает, кто и до
//! какого срока его призвал. Токен хранится в сцене, поэтому призыв
//! восстанавливается при повторном открытии мира.

use super::battle::{NO_TOKEN, known_spell, spend_cast_slot, spend_initiate, start_concentration};
use super::*;
use crate::rules;
use crate::summons::{Means, SUMMON, Summon, SummonRule};
use rustforge_protocol::{MASTER_ID, ServerMsg, TokenDraft};

impl Ctx<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn summon(
        &self,
        actor: &str,
        hero: &str,
        rule: &SummonRule,
        creature: &str,
        cell: [i32; 2],
        source: &str,
        means: Means,
    ) -> R {
        let (creature, element) = crate::summons::parse_choice(rule.spell, creature);
        let mut inner = self.lock();
        let i = inner.editable(actor, hero)?;
        let c = inner.hero(i);
        let spell = rules::spell(rule.spell).ok_or("Нет такого заклинания.")?;
        if means != Means::Feature && !known_spell(&c, rule.spell) {
            return Err("Герой не знает этого заклинания.".into());
        }
        if c.derived.hp == 0 {
            return Err("Герой не может действовать при нуле хитов.".into());
        }
        if !crate::summons::creature(creature).is_some_and(|m| crate::summons::permitted(rule, m)) {
            return Err(format!("«{}» не призывает такое существо.", spell.name));
        }
        let m = crate::summons::creature(creature).ok_or("Такого существа нет в бестиарии.")?;
        // Дар мастера и «Посвящённый в магию» творят без ячейки.
        let slot = if means != Means::Slot {
            None
        } else {
            crate::casting::spell_slot(&c.sheet, &c.derived, spell, None)?
        };
        let hp = crate::summons::hit_points(rule.spell, m.hp, slot.unwrap_or(spell.level));
        super::battle::check_slot_turn(&inner, hero, slot)?;
        let (si, ti) = inner.find_token(source).ok_or(NO_TOKEN)?;
        let scene = &inner.scenes[si];
        if scene.scene.id != inner.scene_id_for(actor) {
            return Err(NO_TOKEN.into());
        }
        let from = &scene.tokens[ti];
        let grid = scene.scene.grid.clone();
        let size = i32::from(m.cells());
        let [col, row] = cell;
        if col < 0 || row < 0 || col + size > grid.cols as i32 || row + size > grid.rows as i32 {
            return Err("Клетка за краем карты.".into());
        }
        // Расстояние по клеткам: 5 фт за клетку, диагональ тоже 5 фт.
        let gap = |a: i32, a_size: i32, b: i32, b_size: i32| {
            (b - (a + a_size - 1)).max(a - (b + b_size - 1)).max(0)
        };
        let cells = gap(from.col, i32::from(from.size), col, size).max(gap(
            from.row,
            i32::from(from.size),
            row,
            size,
        ));
        if cells * 5 > i32::from(rule.range) {
            return Err(format!(
                "Слишком далеко: «{}» призывает не дальше {} фт.",
                spell.name, rule.range
            ));
        }
        let busy = |col: i32, row: i32, placed: &[[i32; 2]]| {
            scene.tokens.iter().any(|t| {
                let s = i32::from(t.size);
                col < t.col + s && t.col < col + size && row < t.row + s && t.row < row + size
            }) || placed.iter().any(|[c, r]| {
                col < c + size && *c < col + size && row < r + size && *r < row + size
            })
        };
        if busy(col, row, &[]) {
            return Err("Клетка занята.".into());
        }
        // Остальные существа — на ближайших свободных клетках в пределах дальности.
        let mut spots = vec![cell];
        'ring: for r in 1..=6i32 {
            for dr in -r..=r {
                for dc in -r..=r {
                    if spots.len() >= usize::from(rule.count.max(1)) {
                        break 'ring;
                    }
                    if dc.abs().max(dr.abs()) != r {
                        continue;
                    }
                    let (c, w) = (col + dc * size, row + dr * size);
                    let inside = c >= 0
                        && w >= 0
                        && c + size <= grid.cols as i32
                        && w + size <= grid.rows as i32;
                    let near = gap(from.col, i32::from(from.size), c, size).max(gap(
                        from.row,
                        i32::from(from.size),
                        w,
                        size,
                    )) * 5
                        <= i32::from(rule.range);
                    if inside && near && !busy(c, w, &spots) {
                        spots.push([c, w]);
                    }
                }
            }
        }
        let caster = inner.scenes[si].tokens[ti].clone();
        if self.countered(&inner, actor, &caster, spell)? {
            return Ok(());
        }
        // Новое существо того же заклинания заменяет прежнее.
        let previous: Vec<(String, String)> = inner
            .scenes
            .iter()
            .flat_map(|sd| {
                sd.tokens.iter().filter_map(|t| {
                    let s: Summon = t.system.get(SUMMON)?;
                    (s.hero == hero && s.spell == rule.spell)
                        .then(|| (sd.scene.id.clone(), t.id.clone()))
                })
            })
            .collect();
        if let Some(combat) = &inner.combat
            && previous
                .iter()
                .any(|(_, id)| combat.order.iter().any(|x| &x.token == id))
        {
            return Err("Прежнее существо в бою: сначала выведите его из боя.".into());
        }
        let campaign = scene.scene.campaign_id.clone();
        let until = rule.minutes.and_then(|minutes| {
            let (_, campaign) = inner.campaign_clock(&campaign).ok()?;
            Some(campaign.calendar.minute.saturating_add(minutes))
        });
        let hero_name = hero_name(&c);
        let summon = Summon {
            hero: hero.to_owned(),
            hero_name: hero_name.clone(),
            spell: rule.spell.to_owned(),
            spell_name: spell.name.clone(),
            circle: slot.unwrap_or(spell.level),
            element: element.map(str::to_owned),
            until,
            term: crate::summons::term(until),
        };
        let mut resources = std::collections::BTreeMap::new();
        resources.insert(
            HP.to_owned(),
            TokenHp {
                current: hp,
                max: hp,
                temp: 0,
            },
        );
        let many = spots.len() > 1;
        let mut tokens = Vec::new();
        for (n, [col, row]) in spots.iter().copied().enumerate() {
            let draft = TokenDraft {
                name: if many {
                    format!("{} {} ({hero_name})", m.name, n + 1)
                } else {
                    format!("{} ({hero_name})", m.name)
                },
                col,
                row,
                size: m.cells(),
                color: c.sheet.color.clone(),
                owner: c.owner.clone(),
                hidden: false,
                character: None,
                resources: resources.clone(),
                bars: vec![HP.to_owned()],
                legacy_hp: None,
                conditions: Vec::new(),
                stat: Some(m.id.clone()),
                image: None,
                vision: None,
                template: None,
                aura: None,
                facing: None,
                disposition: None,
            };
            let id = inner.fresh_id(None)?;
            let mut token = self.host.make_token(&inner, id, draft, &grid)?;
            token.system.set(SUMMON, Some(&summon));
            tokens.push(token);
        }
        let scene_id = inner.scenes[si].scene.id.clone();
        inner
            .store
            .transaction(|s| {
                for (_, old) in &previous {
                    s.delete_token(old)?;
                }
                for token in &tokens {
                    s.save_token(&scene_id, token)?;
                }
                Ok(())
            })
            .map_err(|e| {
                tracing::error!("не удалось призвать существо: {e:#}");
                "Не удалось сохранить призыв.".to_owned()
            })?;
        for (scene, old) in &previous {
            if let Some(sd) = inner.scene_mut(scene) {
                sd.tokens.retain(|t| &t.id != old);
            }
        }
        inner.scenes[si].tokens.extend(tokens.iter().cloned());
        let mut edits = Changes::default();
        if slot.is_none() && means == Means::Slot && spell.level > 0 {
            spend_initiate(&inner, &mut edits, i, spell);
        } else {
            spend_cast_slot(&inner, &mut edits, slot.map(|l| (i, l)));
        }
        start_concentration(&inner, &mut edits, source, spell, slot);
        // «Общее сопротивление»: заклинатель защищён от стихии духа.
        if let Some(element) = element
            && let Some(pos) = inner.find_token(source)
        {
            let round = inner.combat.as_ref().map_or(1, |c| c.round);
            edits
                .token(&inner, pos)
                .effects
                .push(rustforge_protocol::combat::TimedEffect {
                    condition: format!("{}:{element}", rule.spell),
                    until_round: round.saturating_add(600),
                    source: Some(source.to_owned()),
                    drops_temp_hp: false,
                    spell: Some(rule.spell.to_owned()),
                    circle: 0,
                });
        }
        // Призванные посреди боя вступают в него сразу.
        if let Some(mut combat) = inner.combat.clone().filter(|c| c.in_order(source)) {
            for token in &tokens {
                join(&mut inner, &mut combat, token, source, rule.spell)?;
            }
            edits.combat = Some(combat);
        }
        let how = if means == Means::Ritual {
            " ритуалом".to_owned()
        } else {
            slot.map_or_else(String::new, |l| format!(" (ячейка {l} круга)"))
        };
        let who = if tokens.len() > 1 {
            format!("{} ×{}", m.name, tokens.len())
        } else {
            m.name.clone()
        };
        let text = format!(
            "{hero_name} призывает: {who} — «{}»{how}. Срок: {}.",
            spell.name, summon.term
        );
        let record = entry(&inner, actor, Audience::Public, ChatBody::Text { text }, 0);
        self.commit_changes(&mut inner, edits, &[record], None, false)?;
        drop(inner);
        for (scene_id, id) in previous {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::TokenRemove { scene_id, id },
            ));
        }
        for token in tokens {
            self.send(Outbound::to(
                Visibility::Master,
                ServerMsg::TokenUpsert {
                    scene_id: scene_id.clone(),
                    token,
                },
            ));
        }
        Ok(())
    }

    /// Отпустить призванное существо: владелец героя-призывателя или мастер.
    pub(crate) fn dismiss(&self, actor: &str, token: &str) -> R {
        let mut inner = self.lock();
        let (si, ti) = inner.find_token(token).ok_or("Такого токена нет.")?;
        let t = &inner.scenes[si].tokens[ti];
        let summon: Summon = t.system.get(SUMMON).ok_or("Это не призванное существо.")?;
        if actor != MASTER_ID {
            inner.editable(actor, &summon.hero)?;
        }
        if inner
            .combat
            .as_ref()
            .is_some_and(|c| c.order.iter().any(|x| x.token == token))
        {
            return Err("Существо в бою: сначала выведите его из боя.".into());
        }
        let name = t.name.clone();
        inner.store.delete_token(token).map_err(|e| {
            tracing::error!("не удалось отпустить существо: {e:#}");
            "Не удалось отпустить существо.".to_owned()
        })?;
        inner.scenes[si].tokens.remove(ti);
        let scene_id = inner.scenes[si].scene.id.clone();
        let record = entry(
            &inner,
            actor,
            Audience::Public,
            ChatBody::Text {
                text: format!("{} отпускает: {name}.", summon.hero_name),
            },
            0,
        );
        self.commit_changes(&mut inner, Changes::default(), &[record], None, false)?;
        drop(inner);
        self.send(Outbound::to(
            Visibility::Master,
            ServerMsg::TokenRemove {
                scene_id,
                id: token.to_owned(),
            },
        ));
        Ok(())
    }
}

/// Поставить призванное существо в порядок ходов: сразу после хозяина или
/// по своему броску инициативы.
fn join(
    w: &mut World,
    combat: &mut rustforge_system_api::CombatState,
    token: &Token,
    master: &str,
    spell: &str,
) -> R {
    use rustforge_protocol::combat::Combatant;
    use rustforge_system_api::GameSystem as _;
    let lord = combat.order.iter().position(|x| x.token == master);
    let (at, initiative) = match lord.filter(|_| crate::summons::shares_initiative(spell)) {
        Some(i) => (i + 1, combat.order[i].initiative),
        None => {
            let formula = crate::Dnd5e.initiative_formula(w, token);
            let value = rustforge_core::dice::Formula::parse(&formula)?
                .roll(&mut w.rng)
                .total;
            let at = combat
                .order
                .iter()
                .position(|x| x.initiative < value)
                .unwrap_or(combat.order.len());
            (at, value)
        }
    };
    combat.order.insert(
        at,
        Combatant {
            token: token.id.clone(),
            initiative,
        },
    );
    if at <= combat.turn {
        combat.turn += 1;
    }
    let resources = crate::Dnd5e.turn_resources(w, token);
    combat.reset(&token.id, resources);
    Ok(())
}

/// Существа заклинаний с концентрацией исчезают, когда призыватель её теряет.
pub(super) fn sweep(w: &World, edits: &mut Changes) {
    let focus = |si: usize, ti: usize| {
        edits
            .tokens
            .get(&(si, ti))
            .unwrap_or(&w.scenes[si].tokens[ti])
            .concentration
            .as_ref()
            .map(|c| c.spell.clone())
    };
    let mut gone = Vec::new();
    for (si, sd) in w.scenes.iter().enumerate() {
        for t in &sd.tokens {
            let Some(s) = t.system.get::<Summon>(SUMMON) else {
                continue;
            };
            if !rules::spell(&s.spell).is_some_and(|sp| sp.concentration) {
                continue;
            }
            let held = w.scenes.iter().enumerate().any(|(ci, cd)| {
                cd.tokens.iter().enumerate().any(|(cti, c)| {
                    c.character.as_deref() == Some(s.hero.as_str())
                        && focus(ci, cti).is_some_and(|f| f == s.spell_name)
                })
            });
            if !held {
                gone.push((si, t.id.clone()));
            }
        }
    }
    for (si, id) in gone {
        let mut combat = edits.combat.clone().or_else(|| w.combat.clone());
        if let Some(c) = combat.as_mut()
            && let Some(pos) = c.order.iter().position(|x| x.token == id)
        {
            // Чей сейчас ход — того не убираем посреди хода.
            if pos == c.turn {
                continue;
            }
            c.order.remove(pos);
            if pos < c.turn {
                c.turn -= 1;
            }
            edits.combat = combat;
        }
        if !edits.removed_tokens.iter().any(|(_, x)| *x == id) {
            edits.removed_tokens.push((si, id));
        }
    }
}
