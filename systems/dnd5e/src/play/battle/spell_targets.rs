//! Одна проверка всех целей, одна затрата ячейки, одна запись изменений.
use super::*;

pub(super) fn from_sleep(w: &World, e: &TimedEffect) -> bool {
    matches!(e.condition.as_str(), "unconscious" | "incapacitated")
        && e.source
            .as_deref()
            .and_then(|s| w.token(s))
            .and_then(|t| t.concentration.as_ref())
            .is_some_and(|c| rules::spell("sleep").is_some_and(|sp| sp.name == c.spell))
}

pub(super) fn reveal(w: &World, edits: &mut Changes, caster: &Token) {
    let Some(pos) = w.find_token(&caster.id) else {
        return;
    };
    let Some(name) = rules::spell("invisibility").map(|s| &s.name) else {
        return;
    };
    for e in &caster.effects {
        if e.condition != "invisible" {
            continue;
        }
        if let Some(source) = e.source.as_deref().and_then(|id| w.token(id))
            && source
                .concentration
                .as_ref()
                .is_some_and(|c| &c.spell == name)
        {
            edits.token(w, pos).effects.retain(|effect| effect != e);
        }
    }
}

/// Сохраняем уже пройденное расстояние, когда эффект меняет скорость посреди хода.
pub(super) fn sync_budgets(w: &World, edits: &mut Changes) {
    let Some(combat) = w.combat.as_ref() else {
        return;
    };
    for (&(si, ti), t) in &mut edits.tokens {
        let old = &w.scenes[si].tokens[ti];
        if old.effects == t.effects || !combat.in_order(&t.id) {
            continue;
        }
        let gained = !has(old, "haste") && has(t, "haste");
        let lost = has(old, "haste") && !has(t, "haste");
        if lost {
            t.effects.push(TimedEffect {
                condition: "haste-fatigue".into(),
                until_round: combat.round + 2,
                source: None,
                drops_temp_hp: false,
                spell: None,
                circle: 0,
            });
        }
        let before = super::flight::move_speed(w, old);
        let after = super::flight::move_speed(w, t);
        let c = edits.combat.get_or_insert_with(|| combat.clone());
        if let Some(budget) = c.budgets.get_mut(&t.id) {
            if gained && !budget.iter().any(|r| r.id == "haste") {
                budget.push(rustforge_protocol::combat::TurnResource::new(
                    "haste",
                    "ускорение",
                    1,
                ));
            }
            if lost {
                budget.retain(|r| r.id != "haste");
            }
            if let Some(m) = budget.iter_mut().find(|r| r.movement)
                && before != after
            {
                let used = m.max.saturating_sub(m.left);
                m.max = if after == 0 {
                    0
                } else {
                    m.max.saturating_sub(before).saturating_add(after)
                };
                m.left = m.max.saturating_sub(used);
            }
        }
    }
}

fn duration(id: &str) -> u32 {
    match id {
        "darkvision" => 4800,
        "stoneskin" | "protection-from-poison" | "barkskin" | "longstrider" | "invisibility" => 600,
        "shield-of-faith" => 100,
        "power-word-stun" => u32::MAX,
        _ => 10,
    }
}

fn condition(id: &str) -> &str {
    match id {
        "hold-person" | "hold-monster" => "paralyzed",
        "sleep" => "incapacitated",
        "invisibility" | "greater-invisibility" => "invisible",
        "power-word-stun" => "stunned",
        _ => id,
    }
}

/// Эффекты заклинаний, которые мастер может наложить сам на время.
pub(super) fn grantable(id: &str) -> bool {
    matches!(
        id,
        "bless"
            | "bane"
            | "shield-of-faith"
            | "haste"
            | "slow"
            | "longstrider"
            | "barkskin"
            | "stoneskin"
            | "blur"
            | "darkvision"
            | "see-invisibility"
            | "protection-from-poison"
            | "divine-favor"
    )
}

/// Запись о повторном спасброске в конце хода.
fn repeated(w: &World, t: &Token, roll: Option<i32>, dc: u8, ok: bool, n: u32) -> ChatEntry {
    let audience = if w.player_sees(&t.id) {
        Audience::Public
    } else {
        Audience::Master
    };
    let text = format!(
        "{} · повторный спасбросок {} против СЛ {dc} · {}",
        t.name,
        roll.map_or_else(|| "автопровал".into(), |v| v.to_string()),
        if ok {
            "эффект снят"
        } else {
            "провал"
        }
    );
    entry(w, MASTER_ID, audience, ChatBody::Text { text }, n)
}

