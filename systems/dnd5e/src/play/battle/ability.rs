//! Способности существ со спасброском (дыхание, паутина, взгляд): сервер
//! сам бросает урон и спасброски, снимает хиты и накладывает состояния.
//! Так же действуют призванные существа — по командам хозяина.
use super::*;
use crate::abilities::{self, SaveAbility, Term};
use crate::summons::{SUMMON, Summon};

/// Куда направлена способность.
pub(super) enum Aim<'a> {
    Target(&'a str),
    Area {
        placement: PlacedArea,
        /// Номер запроса предпросмотра: показать цели и ничего не делать.
        preview: Option<u32>,
    },
}

/// Способность со спасброском, которую сейчас применяют.
pub(super) struct Feat<'a> {
    pub name: &'a str,
    /// Как назвать в летописи.
    pub head: &'a str,
    pub rule: SaveAbility,
    /// Сначала телепортироваться сюда: область считается от нового места.
    pub leap: Option<[i32; 2]>,
    /// Чем платит герой, когда цели и место уже проверены.
    pub price: Vec<resist::Price>,
}

/// Ресурс оставшихся атак «Мультиатаки» в этом ходу.
pub(super) const MULTI: &str = "multiattack";
/// Метка эффекта от способности существа. С повторным спасброском —
/// `save:<характеристика>:<СЛ>`.
const REPEAT: &str = "save:";

/// Характеристика и СЛ повторного спасброска от способности существа.
pub(super) fn repeat_save(e: &TimedEffect) -> Option<(Ability, u8)> {
    let (ability, dc) = e.spell.as_deref()?.strip_prefix(REPEAT)?.split_once(':')?;
    let dc = dc.strip_suffix(class::deeds::HURT).unwrap_or(dc);
    let index: usize = ability.parse().ok()?;
    let ability = [
        Ability::Str,
        Ability::Dex,
        Ability::Con,
        Ability::Int,
        Ability::Wis,
        Ability::Cha,
    ]
    .into_iter()
    .find(|a| a.index() == index)?;
    Some((ability, dc.parse().ok()?))
}

/// Эффект, который снимает первый же урон.
pub(super) fn till_hurt(e: &TimedEffect) -> bool {
    e.spell
        .as_deref()
        .is_some_and(|s| s.ends_with(class::deeds::HURT))
}

fn own_turn(term: Term) -> bool {
    matches!(term, Term::OwnStart | Term::OwnEnd)
}

fn term_mark(term: Term) -> &'static str {
    match term {
        Term::Rounds => REPEAT,
        Term::OwnStart => terms::OWN_START,
        Term::OwnEnd => terms::OWN_END,
        Term::SourceEnd => terms::SOURCE_END,
    }
}

/// Действие существа по названию из бестиария.
pub(super) fn action(t: &Token, name: &str) -> Option<&'static crate::content::Named> {
    monster(t)?.actions.iter().find(|a| a.name == name)
}

/// Способность со спасброском, если действие именно такое. Своя атака НПЦ
/// с тем же названием важнее блока из бестиария.
pub(super) fn save_rule(w: &World, t: &Token, name: &str) -> Option<SaveAbility> {
    let own = beast_form(t).is_none()
        && w.npc(t)
            .is_some_and(|n| n.attacks.iter().any(|a| a.name == name));
    if own {
        return None;
    }
    abilities::save_ability(action(t, name)?)
}

/// Призыв, бонус атаки и СЛ заклинаний призывателя.
pub(super) fn summoner(w: &World, t: &Token) -> Option<(Summon, i32, u8)> {
    let s: Summon = t.system.get(SUMMON)?;
    let hero = w.hero_by_id(&s.hero)?;
    let stats = hero.system.stats(&s.spell)?;
    let (attack, dc) = (i32::from(stats.attack), stats.dc);
    Some((s, attack, dc))
}

/// Сторона в бою: герои, их призванные существа и токены игроков — или
/// существа мастера.
pub(super) fn players_side(t: &Token) -> bool {
    t.character.is_some() || t.owner.is_some() || t.system.get::<Summon>(SUMMON).is_some()
}

