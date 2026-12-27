//! Области существуют ровно столько, сколько их источник поддерживает заклинание.
use super::*;

pub(super) fn silent(w: &World, t: &Token) -> bool {
    let Some((si, _)) = w.find_token(&t.id) else {
        return false;
    };
    let sd = &w.scenes[si];
    let grid = &sd.scene.grid;
    let px = grid.size as f32 / grid.feet.max(1) as f32;
    sd.tokens
        .iter()
        .filter_map(|s| s.concentration.as_ref())
        .filter(|c| c.traits.silences)
        .filter_map(|c| c.area.as_ref())
        .any(|a| includes(a, px, center(grid, t)))
}

/// Есть ли у заклинания вербальный компонент.
pub(super) fn spoken(sp: &crate::srd::Spell) -> bool {
    sp.components
        .split('(')
        .next()
        .unwrap_or("")
        .split(',')
        .any(|c| c.trim() == "В")
}

pub(super) fn check_voice(w: &World, t: &Token, spell: &str) -> R {
    if rules::spell(spell).is_some_and(spoken) && silent(w, t) {
        return Err("В области «Тишины» нельзя произнести вербальный компонент.".into());
    }
    Ok(())
}

impl Ctx<'_> {
    /// Токен прошёл по клеткам: зоны заклинаний, паутина, шипы.
    pub(crate) fn walk_fields(&self, w: &mut World, id: &str, path: &[[i32; 2]]) -> R {
        let deed = Deed::Zones {
            token: id.into(),
            path: path.to_vec(),
        };
        self.judge_in(w, deed).map(|_| ())
    }

    /// Вход в зоны заклинаний и движение своей ауры.
    pub(super) fn enter_zones(&self, w: &mut World, id: &str, path: &[[i32; 2]]) -> R {
        let Some(pos) = w.find_token(id) else {
            return Ok(());
        };
        let sd = &w.scenes[pos.0];
        let grid = sd.scene.grid.clone();
        if sd.tokens[pos.1]
            .effects
            .iter()
            .any(|e| e.condition == "mage-hand")
        {
            let mut edits = Changes::default();
            if super::hand::check_reach(edits.token(w, pos), &grid, path) {
                resist::refundable(|| self.commit_battle(w, edits, &[], None))?;
            }
        }
        if path.len() > 1 {
            let mut edits = Changes::default();
            let mut records = Vec::new();
            super::zones::moved(w, &mut edits, &mut records, id, path)?;
            if !edits.tokens.is_empty() || !records.is_empty() {
                self.commit_battle(w, edits, &records, None)?;
            }
        }
        Ok(())
    }

    /// Паутина и шипы на пути; `start` — существо начинает в них ход.
    pub(super) fn cross_fields(
        &self,
        w: &mut World,
        id: &str,
        path: &[[i32; 2]],
        start: bool,
    ) -> R {
        let Some(pos) = w.find_token(id) else {
            return Ok(());
        };
        let sd = &w.scenes[pos.0];
        let grid = sd.scene.grid.clone();
        let t = sd.tokens[pos.1].clone();
        let fields: Vec<_> = sd
            .tokens
            .iter()
            .filter_map(|s| {
                let focus = s.concentration.as_ref()?;
                let a = focus.area.as_ref()?;
                if !area_is(a, "spike-growth") && !area_is(a, "web") {
                    return None;
                }
                // Шипы растут из земли; паутина — куб 20 футов.
                if t.elevation > if area_is(a, "web") { 20 } else { 0 } {
                    return None;
                }
                let id = if area_is(a, "web") {
                    "web"
                } else {
                    "spike-growth"
                };
                let dc = w.hero_on(s)?.system.stats(id)?.dc;
                Some((s.id.clone(), a.clone(), focus.until_round, dc))
            })
            .collect();
        if fields.is_empty() {
            return Ok(());
        }
        let px = grid.size as f32 / grid.feet.max(1) as f32;
        let end = [t.col, t.row];
        let route = if start {
            vec![end]
        } else {
            let Some(last) = path.iter().rposition(|c| *c == end) else {
                return Ok(());
            };
            path[..=last].to_vec()
        };
        let public = w.player_sees(id);
        let mut edits = Changes::default();
        let mut records = Vec::new();
        let mut traveled = 0;
        let own_turn = w.combat.as_ref().is_none_or(|c| c.current() == Some(id));
        for (n, &[x, y]) in route.iter().enumerate() {
            if !start && n == 0 {
                continue;
            }
            let point = cell_center(&grid, x, y, t.size);
            let prev = route[n.saturating_sub(1)];
            let before = cell_center(&grid, prev[0], prev[1], t.size);
            let mut thorns = false;
            let mut stuck = false;
            for (source, area, until, dc) in &fields {
                let inside = includes(area, px, point);
                if area_is(area, "spike-growth") {
                    thorns |= inside && !start;
                    continue;
                }
                if !inside {
                    if t.effects
                        .iter()
                        .any(|e| e.condition == "restrained" && e.source.as_ref() == Some(source))
                    {
                        edits.token(w, pos).effects.retain(|e| {
                            e.condition != "restrained" || e.source.as_ref() != Some(source)
                        });
                    }
                    continue;
                }
                if !start && (!own_turn || includes(area, px, before)) {
                    continue;
                }
                let (passed, _) = save(w, &t, Ability::Dex, *dc)?;
                let immune = !passed && kinds::immune(&t, "restrained");
                if !passed && !immune {
                    let target = edits.token(w, pos);
                    target.effects.retain(|e| {
                        e.condition != "restrained" || e.source.as_ref() != Some(source)
                    });
                    target.effects.push(TimedEffect {
                        condition: "restrained".into(),
                        source: Some(source.clone()),
                        until_round: *until,
                        drops_temp_hp: false,
                        spell: None,
                        circle: 0,
                    });
                    stuck = true;
                }
                records.push(entry(
                    w,
                    MASTER_ID,
                    if public {
                        Audience::Public
                    } else {
                        Audience::Master
                    },
                    ChatBody::Text {
                        text: format!(
                            "{} · Паутина · спасбросок Ловкости против СЛ {dc} · {}",
                            t.name,
                            match (passed, immune) {
                                (true, _) => "успех",
                                (_, true) => "иммунитет",
                                _ => "опутан",
                            }
                        ),
                    },
                    records.len() as u32,
                ));
            }
            if thorns && t.hp().is_some() {
                traveled += grid.feet;
                while traveled >= 5 {
                    traveled -= 5;
                    let base = Formula::parse("2d4")?.roll(&mut w.rng).total as u16;
                    let amount = adjust_damage(w, &t, base, "колющ");
                    records.push(entry(
                        w,
                        MASTER_ID,
                        if public {
                            Audience::Public
                        } else {
                            Audience::Master
                        },
                        ChatBody::Text {
                            text: format!("{} · Шипы · {amount} колющего урона", t.name),
                        },
                        records.len() as u32,
                    ));
                    edits.apply_hp(w, pos, HpChange::Damage(amount), false, &mut records)?;
                    if edits.token(w, pos).hp().is_some_and(|hp| hp.current == 0) {
                        stuck = true;
                        break;
                    }
                }
            }
            if stuck && !start {
                let target = edits.token(w, pos);
                target.col = x;
                target.row = y;
                break;
            }
        }
        if !records.is_empty() || !edits.tokens.is_empty() {
            self.commit_battle(w, edits, &records, None)?;
        }
        Ok(())
    }
}