impl Ctx<'_> {
    /// Телепорт заклинателя: «Туманный шаг», «Переносящая дверь», свои
    /// телепорты мастера. Клетка должна быть свободной и в пределах `feet`.
    pub(super) fn misty_step(
        &self,
        actor: &str,
        source: &str,
        id: &str,
        feet: u16,
        [col, row]: [i32; 2],
        requested: Option<u8>,
    ) -> R {
        let mut w = self.lock();
        let (si, caster) = w.battle_source(actor, source)?;
        let spell = rules::spell(id).ok_or("Нет заклинания.")?;
        let slot = cast_slot(&w, &caster, &spell.id, requested)?;
        let scene = &w.scenes[si];
        let grid = &scene.scene.grid;
        let size = i32::from(caster.size);
        if col < 0 || row < 0 || col > grid.cols as i32 - size || row > grid.rows as i32 - size {
            return Err("Клетка за краем карты.".into());
        }
        let from = center(grid, &caster);
        let to = cell_center(grid, col, row, caster.size);
        let d = if matches!(grid.kind, rustforge_protocol::GridKind::Square) {
            (to.0 - from.0).abs().max((to.1 - from.1).abs())
        } else {
            geo::dist(from, to)
        };
        // «Переносящая дверь» переносит и в место, которое описали, а не видят.
        let sight = id == "misty-step";
        if d == 0.
            || d * grid.feet as f32 > f32::from(feet) * grid.size as f32 + 0.01
            || (sight
                && (geo::blocked(from, to, &segs(&scene.walls, |b| b.sight))
                    || has(&caster, "blinded")))
        {
            return Err(format!("Выберите клетку в пределах {feet} футов."));
        }
        if scene.tokens.iter().any(|t| {
            t.id != source
                && t.col < col + size
                && col < t.col + i32::from(t.size)
                && t.row < row + size
                && row < t.row + i32::from(t.size)
        }) {
            return Err("Для телепортации нужна свободная клетка.".into());
        }
        if self.countered(&w, actor, &caster, spell)? {
            return Ok(());
        }
        let mut edits = Changes::default();
        let t = edits.token(&w, w.find_token(source).ok_or(NO_TOKEN)?);
        t.col = col;
        t.row = row;
        t.conditions.retain(|id| id != "grappled");
        t.effects.retain(|e| e.condition != "grappled");
        pay_spell(&w, &mut edits, &caster, spell, slot);
        let audience = if w.player_sees(source) {
            Audience::Public
        } else {
            Audience::Master
        };
        let record = entry(
            &w,
            actor,
            audience,
            ChatBody::Text {
                text: format!("{} · {}", caster.name, spell.name),
            },
            0,
        );
        self.commit_battle(&mut w, edits, &[record], None)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn spell_targets(
        &self,
        actor: &str,
        source: &str,
        id: &str,
        ids: &[String],
        requested: Option<u8>,
        point: Option<[i32; 2]>,
        form: Option<&str>,
    ) -> R {
        let mut w = self.lock();
        let (si, caster) = w.battle_source(actor, source)?;
        let hero = w.hero_on(&caster).ok_or("Нет героя.")?;
        let sp = rules::spell(id).ok_or("Нет заклинания.")?;
        if !known_spell(&hero, id) || hero.derived.hp == 0 {
            return Err("Заклинание недоступно.".into());
        }
        let stats = hero
            .derived
            .spellcasting
            .as_ref()
            .ok_or("Не определена характеристика заклинателя.")?;
        let recalled = super::recall(&w, &caster.id, id);
        let slot = if recalled.is_some() {
            None
        } else {
            cast_slot(&w, &caster, id, requested)?
        };
        let circle = recalled.unwrap_or_else(|| slot.map_or(sp.level, |s| s.1));
        let max = usize::from(
            crate::casting::group_limit(id, circle, hero.sheet.level)
                .ok_or("Нельзя выбрать группу.")?,
        );
        if ids.is_empty() || ids.len() > max || (id == "magic-missile" && ids.len() != max) {
            return Err(format!(
                "Проверьте число целей для «{}» (до {max}).",
                sp.name
            ));
        }
        let scene = &w.scenes[si];
        let round = w
            .combat
            .as_ref()
            .filter(|c| c.scene_id == scene.scene.id)
            .map_or(1, |c| c.round);
        let grid = &scene.scene.grid;
        let walls = segs(&scene.walls, |b| b.sight);
        let mut origin = center(grid, &caster);
        let area = match id {
            "mass-cure-wounds" => Some((60., 30.)),
            "slow" => Some((120., 20.)),
            "sleep" => Some((60., 5.)),
            _ => None,
        };
        if let Some((reach, _)) = area {
            let [x, y] = point.ok_or("Отметьте центр области.")?;
            if x < 0 || y < 0 || x >= grid.cols as i32 || y >= grid.rows as i32 {
                return Err("Выберите точку на карте.".into());
            }
            let p = cell_center(grid, x, y, 1);
            if geo::dist(origin, p) * grid.feet as f32 > reach * grid.size as f32 + 0.01
                || geo::blocked(origin, p, &walls)
            {
                return Err("Центр области недоступен.".into());
            }
            origin = p;
        }
        let mut selected: Vec<(usize, Token, u8)> = vec![];
        for (n, key) in ids.iter().enumerate() {
            let (ti, t) = scene
                .tokens
                .iter()
                .enumerate()
                .find(|(_, t)| {
                    t.id == *key && (actor == MASTER_ID || key == source || w.player_sees(key))
                })
                .ok_or("Цель недоступна.")?;
            if let Some((_, prev, count)) = selected.iter_mut().find(|(_, old, _)| {
                old.id == *key || (t.character.is_some() && old.character == t.character)
            }) {
                if id != "magic-missile" || prev.id != *key {
                    return Err("Выберите разных существ.".into());
                }
                *count += 1;
                continue;
            }
            let reach = if n > 0 && id == "chain-lightning" {
                30
            } else {
                crate::casting::target_range(sp, hero.sheet.level)
                    .or_else(|| range_in(&sp.range).map(|r| r.0))
                    .ok_or("Не задана дистанция.")?
            };
            let to = center(grid, t);
            // Высота считается от заклинателя; цепь и облака — от точки на карте.
            if area.is_none()
                && n == 0
                && super::flight::height_gap(grid, &caster, t) > f32::from(reach)
            {
                return Err(format!("{} слишком высоко.", t.name));
            }
            let d = if (area.is_none() && matches!(grid.kind, rustforge_protocol::GridKind::Square))
                || id == "slow"
            {
                (to.0 - origin.0).abs().max((to.1 - origin.1).abs())
            } else {
                geo::dist(origin, to)
            };
            if d * grid.feet as f32
                > area.map_or(reach as f32, |(_, radius)| radius) * grid.size as f32 + 0.01
                || geo::blocked(origin, to, &walls)
            {
                return Err(format!("{} вне досягаемости или за стеной.", t.name));
            }
            if id == "chain-lightning" && n == 0 {
                origin = to
            }
            selected.push((ti, t.clone(), 1));
        }
        let beast = if id == "polymorph" {
            let m = form
                .and_then(hero::forms::beast)
                .filter(|m| m.kind.to_lowercase().starts_with("зверь"))
                .ok_or("Выберите зверя из бестиария.")?;
            let target = &selected[0].1;
            if beast_form(target).is_some()
                || !target.hp().is_some_and(|h| h.current > 0 && h.temp == 0)
            {
                return Err("Для превращения нужна цель с хитами. Если уже есть временные хиты, согласуйте их замену с мастером.".into());
            }
            let limit = w
                .hero_on(target)
                .map(|h| f32::from(h.sheet.level))
                .or_else(|| monster(target).and_then(|v| challenge(&v.cr)))
                .ok_or("Не определён уровень или ПО цели.")?;
            if challenge(&m.cr).is_none_or(|cr| cr > limit) {
                return Err("ПО зверя выше уровня или ПО цели.".into());
            }
            Some(m)
        } else {
            None
        };
        let scene_id = scene.scene.id.clone();
        if self.slow_failure(&mut w, actor, &caster, sp, slot)? {
            return Ok(());
        }
        let mut edits = Changes::default();
        let mut records = vec![];
        start_concentration(&w, &mut edits, source, sp, Some(circle));

        let public = scene_id == w.active && w.player_sees(source);
        let shared = if matches!(
            id,
            "mass-healing-word" | "mass-cure-wounds" | "chain-lightning" | "prayer-of-healing"
        ) {
            let formula = crate::casting::spell_formula(sp, hero.sheet.level, Some(circle))
                .ok_or("Нет формулы.")?;
            // «Молитва исцеления» — ровно 2d8 (+1d8 за круг) без модификатора.
            let modifier = if !matches!(id, "chain-lightning" | "prayer-of-healing") {
                i32::from(hero.derived.mods[stats.ability.index()])
            } else {
                0
            };
            let parsed = Formula::parse(&formula)?;
            let rolled = (parsed.roll(&mut w.rng).total + modifier).max(0) as u16;
            (rolled, (parsed.max() + modifier).max(0) as u16)
        } else {
            (0, 0)
        };
        let (shared, shared_max) = shared;
        for (ti, t, count) in selected {
            let pos = (si, ti);
            let audience = if public && w.player_sees(&t.id) {
                Audience::Public
            } else {
                Audience::Master
            };
            let mut notes = vec![];
            let text = match id {
                "polymorph" => {
                    let m = beast.ok_or("Нет формы.")?;
                    if save(&mut w, &t, Ability::Wis, stats.dc)?.0 {
                        edits.break_concentration(&w, w.find_token(source).unwrap());
                        "успешный спасбросок".into()
                    } else {
                        let target = edits.token(&w, pos);
                        let mut hp = target.hp().ok_or("У цели нет хитов.")?;
                        hp.temp = m.hp;
                        target.set_hp(Some(hp));
                        target.effects.push(TimedEffect {
                            condition: format!("polymorph:{}", m.id),
                            source: Some(source.into()),
                            until_round: round.saturating_add(600),
                            drops_temp_hp: true,
                            spell: None,
                            circle: 0,
                        });
                        format!("{} · {} временных хитов", m.name, m.hp)
                    }
                }
                "magic-missile" if has(&t, "shield") => "защита щитом".to_owned(),
                "magic-missile" => {
                    let f = format!("{count}d4+{count}");
                    let roll = Formula::parse(&f)?.roll(&mut w.rng);
                    let damage = adjust_damage(&w, &t, roll.total as u16, "силов");
                    if damage > 0 {
                        edits.apply_hp(&mut w, pos, HpChange::Damage(damage), false, &mut notes)?;
                    }
                    records.push(entry(
                        &w,
                        actor,
                        audience,
                        ChatBody::Roll {
                            label: Some(format!(
                                "{} · {} → {} · {count} стрел, {damage} урона",
                                caster.name, sp.name, t.name
                            )),
                            roll,
                            effect: None,
                        },
                        records.len() as u32,
                    ));
                    for mut note in notes {
                        note.id = w.next_chat.saturating_add(records.len() as u32);
                        records.push(note)
                    }
                    continue;
                }
                "chain-lightning" => {
                    let (passed, _) = save(&mut w, &t, Ability::Dex, stats.dc)?;
                    let amount =
                        adjust_damage(&w, &t, if passed { shared / 2 } else { shared }, "электр");
                    if amount > 0 {
                        edits.apply_hp(&mut w, pos, HpChange::Damage(amount), false, &mut notes)?;
                    }
                    format!(
                        "{} · {amount} урона",
                        if passed { "успех" } else { "провал" }
                    )
                }
                _ if crate::magic::recipe(id).is_some()
                    && crate::casting::area_rule(id).is_none()
                    && !super::recipe::NATIVE.contains(&id) =>
                {
                    let cast = super::recipe::Cast {
                        caster: &caster,
                        spell: sp,
                        recipe: crate::magic::recipe(id).expect("проверено выше"),
                        dc: stats.dc,
                        modifier: i32::from(hero.derived.mods[stats.ability.index()]),
                        level: hero.sheet.level,
                        circle,
                        round,
                        variant: form,
                    };
                    super::recipe::apply(&mut w, &mut edits, &mut notes, pos, &t, &cast)?
                }
                "mass-healing-word" | "mass-cure-wounds" | "prayer-of-healing" => {
                    let old = t.hp().ok_or("Не заданы хиты.")?;
                    let heal = if super::max_heal(&t) {
                        shared_max
                    } else {
                        shared
                    };
                    edits.apply_hp(&mut w, pos, HpChange::Heal(heal), false, &mut notes)?;
                    format!("+{} хитов", heal.min(old.max.saturating_sub(old.current)))
                }
                _ => {
                    let save_ability = match id {
                        "bane" => Some(Ability::Cha),
                        "hold-person" | "hold-monster" | "slow" | "sleep" => Some(Ability::Wis),
                        _ => None,
                    };
                    let saved = if !kinds::reaches(&w, &mut notes, &t, sp) {
                        true
                    } else if let Some(a) = save_ability {
                        save(&mut w, &t, a, stats.dc)?.0
                    } else {
                        false
                    };
                    let stop =
                        id == "power-word-stun" && t.hp().ok_or("Не заданы хиты.")?.current > 150;
                    let effect = if stop {
                        "power-word-stop"
                    } else {
                        condition(id)
                    };
                    let immune = (id == "sleep"
                        && w.hero_on(&t).is_some_and(|h| h.sheet.species == "elf"))
                        || monster(&t).is_some_and(|m| match effect {
                            "incapacitated" => m.immune.to_lowercase().contains("истощен"),
                            "stunned" => m.immune.to_lowercase().contains("ошелом"),
                            "paralyzed" => m.immune.to_lowercase().contains("парализ"),
                            _ => false,
                        });
                    if saved {
                        "успешный спасбросок".into()
                    } else if immune {
                        "иммунитет".into()
                    } else {
                        if matches!(effect, "paralyzed" | "stunned" | "incapacitated") {
                            edits.break_concentration(&w, pos);
                        }
                        let mark_end = if matches!(id, "hunters-mark" | "hex") {
                            edits
                                .token(&w, w.find_token(source).unwrap())
                                .concentration
                                .as_ref()
                                .map(|c| c.until_round)
                        } else {
                            None
                        };
                        let target = edits.token(&w, pos);
                        if id == "protection-from-poison" {
                            target.conditions.retain(|v| v != "poisoned");
                            target.effects.retain(|e| e.condition != "poisoned");
                        }
                        let owner = (sp.concentration || id == "power-word-stun")
                            .then(|| source.to_owned());
                        target
                            .effects
                            .retain(|e| e.condition != effect || e.source != owner);
                        target.effects.push(TimedEffect {
                            condition: effect.into(),
                            source: owner,
                            until_round: mark_end.unwrap_or_else(|| {
                                round.saturating_add(if stop { 1 } else { duration(id) })
                            }),
                            drops_temp_hp: false,
                            spell: None,
                            circle: 0,
                        });
                        if stop {
                            "скорость 0".into()
                        } else {
                            "эффект наложен".into()
                        }
                    }
                }
            };
            records.push(entry(
                &w,
                actor,
                audience,
                ChatBody::Text {
                    text: format!("{} · {} → {} · {text}", caster.name, sp.name, t.name),
                },
                records.len() as u32,
            ));
            for mut note in notes {
                note.id = w.next_chat.saturating_add(records.len() as u32);
                records.push(note)
            }
        }
        pay_spell(&w, &mut edits, &caster, sp, slot);
        if let Some((si, _)) = w.find_token(source) {
            super::zones::auras(&w, &mut edits, si);
        }
        self.commit_battle(&mut w, edits, &records, None)?;
        if id == "command" {
            // Вне боя следующего хода не будет: приказ исполняется сразу.
            for target in ids {
                if !w.combat.as_ref().is_some_and(|c| c.in_order(target)) {
                    self.obey(&mut w, target)?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn spell_turn(
        &self,
        w: &mut World,
        ended: Option<&str>,
        started: Option<&str>,
    ) -> R {
        let mut edits = Changes::default();
        let mut records = vec![];
        if let Some(pos) = ended.and_then(|t| w.find_token(t)) {
            let t = w.scenes[pos.0].tokens[pos.1].clone();
            if has(&t, "haste-fatigue") {
                let round = w.combat.as_ref().map_or(0, |c| c.round);
                edits
                    .token(w, pos)
                    .effects
                    .retain(|e| e.condition != "haste-fatigue" || e.until_round > round + 1);
            }
            if has(&t, super::flight::DISENGAGED) {
                edits
                    .token(w, pos)
                    .effects
                    .retain(|e| e.condition != super::flight::DISENGAGED);
            }
            if has(&t, command::OBEYS) {
                edits
                    .token(w, pos)
                    .effects
                    .retain(|e| e.condition != command::OBEYS);
            }
            for e in &t.effects {
                if let Some((ability, dc)) = super::ability::repeat_save(e) {
                    let (ok, n) = save(w, &t, ability, dc)?;
                    if ok {
                        edits.token(w, pos).effects.retain(|eff| eff != e);
                    }
                    let record = repeated(w, &t, n, dc, ok, records.len() as u32);
                    records.push(record);
                    continue;
                }
                let Some(caster) = e.source.as_deref().and_then(|s| w.token(s)) else {
                    continue;
                };
                let ability = match e.condition.as_str() {
                    "stunned" => Ability::Con,
                    "paralyzed" | "slow" => Ability::Wis,
                    "incapacitated" if from_sleep(w, e) => Ability::Wis,
                    _ => match super::recipe::repeat_save(e) {
                        Some(a) => a,
                        None => continue,
                    },
                };
                let Some(stats) = w
                    .hero_on(caster)
                    .and_then(|h| h.derived.spellcasting.clone())
                else {
                    continue;
                };
                let (ok, n) = save(w, &t, ability, stats.dc)?;
                if ok {
                    edits.token(w, pos).effects.retain(|eff| eff != e);
                } else if from_sleep(w, e)
                    && let Some(active) =
                        edits.token(w, pos).effects.iter_mut().find(|eff| *eff == e)
                {
                    active.condition = "unconscious".into();
                }
                let record = repeated(w, &t, n, stats.dc, ok, records.len() as u32);
                records.push(record);
            }
        }
        super::zones::turn_changed(w, &mut edits, &mut records, ended, started)?;
        if let Some(id) = started {
            self.cross_fields(w, id, &[], true)?;
        }
        if let Some(pos) = started.and_then(|t| w.find_token(t)) {
            let token = w.scenes[pos.0].tokens[pos.1].clone();
            // «Щит» и «Уклонение» держатся до начала своего хода.
            let over = ["shield", "dodging"];
            if has_any(&token, &over) {
                let t = edits.token(w, pos);
                t.effects.retain(|e| !over.contains(&e.condition.as_str()));
                t.conditions.retain(|c| !over.contains(&c.as_str()));
            }
            if has(&token, "burning") && token.hp().is_some_and(|hp| hp.current > 0) {
                burn(w, &mut edits, &mut records, pos, &token)?;
            }
            let temp = token
                .effects
                .iter()
                .filter(|e| e.condition == "heroism")
                .filter_map(|e| w.token(e.source.as_deref()?))
                .filter_map(|c| w.hero_on(c))
                .filter_map(|c| {
                    Some(
                        c.derived.mods[c.derived.spellcasting.as_ref()?.ability.index()].max(0)
                            as u16,
                    )
                })
                .max();
            if let Some(n) = temp
                && token.hp().is_some_and(|hp| n > hp.temp)
            {
                edits.apply_hp(w, pos, HpChange::SetTemp(n), false, &mut records)?;
            }
        }
        if !edits.tokens.is_empty() || !records.is_empty() {
            self.commit_battle(w, edits, &records, None)?;
        }
        if let Some(id) = started {
            self.obey(w, id)?;
        }
        Ok(())
    }
}

/// Горение (SRD 5.2.1): 1d4 урона огнём в начале хода горящего.
fn burn(
    w: &mut World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    pos: (usize, usize),
    t: &Token,
) -> R {
    let roll = Formula::parse("1d4")?.roll(&mut w.rng).total as u16;
    let fire = adjust_damage(w, t, roll, "огн");
    let audience = if w.player_sees(&t.id) {
        Audience::Public
    } else {
        Audience::Master
    };
    let text = format!("{} горит · {fire} урона", t.name);
    records.push(entry(
        w,
        MASTER_ID,
        audience,
        ChatBody::Text { text },
        records.len() as u32,
    ));
    if fire > 0 {
        let mut notes = vec![];
        edits.apply_hp(w, pos, HpChange::Damage(fire), false, &mut notes)?;
        for mut note in notes {
            note.id = w.next_chat.saturating_add(records.len() as u32);
            records.push(note);
        }
    }
    Ok(())
}