/// Область «на себя»: откуда исходит и куда смотрит. Конус и линия
/// начинаются у заклинателя, куб примыкает к нему с выбранной стороны.
/// Направление — от первого щелчка ко второму, а если щелчок был один,
/// от заклинателя к нему.
pub(super) fn aim_from(
    grid: &rustforge_protocol::Grid,
    caster: &Token,
    area: &mut PlacedArea,
    shape: AreaShape,
    feet: u16,
) -> R {
    let from = center(grid, caster);
    let cell = grid.size as f32;
    if matches!(shape, AreaShape::Sphere | AreaShape::Cylinder) {
        (area.x, area.y) = from;
        (area.tx, area.ty) = (from.0 + cell, from.1);
        return Ok(());
    }
    let mut way = (area.tx - area.x, area.ty - area.y);
    if way.0.hypot(way.1) < f32::EPSILON {
        way = (area.x - from.0, area.y - from.1);
    }
    let length = way.0.hypot(way.1);
    if !length.is_finite() || length < f32::EPSILON {
        return Err("Укажите направление: щёлкните в стороне от заклинателя.".into());
    }
    (area.x, area.y) = from;
    if shape == AreaShape::Cube {
        let side = f32::from(feet) * cell / grid.feet.max(1) as f32;
        let body = cell * f32::from(caster.size.max(1));
        let reach = (side + body) / 2.0;
        let longest = way.0.abs().max(way.1.abs());
        // Куб стоит по клеткам, иначе сбоку цеплял бы лишний ряд.
        let snap = |v: f32| {
            let shift = v / longest * reach;
            if shift.abs() >= reach - 0.01
                || !matches!(grid.kind, rustforge_protocol::GridKind::Square)
            {
                return shift;
            }
            let half = (reach / cell).fract() * cell;
            ((shift - half) / cell).round() * cell + half
        };
        area.x += snap(way.0);
        area.y += snap(way.1);
    }
    area.tx = area.x + way.0 / length * cell;
    area.ty = area.y + way.1 / length * cell;
    Ok(())
}

/// Линия шире пяти футов — несколько соседних.
fn widen(area: &mut PlacedArea, width: u16, px: f32) {
    let more = (width / 5).saturating_sub(1);
    let (dx, dy) = (area.tx - area.x, area.ty - area.y);
    let long = dx.hypot(dy);
    if more == 0 || long < f32::EPSILON {
        return;
    }
    let side = (-dy / long * 5. * px, dx / long * 5. * px);
    let first = -f32::from(more) / 2.;
    let shift = |n: f32| (side.0 * n, side.1 * n);
    let (x, y) = (area.x, area.y);
    area.more = Some(
        (1..=more)
            .map(|i| {
                let (sx, sy) = shift(first + f32::from(i));
                [x + sx, y + sy]
            })
            .collect(),
    );
    let (sx, sy) = shift(first);
    area.x += sx;
    area.y += sy;
    area.tx += sx;
    area.ty += sy;
}

impl Ctx<'_> {
    /// Какой ресурс стоит действие существа: «Мультиатака» даёт несколько
    /// атак за одно действие.
    pub(super) fn creature_cost(&self, source: &str) -> &'static str {
        let w = self.lock();
        let left = w.combat.as_ref().is_some_and(|c| {
            c.resources(source)
                .iter()
                .any(|r| r.id == MULTI && r.left > 0)
        });
        if left { MULTI } else { crate::casting::ACTION }
    }

    /// Первая атака «Мультиатаки» потратила действие — остальные бесплатны.
    pub(super) fn open_multiattack(&self, source: &str) {
        let mut w = self.lock();
        let Some(t) = w.token(source) else { return };
        let Some(m) = monster(t) else { return };
        let circle = t.system.get::<Summon>(SUMMON).map_or(0, |s| s.circle);
        let more = abilities::attacks_per_action(m, circle).saturating_sub(1);
        self.grant_attacks(&mut w, source, "мультиатака", more);
    }

    /// Дать на этот ход ещё `more` атак, уже оплаченных действием.
    pub(super) fn grant_attacks(&self, w: &mut World, source: &str, label: &str, more: u16) {
        let Some(mut combat) = w.combat.clone().filter(|c| c.in_order(source)) else {
            return;
        };
        if more == 0 {
            return;
        }
        let budget = combat.budgets.entry(source.to_owned()).or_default();
        budget.retain(|r| r.id != MULTI);
        budget.push(rustforge_protocol::combat::TurnResource::new(
            MULTI, label, more,
        ));
        let edits = Changes {
            combat: Some(combat),
            ..Default::default()
        };
        if let Err(e) = self.commit_battle(w, edits, &[], None) {
            tracing::warn!("мультиатака не записана: {e}");
        }
    }

    /// Применить способность со спасброском: цели, броски, урон, состояния.
    pub(super) fn creature_ability(&self, actor: &str, source: &str, name: &str, aim: Aim) -> R {
        let rule = {
            let w = self.lock();
            let (_, caster) = w.battle_source(actor, source)?;
            save_rule(&w, &caster, name)
                .ok_or("Эту способность сервер не считает: примените её вручную.")?
        };
        let feat = Feat {
            name,
            head: name,
            rule,
            leap: None,
            price: Vec::new(),
        };
        self.perform_feat(actor, source, feat, aim)
    }

    pub(super) fn perform_feat(&self, actor: &str, source: &str, feat: Feat, aim: Aim) -> R {
        let Feat {
            name,
            head,
            rule,
            leap,
            price,
        } = feat;
        let mut w = self.lock();
        let (si, mut caster) = w.battle_source(actor, source)?;
        if let Some([col, row]) = leap {
            (caster.col, caster.row) = (col, row);
        }
        let summon: Option<Summon> = caster.system.get(SUMMON);
        if summon.as_ref().is_some_and(|s| s.spell == "find-familiar") {
            return Err("Фамильяр не может атаковать.".into());
        }
        limited::check(&caster, name)?;
        let dc = match rule.dc {
            Some(dc) => dc,
            None => {
                summoner(&w, &caster)
                    .ok_or("Нет призывателя с СЛ заклинаний.")?
                    .2
            }
        };
        // Стихию дыхания духа дракона выбрали при призыве.
        let element = summon.and_then(|s| s.element).unwrap_or_default();
        let grid = w.scenes[si].scene.grid.clone();
        let px = grid.size as f32 / grid.feet.max(1) as f32;
        let from = center(&grid, &caster);
        let walls = segs(&w.scenes[si].walls, |b| b.sight);
        let scene_id = w.scenes[si].scene.id.clone();
        let mut shown = None;
        let mut targets = Vec::new();
        match aim {
            Aim::Target(id) => {
                if rule.area.is_some() {
                    return Err("Поставьте область на карту.".into());
                }
                let (ti, t) = w.scenes[si]
                    .tokens
                    .iter()
                    .enumerate()
                    .find(|(_, t)| t.id == id && (actor == MASTER_ID || w.player_sees(id)))
                    .ok_or("Цель недоступна.")?;
                if !within(&grid, &caster, t, rule.range) {
                    return Err(format!("Цель дальше {} фт.", rule.range));
                }
                if geo::blocked(from, center(&grid, t), &walls) {
                    return Err("Цель закрыта стеной.".into());
                }
                targets.push((ti, t.clone()));
            }
            Aim::Area {
                placement: mut area,
                preview,
            } => {
                let shape = rule.area.ok_or("У способности нет области.")?;
                if ![area.x, area.y, area.tx, area.ty]
                    .into_iter()
                    .all(f32::is_finite)
                {
                    return Err("Неверное положение шаблона.".into());
                }
                area.shape = shape.shape;
                area.feet = shape.feet;
                area.more = None;
                area.label = name.to_owned();
                let own = rule.range == 0;
                if own {
                    aim_from(&grid, &caster, &mut area, shape.shape, shape.feet)?;
                    let half = f32::from(caster.size.max(1)) * grid.size as f32 / 2.0;
                    if shape.shape == AreaShape::Sphere {
                        // Эманация отсчитывается от края существа.
                        area.feet += (half / px) as u16;
                    } else {
                        // Как и конус с линией: они начинаются у его границы.
                        let (dx, dy) = (area.tx - area.x, area.ty - area.y);
                        let shift = (half - grid.size as f32 / 2.0) / dx.hypot(dy);
                        area.x += dx * shift;
                        area.y += dy * shift;
                        area.tx += dx * shift;
                        area.ty += dy * shift;
                    }
                } else if geo::dist(from, (area.x, area.y)) > f32::from(rule.range) * px
                    || geo::blocked(from, (area.x, area.y), &walls)
                {
                    return Err("Центр области слишком далеко или за стеной.".into());
                }
                if shape.shape == AreaShape::Line {
                    widen(&mut area, rule.width, px);
                }
                let origin = if own { from } else { (area.x, area.y) };
                let mut heroes = HashSet::new();
                for (ti, t) in w.scenes[si].tokens.iter().enumerate() {
                    let at = center(&grid, t);
                    if (own && t.id == caster.id)
                        || !includes(&area, px, at)
                        || geo::blocked(origin, at, &walls)
                        || (rule.spares.is_some() && kinds::creature_type(&w, t) == rule.spares)
                        || (rule.enemies && players_side(t) == players_side(&caster))
                        || t.character
                            .as_ref()
                            .is_some_and(|id| !heroes.insert(id.clone()))
                    {
                        continue;
                    }
                    targets.push((ti, t.clone()));
                }
                if let Some(request) = preview {
                    let seen = |id: &str| {
                        actor == MASTER_ID || (w.watched(&scene_id) && w.player_sees(id))
                    };
                    let targets = targets
                        .iter()
                        .filter(|(_, t)| seen(&t.id))
                        .map(|(_, t)| t.id.clone())
                        .collect();
                    self.send(Outbound::to(
                        Visibility::Only(vec![actor.into()]),
                        Dnd5eEvent::BattleAreaPreview {
                            scene_id,
                            request,
                            area,
                            targets,
                        }
                        .into(),
                    ));
                    return Ok(());
                }
                shown = Some(area);
            }
        }

        // Урон один на всех, сопротивления у каждого свои.
        let mut rolled = Vec::new();
        for (formula, kind) in &rule.damage {
            let total = Formula::parse(formula)?.roll(&mut w.rng).total.max(0) as u16;
            let word = damage_kind(kind);
            let kind = if word.is_empty() {
                element.as_str()
            } else {
                word
            };
            rolled.push((total, formula.clone(), kind.to_owned()));
        }
        let round = w
            .combat
            .as_ref()
            .filter(|_| w.fight_here(&scene_id))
            .map_or(1, |c| c.round);
        let mut edits = Changes::default();
        spell_targets::reveal(&w, &mut edits, &caster);
        limited::spend(&w, &mut edits, source, name);
        if let Some([col, row]) = leap {
            let t = edits.token(&w, w.find_token(source).ok_or(NO_TOKEN)?);
            (t.col, t.row) = (col, row);
            spell_targets::let_go(t);
        }
        let (mut open, mut secret) = (Vec::new(), Vec::new());
        let (mut open_marks, mut marks) = (Vec::new(), Vec::new());
        let mut reports = Vec::new();
        for due in &price {
            resist::charge(&w, &mut edits, &mut reports, source, due)?;
        }
        let states: Vec<&str> = rule
            .conditions
            .iter()
            .filter_map(|c| class::save::state(c.id))
            .collect();
        let _against = class::save::against(&states);
        let _by = class::save::by(kinds::creature_type(&w, &caster));
        let mut failed = false;
        for (ti, t) in &targets {
            let pos = (si, *ti);
            let at = center(&grid, t);
            // Область исходит от самого существа.
            let t = &cover::sheltered(&w, si, cover::From::Creature(&caster), t);
            let (passed, value) = save(&mut w, t, rule.save, dc)?;
            failed |= !passed;
            let damage: u16 = rolled
                .iter()
                .map(|(n, _, kind)| {
                    let n = class::save::halved(&w, t, rule.save, passed, rule.half, *n);
                    adjust_damage(&w, t, n, kind)
                })
                .sum();
            let mut parts = vec![format!(
                "{} {} против СЛ {dc}, {}",
                t.name,
                value.map_or_else(|| "автопровал".into(), |v| v.to_string()),
                if passed { "успех" } else { "провал" }
            )];
            if !rolled.is_empty() {
                parts.push(format!("{damage} урона"));
            }
            if damage > 0 && t.hp().is_some_and(|hp| hp.max > 0) {
                edits.apply_hp(&mut w, pos, HpChange::Damage(damage), false, &mut reports)?;
            }
            if !passed {
                for c in &rule.conditions {
                    let title = crate::magic::condition_title(c.id);
                    if kinds::immune_now(&w, t, c.id) || kinds::warded_from(&w, &caster, t, c.id) {
                        parts.push(format!("{title}: иммунитет"));
                        continue;
                    }
                    if matches!(
                        c.id,
                        "incapacitated" | "paralyzed" | "petrified" | "stunned" | "unconscious"
                    ) {
                        edits.break_concentration(&w, pos);
                    }
                    let token = edits.token(&w, pos);
                    if c.rounds.is_none() && !rule.repeat {
                        // Держится, пока мастер не снимет.
                        if !token.conditions.iter().any(|x| x == c.id) {
                            token.conditions.push(c.id.into());
                        }
                        if c.id == "grappled" {
                            let dc = grapple::escape_dc(&w, &caster, name);
                            grapple::seize(token, source, dc, rule.range.max(5));
                        }
                    } else {
                        token
                            .effects
                            .retain(|e| e.condition != c.id || e.source.as_deref() != Some(source));
                        token.effects.push(TimedEffect {
                            condition: c.id.into(),
                            until_round: match c.rounds {
                                None => u32::MAX,
                                Some(_) if own_turn(c.term) => terms::own_until(&w, &t.id),
                                Some(1) => terms::next_turn_round(&w, source),
                                Some(n) => round.saturating_add(n),
                            },
                            source: Some(source.into()),
                            drops_temp_hp: false,
                            spell: Some(if rule.repeat {
                                format!("{REPEAT}{}:{dc}", rule.save.index())
                            } else {
                                term_mark(c.term).into()
                            }),
                            circle: 0,
                        });
                    }
                    parts.push(title);
                }
                if rule.exhaustion > 0 {
                    let now = exhaustion::add(&w, &mut edits, pos, rule.exhaustion);
                    parts.push(now.map_or_else(
                        || "Истощение: иммунитет".into(),
                        |n| format!("истощение {n}"),
                    ));
                }
                if rule.push > 0 {
                    push_away(&w, &mut edits, pos, from, rule.push);
                    parts.push(format!("отталкивание до {} фт", rule.push));
                }
            }
            let mark = BattleMark {
                point: [at.0, at.1],
                hit: !passed,
            };
            let line = parts.join(" · ");
            if w.watched(&scene_id) && w.player_sees(&t.id) {
                open.push(line);
                open_marks.push(mark.clone());
            } else {
                secret.push(line);
            }
            marks.push(mark);
        }
        let public = w.watched(&scene_id) && w.player_sees(source);
        let mut head = format!("{} · {head}", caster.name);
        if !self.reacting.get() && super::off_turn(&w, source) {
            head.push_str(" · вне хода");
        }
        if !rolled.is_empty() {
            let dice: Vec<String> = rolled
                .iter()
                .map(|(total, formula, _)| format!("{formula} = {total}"))
                .collect();
            head = format!("{head} · урон {}", dice.join(" + "));
        }
        open.insert(0, head);
        let mut lines = vec![(public, open)];
        if !secret.is_empty() {
            secret.insert(0, name.to_owned());
            lines.push((false, secret));
        }
        if failed && !rule.note.is_empty() {
            lines.push((false, vec![format!("{name}, решает мастер: {}", rule.note)]));
        }
        let mut records: Vec<ChatEntry> = Vec::new();
        for (public, text) in lines {
            let (author, audience) = if public {
                (actor, Audience::Public)
            } else {
                (MASTER_ID, Audience::Master)
            };
            let body = ChatBody::Text {
                text: text.join("; "),
            };
            records.push(entry(&w, author, audience, body, records.len() as u32));
        }
        for mut report in reports {
            report.id = w.next_chat.saturating_add(records.len() as u32);
            records.push(report);
        }
        self.commit_battle(&mut w, edits, &records, None)?;
        let to = shown
            .as_ref()
            .map(|a| [a.x, a.y])
            .or_else(|| marks.first().map(|m| m.point))
            .unwrap_or([from.0, from.1]);
        let visual = |marks| Dnd5eEvent::BattleVisual {
            scene_id: scene_id.clone(),
            visual: BattleVisual {
                from: [from.0, from.1],
                to,
                area: shown.clone(),
                marks,
                blocked: false,
            },
        };
        self.send(Outbound::to(Visibility::Master, visual(marks).into()));
        if public {
            self.send(Outbound::to(Visibility::Players, visual(open_marks).into()));
        }
        Ok(())
    }
}
