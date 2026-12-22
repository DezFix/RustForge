//! Реакции (SRD 5.2.1): сервер сам замечает повод, спрашивает владельца
//! токена (за чудовищ — мастера) и ждёт ответа. Очередь решений и
//! прерванный переход хранит бой (`CombatState`).
use super::*;
use rustforge_protocol::combat::{PROMPT_PASS, PromptOption};
use rustforge_system_api::{CombatState, CombatWait, CombatWalk};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const REACTION: &str = "reaction";
const COUNTERSPELL: &str = "counterspell";
const REBUKE: &str = "hellish-rebuke";
/// Служебный отказ: заклинание приостановлено, пока решают о «Контрзаклинании».
/// Он возвращает потраченное действие и дальше `watched` не уходит.
const INTERRUPTED: &str = "\u{1}interrupted";
/// Сколько атак предлагать на выбор.
const MAX_CHOICES: usize = 3;

/// Что решается.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Offer {
    /// Попадание по карточке удара: «Щит», «Невероятное уклонение».
    Hit,
    /// Враг уходит из досягаемости.
    Leave {
        mover: String,
        attacks: Vec<AttackChoice>,
        /// Заклинания с галочкой мастерской (домашнее правило мира).
        #[serde(default)]
        spells: Vec<String>,
    },
    /// Заклинание, которое можно сорвать. `msg` — исходное намерение
    /// (`Null` — мастер объявил заклинание чудовища).
    Counter {
        actor: String,
        caster: String,
        spell: String,
        msg: Value,
    },
    /// Урон от существа рядом.
    Rebuke { hero: String, source: String },
}

/// Как быть с «Контрзаклинанием» в этом вызове.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Counter {
    /// Спросить тех, кто может сорвать.
    #[default]
    Ask,
    /// Все решили — творим.
    Passed,
    /// Заклинание сорвано: действие потрачено, ячейка нет.
    Broken,
}

/// Заклинание, которое нужно довести до конца после решений.
pub(crate) struct Resume {
    pub actor: String,
    pub msg: Value,
    pub counter: Counter,
}

fn offer_of(wait: &CombatWait) -> Option<Offer> {
    serde_json::from_value(wait.data.clone()).ok()
}

fn choice(id: &str, label: impl Into<String>) -> PromptOption {
    PromptOption {
        id: id.into(),
        label: label.into(),
    }
}

fn wait_for(
    token: &Token,
    who: &str,
    text: String,
    options: Vec<PromptOption>,
    offer: &Offer,
) -> CombatWait {
    CombatWait {
        entry: 0,
        reason: "Подождите: решается, использовать ли реакцию.".into(),
        id: rustforge_system_api::new_id(),
        token: token.id.clone(),
        who: who.into(),
        text,
        options,
        data: serde_json::to_value(offer).expect("предложение реакции сериализуется"),
    }
}

/// Может ли токен сейчас использовать реакцию.
fn ready(w: &World, t: &Token) -> bool {
    w.combat.as_ref().is_some_and(|c| {
        c.in_order(&t.id)
            && c.resources(&t.id)
                .iter()
                .any(|r| r.id == REACTION && r.left > 0)
    }) && !has_any(
        t,
        &[
            "slow",
            "incapacitated",
            "unconscious",
            "stunned",
            "paralyzed",
            "petrified",
            "haste-fatigue",
            command::OBEYS,
        ],
    ) && t.hp().is_none_or(|hp| hp.max == 0 || hp.current > 0)
}

/// Видит ли `a` существо `b` на той же сцене. Скрытый мастером токен
/// игроки не видят, даже если он рядом.
fn sees(w: &World, si: usize, a: &Token, b: &Token) -> bool {
    let sd = &w.scenes[si];
    let grid = &sd.scene.grid;
    let blind = has(a, "blinded") || (has(b, "invisible") && !has(a, "see-invisibility"));
    !blind
        && !(b.hidden && ability::players_side(a))
        && !geo::blocked(
            center(grid, a),
            center(grid, b),
            &segs(&sd.walls, |x| x.sight),
        )
}

pub(super) fn can_shield(w: &World, t: &Token) -> bool {
    ready(w, t)
        && !has(t, "shield")
        && t.hp().is_some_and(|hp| hp.current > 0)
        && w.hero_on(t).is_some_and(|h| known_spell(&h, "shield"))
        && cast_slot(w, t, "shield", None).is_ok()
}

/// «Невероятное уклонение» плута с 5 уровня: нападающего нужно видеть.
pub(super) fn can_dodge(w: &World, si: usize, t: &Token, attacker: &Token) -> bool {
    ready(w, t)
        && t.hp().is_some_and(|hp| hp.current > 0)
        && beast_form(t).is_none()
        && w.hero_on(t)
            .is_some_and(|h| h.sheet.class == "rogue" && h.sheet.level >= 5)
        && sees(w, si, t, attacker)
}

/// Попадание ждёт решения цели: кнопки на карточке удара и подсказка.
pub(super) fn ask(
    entry: &mut ChatEntry,
    target: &Token,
    attacker: &str,
    shield: bool,
    dodge: bool,
) -> CombatWait {
    use rustforge_protocol::{ButtonWho, CardButton};
    let mut options = Vec::new();
    if shield {
        options.push(choice("shield", "Щит · +5 к КЗ"));
    }
    if dodge {
        options.push(choice("dodge", "Невероятное уклонение · урон вдвое"));
    }
    let text = match &entry.body {
        ChatBody::Strike { outcome } => format!("попадает по вам: {}.", outcome.roll.total),
        _ => "попадает по вам.".into(),
    };
    let mut wait = wait_for(target, attacker, text, options, &Offer::Hit);
    wait.entry = entry.id;
    entry.buttons = wait
        .options
        .iter()
        .chain([&choice(PROMPT_PASS, "Пропустить")])
        .map(|o| CardButton {
            id: format!("react-{}:{}", o.id, wait.id),
            label: o.label.clone(),
            who: ButtonWho::Everyone,
            targets: false,
        })
        .collect();
    if let ChatBody::Strike { outcome } = &mut entry.body {
        outcome.reason = Some("Ожидается реакция цели".into());
    }
    wait
}

/// Рукопашные атаки для атаки по возможности: выбор, название, досягаемость.
fn melee(w: &World, t: &Token) -> Vec<(AttackChoice, String, u16)> {
    let rule = |choice: AttackChoice, reach: Option<u16>| {
        let r = w.attack_rule(t, choice.clone()).ok()?;
        let reach = reach.or(r.range.map(|(n, _)| n)).unwrap_or(5);
        (!r.ranged).then_some((choice, r.name, reach))
    };
    let mut list: Vec<_> = match w.hero_on(t).filter(|_| beast_form(t).is_none()) {
        Some(hero) => (0..hero.derived.attacks.len().min(255))
            .filter_map(|i| rule(AttackChoice::Weapon(i as u8), None))
            .collect(),
        None => {
            let own: Vec<String> = if beast_form(t).is_some() {
                Vec::new()
            } else {
                w.npc(t)
                    .map(|n| n.attacks.into_iter().map(|a| a.name).collect())
                    .unwrap_or_default()
            };
            let names = if own.is_empty() {
                monster(t).map_or(Vec::new(), |m| {
                    m.actions.iter().map(|a| a.name.clone()).collect()
                })
            } else {
                own
            };
            names
                .into_iter()
                .filter(|n| ability::save_rule(w, t, n).is_none())
                .filter_map(|n| {
                    // «Рукопашная или дальнобойная»: дистанция броска — не досягаемость.
                    let reach = ability::action(t, &n).and_then(|a| {
                        let text = a.text.to_lowercase();
                        let (_, rest) = text.split_once("досягаемость ")?;
                        Some(range_in(rest)?.0)
                    });
                    rule(AttackChoice::Monster(n), reach)
                })
                .collect()
        }
    };
    // Кулаками — только когда нет оружия.
    if list.iter().any(|(_, name, _)| name != "Безоружный удар") {
        list.retain(|(_, name, _)| name != "Безоружный удар");
    }
    list
}

/// Чем герой может ответить вместо удара: свои заклинания мастера с галочкой,
/// когда в мире включено домашнее правило. `at` — уходящий у края досягаемости.
fn instead(
    w: &World,
    grid: &rustforge_protocol::Grid,
    t: &Token,
    at: &Token,
) -> Vec<&'static crate::srd::Spell> {
    if !w.dnd().spell_opportunity || beast_form(t).is_some() {
        return Vec::new();
    }
    let Some(hero) = w.hero_on(t) else {
        return Vec::new();
    };
    crate::magic::opportunity_spells()
        .into_iter()
        .filter(|sp| {
            let feet = crate::magic::range_feet(&sp.range).max(5);
            known_spell(&hero, &sp.id)
                && cast_slot(w, t, &sp.id, None).is_ok()
                && within(grid, t, at, feet)
        })
        .take(MAX_CHOICES)
        .collect()
}

/// Не провоцирует: «Отход», «Пролёт», «Проворность».
fn slips_away(t: &Token) -> bool {
    has(t, flight::DISENGAGED)
        || monster(t).is_some_and(|m| {
            m.traits
                .iter()
                .any(|a| a.text.contains("не провоцирует атаки"))
        })
}

/// Заклинания, которые существо бестиария творит само: названия в тексте
/// блока стоят курсивом (`*Молния*`).
pub(super) fn creature_spells(t: &Token) -> Vec<&'static crate::srd::Spell> {
    let Some(m) = monster(t) else {
        return Vec::new();
    };
    let mut list: Vec<&'static crate::srd::Spell> = Vec::new();
    for a in spellcasting(m) {
        let text = a.text.replace("**", "");
        for name in text.split('*').skip(1).step_by(2) {
            // «Починкой» чинят разъеденные вещи, само существо её не творит.
            if let Some(sp) = crate::content::monster_spell(m, name)
                && sp.id != "mending"
                && !list.iter().any(|s| s.id == sp.id)
            {
                list.push(sp);
            }
        }
    }
    list
}

/// Действия существа, которыми оно творит заклинания.
fn spellcasting(
    m: &'static crate::content::Monster,
) -> impl Iterator<Item = &'static crate::content::Named> {
    m.actions
        .iter()
        .chain(&m.bonus)
        .chain(&m.reactions)
        .chain(&m.legendary)
        .filter(|a| {
            ["сотвор", "творит"]
                .iter()
                .any(|word| a.text.contains(word))
        })
}

/// СЛ заклинаний из текста блока: «(СЛ спасброска 17)».
fn creature_dc(t: &Token) -> Option<u8> {
    spellcasting(monster(t)?).find_map(|a| {
        let (_, rest) = a.text.split_once("СЛ спасброска ")?;
        rest.split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()
    })
}

/// СЛ «Контрзаклинания» этого токена, если он может его сотворить.
fn counter_dc(w: &World, t: &Token) -> Option<u8> {
    match w.hero_on(t) {
        Some(hero) => (known_spell(&hero, COUNTERSPELL)
            && cast_slot(w, t, COUNTERSPELL, None).is_ok())
        .then(|| hero.derived.spellcasting.as_ref().map(|s| s.dc))
        .flatten(),
        None => {
            let knows = w
                .npc(t)
                .is_some_and(|n| n.spells.iter().any(|s| s == COUNTERSPELL))
                || creature_spells(t).iter().any(|s| s.id == COUNTERSPELL);
            knows.then(|| creature_dc(t)).flatten()
        }
    }
}

/// Кто может сорвать заклинание: враги в 60 футах, которые видят заклинателя.
fn counters(
    w: &World,
    actor: &str,
    caster: &Token,
    sp: &crate::srd::Spell,
    msg: &Value,
) -> Vec<CombatWait> {
    let Some((si, _)) = w.find_token(&caster.id) else {
        return Vec::new();
    };
    let sd = &w.scenes[si];
    let fighting = w
        .combat
        .as_ref()
        .is_some_and(|c| c.scene_id == sd.scene.id && c.in_order(&caster.id));
    if !fighting || sp.time.starts_with("Реакция") {
        return Vec::new();
    }
    let offer = Offer::Counter {
        actor: actor.into(),
        caster: caster.id.clone(),
        spell: sp.id.clone(),
        msg: msg.clone(),
    };
    sd.tokens
        .iter()
        .filter(|t| {
            ability::players_side(t) != ability::players_side(caster)
                && ready(w, t)
                && within(&sd.scene.grid, t, caster, 60)
                && sees(w, si, t, caster)
                && counter_dc(w, t).is_some()
        })
        .map(|t| {
            wait_for(
                t,
                &caster.name,
                format!("творит «{}» в 60 футах от вас.", sp.name),
                vec![choice("counter", "Контрзаклинание")],
                &offer,
            )
        })
        .collect()
}

/// Герой токена, который может ответить «Адским возмездием».
fn can_rebuke(w: &World, t: &Token) -> Option<String> {
    let hero = w.hero_on(t)?;
    let able = ready(w, t)
        && beast_form(t).is_none()
        && hero.derived.hp > 0
        && known_spell(&hero, REBUKE)
        && cast_slot(w, t, REBUKE, None).is_ok();
    able.then(|| hero.id.clone())
}

/// Повод ещё в силе: между решениями кто-то мог погибнуть или уйти.
fn stands(w: &World, wait: &CombatWait) -> bool {
    let Some((si, ti)) = w.find_token(&wait.token) else {
        return false;
    };
    let t = &w.scenes[si].tokens[ti];
    let other = |id: &str| {
        w.scenes[si]
            .tokens
            .iter()
            .find(|x| x.id == id)
            .filter(|x| x.hp().is_none_or(|hp| hp.max == 0 || hp.current > 0))
    };
    ready(w, t)
        && match offer_of(wait) {
            Some(Offer::Leave { mover, .. }) => other(&mover).is_some(),
            Some(Offer::Counter { caster, .. }) => {
                other(&caster).is_some() && counter_dc(w, t).is_some()
            }
            Some(Offer::Rebuke { source, .. }) => {
                other(&source).is_some() && can_rebuke(w, t).is_some()
            }
            _ => false,
        }
}

/// Поставить следующее решение из очереди.
fn pump(w: &World, combat: &mut CombatState) {
    if combat.waiting.is_some() {
        return;
    }
    while !combat.queue.is_empty() {
        let next = combat.queue.remove(0);
        if stands(w, &next) {
            combat.waiting = Some(next);
            break;
        }
    }
}

/// Уход из досягаемости: на каком шаге остановиться и кого спросить.
pub(crate) struct Provoked {
    pub step: usize,
    offers: Vec<CombatWait>,
    to: [i32; 2],
}

/// Атаки по возможности на маршруте. Провоцирует только свой ход: сдвиг
/// чужой силой, телепортация и «Отход» — нет.
pub(crate) fn provoked(w: &World, id: &str, path: &[[i32; 2]]) -> Option<Provoked> {
    let combat = w.combat.as_ref()?;
    let (si, ti) = w.find_token(id)?;
    let sd = &w.scenes[si];
    if combat.scene_id != sd.scene.id || combat.current() != Some(id) {
        return None;
    }
    let mover = &sd.tokens[ti];
    if slips_away(mover) {
        return None;
    }
    let mut answered = combat
        .walk
        .as_ref()
        .filter(|walk| walk.token == id)
        .map_or_else(Vec::new, |walk| walk.passed.clone());
    let grid = &sd.scene.grid;
    let foes: Vec<_> = sd
        .tokens
        .iter()
        .filter(|t| {
            t.id != id
                && ability::players_side(t) != ability::players_side(mover)
                && ready(w, t)
                && w.battle_source(MASTER_ID, &t.id).is_ok()
                && sees(w, si, t, mover)
        })
        .map(|t| (t, melee(w, t)))
        .filter(|(_, attacks)| !attacks.is_empty())
        .collect();
    for (step, pair) in path.windows(2).enumerate() {
        let at = |[col, row]: [i32; 2]| Token {
            col,
            row,
            ..mover.clone()
        };
        let (here, there) = (at(pair[0]), at(pair[1]));
        let mut offers = Vec::new();
        for (foe, attacks) in &foes {
            let left: Vec<_> = attacks
                .iter()
                .filter(|(_, _, reach)| {
                    within(grid, foe, &here, *reach) && !within(grid, foe, &there, *reach)
                })
                .take(MAX_CHOICES)
                .collect();
            if left.is_empty() {
                continue;
            }
            // Этот враг на этот уход уже ответил.
            if let Some(i) = answered.iter().position(|x| *x == foe.id) {
                answered.remove(i);
                continue;
            }
            let spells = instead(w, grid, foe, &here);
            offers.push(wait_for(
                foe,
                &mover.name,
                "уходит из вашей досягаемости.".into(),
                left.iter()
                    .enumerate()
                    .map(|(i, (_, name, _))| {
                        let label = if i == 0 {
                            format!("Атака по возможности · {name}")
                        } else {
                            name.clone()
                        };
                        choice(&format!("attack:{i}"), label)
                    })
                    .chain(
                        spells
                            .iter()
                            .map(|sp| choice(&format!("cast:{}", sp.id), sp.name.clone())),
                    )
                    .collect(),
                &Offer::Leave {
                    mover: id.into(),
                    attacks: left.iter().map(|(c, ..)| c.clone()).collect(),
                    spells: spells.iter().map(|sp| sp.id.clone()).collect(),
                },
            ));
        }
        if !offers.is_empty() {
            return Some(Provoked {
                step,
                offers,
                to: *path.last()?,
            });
        }
    }
    None
}

impl Ctx<'_> {
    /// Поставить токен на шаг, с которого он уходит от врага.
    pub(crate) fn halt(&self, w: &mut World, id: &str, [col, row]: [i32; 2]) -> R {
        let pos = w.find_token(id).ok_or("Токена нет.")?;
        let mut edits = Changes::default();
        let t = edits.token(w, pos);
        (t.col, t.row) = (col, row);
        self.commit_battle(w, edits, &[], None)
    }

    /// Токен дошёл до края досягаемости: спросить врагов. Если его раньше
    /// остановила ловушка, уходить он уже не стал.
    pub(crate) fn ask_leave(&self, w: &mut World, id: &str, at: [i32; 2], p: Provoked) -> R {
        let stands = w
            .token(id)
            .is_some_and(|t| [t.col, t.row] == at && t.hp().is_none_or(|hp| hp.current > 0));
        let Some(mut combat) = w.combat.clone().filter(|_| stands) else {
            return Ok(());
        };
        combat.walk = Some(CombatWalk {
            token: id.into(),
            to: p.to,
            passed: Vec::new(),
        });
        combat.queue = p.offers;
        pump(w, &mut combat);
        self.save_fight(w, combat)
    }

    fn save_fight(&self, w: &mut World, combat: CombatState) -> R {
        let edits = Changes {
            combat: Some(combat),
            ..Default::default()
        };
        self.commit_battle(w, edits, &[], None)
    }

    /// Перед тем как заклинание подействует: сорвано ли оно и не нужно ли
    /// сначала спросить о «Контрзаклинании». `true` — сорвано.
    pub(in crate::play) fn countered(
        &self,
        w: &World,
        actor: &str,
        caster: &Token,
        sp: &crate::srd::Spell,
    ) -> R<bool> {
        match self.counter.get() {
            Counter::Passed => Ok(false),
            Counter::Broken => Ok(true),
            Counter::Ask => {
                let offers = counters(w, actor, caster, sp, &Value::Null);
                if offers.is_empty() {
                    return Ok(false);
                }
                *self.interrupted.borrow_mut() = offers;
                Err(INTERRUPTED.into())
            }
        }
    }

    /// Выполнить намерение и заметить поводы для реакций: приостановленное
    /// заклинание и урон по героям с «Адским возмездием».
    pub(crate) fn watched(&self, source: Option<&str>, msg: &Value, run: impl FnOnce() -> R) -> R {
        let before = source.map_or_else(Vec::new, |_| self.rebukers());
        let result = run();
        let mut offers = self.interrupted.take();
        if !offers.is_empty() {
            // Приостановленное заклинание начнётся заново, объявленное — уже всё.
            let msg = if result.is_ok() { &Value::Null } else { msg };
            for wait in &mut offers {
                wait.data["msg"] = msg.clone();
            }
            return self.enqueue(offers);
        }
        result?;
        match source {
            Some(source) => self.ask_rebuke(source, &before),
            None => Ok(()),
        }
    }

    fn enqueue(&self, offers: Vec<CombatWait>) -> R {
        let mut w = self.lock();
        let mut combat = w.combat.clone().ok_or("Бой окончен.")?;
        combat.queue.extend(offers);
        pump(&w, &mut combat);
        self.save_fight(&mut w, combat)
    }

    /// Хиты героев, готовых к «Адскому возмездию».
    fn rebukers(&self) -> Vec<(String, u32)> {
        let w = self.lock();
        let Some(combat) = &w.combat else {
            return Vec::new();
        };
        let Some(sd) = w.scene(&combat.scene_id) else {
            return Vec::new();
        };
        sd.tokens
            .iter()
            .filter(|t| can_rebuke(&w, t).is_some())
            .filter_map(|t| Some((t.id.clone(), total_hp(t)?)))
            .collect()
    }

    fn ask_rebuke(&self, source: &str, before: &[(String, u32)]) -> R {
        let offers = {
            let w = self.lock();
            let Some((si, ti)) = w.find_token(source) else {
                return Ok(());
            };
            let sd = &w.scenes[si];
            let attacker = &sd.tokens[ti];
            let mut offers = Vec::new();
            for (id, hp) in before {
                let Some(t) = sd.tokens.iter().find(|t| &t.id == id) else {
                    continue;
                };
                let hurt = total_hp(t).is_some_and(|now| now < *hp);
                let foe = ability::players_side(t) != ability::players_side(attacker);
                if !hurt
                    || !foe
                    || !within(&sd.scene.grid, t, attacker, 60)
                    || !sees(&w, si, t, attacker)
                {
                    continue;
                }
                if let Some(hero) = can_rebuke(&w, t) {
                    offers.push(wait_for(
                        t,
                        &attacker.name,
                        "наносит вам урон.".into(),
                        vec![choice("rebuke", "Адское возмездие")],
                        &Offer::Rebuke {
                            hero,
                            source: source.into(),
                        },
                    ));
                }
            }
            offers
        };
        if offers.is_empty() {
            return Ok(());
        }
        self.enqueue(offers)
    }

    /// Мастер объявил заклинание чудовища: запись в летописи и, если герои
    /// могут его сорвать, вопрос им. Само действие мастер разыгрывает сам.
    pub(super) fn declare(&self, actor: &str, source: &str, spell: &str) -> R {
        let sp = rules::spell(spell).ok_or("Нет такого заклинания.")?;
        let cost = crate::casting::spell_cost(sp);
        self.with_cost(actor, Some(source), cost, || {
            let mut w = self.lock();
            let (_, caster) = w.battle_source(actor, source)?;
            let audience = if w.player_sees(source) {
                Audience::Public
            } else {
                Audience::Master
            };
            let text = format!("{} творит «{}».", caster.name, sp.name);
            let note = entry(&w, actor, audience, ChatBody::Text { text }, 0);
            self.commit_battle(&mut w, Changes::default(), &[note], None)?;
            *self.interrupted.borrow_mut() = counters(&w, actor, &caster, sp, &Value::Null);
            Ok(())
        })
    }

    /// Кнопка на карточке удара — то же решение, что и в подсказке.
    pub(super) fn react_button(&self, actor: &str, entry: u32, button: &str) -> R<Option<Resume>> {
        let (kind, id) = button
            .strip_prefix("react-")
            .and_then(|b| b.split_once(':'))
            .ok_or("Неизвестная реакция.")?;
        {
            let w = self.lock();
            let wait = w
                .awaiting()
                .filter(|wait| wait.entry == entry && wait.id == id)
                .ok_or("Реакция уже обработана.")?;
            if !w
                .token(&wait.token)
                .is_some_and(|t| w.controls_token(actor, t))
            {
                return Err("Решение принимает владелец цели.".into());
            }
        }
        self.answer(actor, kind)
    }

    /// Решение принято: выполнить его и перейти к следующему.
    pub(crate) fn answer(&self, actor: &str, option: &str) -> R<Option<Resume>> {
        let wait = self
            .lock()
            .awaiting()
            .cloned()
            .ok_or("Реакция уже обработана.")?;
        let offer = offer_of(&wait).ok_or("Реакция уже обработана.")?;
        if option != PROMPT_PASS && !wait.options.iter().any(|o| o.id == option) {
            return Err("Такого решения нет.".into());
        }
        // Пока реакция выполняется, бой никого не ждёт.
        self.set_waiting(None)?;
        let mut broken = false;
        let done = match &offer {
            Offer::Hit => self.respond_hit(&wait, option),
            Offer::Leave { mover, spells, .. } if option.starts_with("cast:") => {
                let spell = spells.iter().find(|id| option[5..] == **id);
                self.cast_instead(actor, &wait.token, mover, spell)
            }
            Offer::Leave { mover, attacks, .. } => match option.strip_prefix("attack:") {
                Some(i) => i
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| attacks.get(i))
                    .ok_or_else(|| "Нет такой атаки.".to_owned())
                    .and_then(|attack| {
                        self.watched(Some(&wait.token), &Value::Null, || {
                            self.with_cost(actor, Some(&wait.token), REACTION, || {
                                self.strike(actor, &wait.token, mover, attack.clone(), None, None)
                            })
                        })
                    }),
                None => Ok(()),
            },
            Offer::Counter { caster, spell, .. } if option == "counter" => self
                .counterspell(actor, &wait.token, caster, spell)
                .map(|b| broken = b),
            Offer::Rebuke { hero, source } if option == "rebuke" => self.use_action(
                actor,
                hero,
                &format!("spell:{REBUKE}"),
                Some(source.clone()),
                None,
                None,
                None,
                None,
            ),
            _ => Ok(()),
        };
        if let Err(e) = done {
            self.set_waiting(Some(wait))?;
            return Err(e);
        }
        let mut w = self.lock();
        // Последний враг пал — бой мог закончиться.
        let Some(mut combat) = w.combat.clone() else {
            return Ok(None);
        };
        if matches!(offer, Offer::Leave { .. })
            && let Some(walk) = &mut combat.walk
        {
            walk.passed.push(wait.token.clone());
        }
        let is_counter = |x: &CombatWait| matches!(offer_of(x), Some(Offer::Counter { .. }));
        if broken {
            combat.queue.retain(|x| !is_counter(x));
        }
        pump(&w, &mut combat);
        let more = combat.waiting.as_ref().is_some_and(is_counter);
        self.save_fight(&mut w, combat)?;
        match offer {
            Offer::Counter { actor, msg, .. } if !more && !msg.is_null() => Ok(Some(Resume {
                actor,
                msg,
                counter: if broken {
                    Counter::Broken
                } else {
                    Counter::Passed
                },
            })),
            _ => Ok(None),
        }
    }

    /// Заклинание вместо атаки по возможности: время «Действие» тратит реакцию.
    fn cast_instead(&self, actor: &str, source: &str, mover: &str, spell: Option<&String>) -> R {
        let spell = spell.ok_or("Нет такого заклинания.")?;
        let hero = {
            let w = self.lock();
            let t = w.token(source).ok_or(NO_TOKEN)?;
            w.hero_on(t).ok_or("Выберите героя.")?.id.clone()
        };
        self.reacting.set(true);
        self.counter.set(Counter::Passed);
        let done = self.watched(Some(source), &Value::Null, || {
            self.use_action(
                actor,
                &hero,
                &format!("spell:{spell}"),
                Some(mover.into()),
                None,
                None,
                None,
                None,
            )
        });
        self.reacting.set(false);
        self.counter.set(Counter::Ask);
        done
    }

    fn set_waiting(&self, wait: Option<CombatWait>) -> R {
        let mut w = self.lock();
        let mut combat = w.combat.clone().ok_or("Бой окончен.")?;
        combat.waiting = wait;
        self.save_fight(&mut w, combat)
    }

    /// «Контрзаклинание»: цель делает спасбросок Телосложения, при провале
    /// заклинание рассеивается без эффекта, а его ячейка не тратится.
    fn counterspell(&self, actor: &str, source: &str, caster: &str, spell: &str) -> R<bool> {
        let mut w = self.lock();
        let t = w.token(source).cloned().ok_or(NO_TOKEN)?;
        let goal = w.token(caster).cloned().ok_or("Заклинателя нет.")?;
        let dc = counter_dc(&w, &t).ok_or("«Контрзаклинание» недоступно.")?;
        let sp = rules::spell(COUNTERSPELL).ok_or("Нет заклинания.")?;
        let aimed = rules::spell(spell).ok_or("Нет заклинания.")?;
        let slot = cast_slot(&w, &t, COUNTERSPELL, None)?;
        let (saved, value) = save(&mut w, &goal, Ability::Con, dc)?;
        let mut combat = w.combat.clone().ok_or("Бой окончен.")?;
        combat.spend(actor == MASTER_ID, source, REACTION, 1)?;
        let mut edits = Changes {
            combat: Some(combat),
            ..Default::default()
        };
        pay_spell(&w, &mut edits, &t, sp, slot);
        let audience = if w.player_sees(source) && w.player_sees(caster) {
            Audience::Public
        } else {
            Audience::Master
        };
        let value = value.map_or_else(|| "автопровал".into(), |v| v.to_string());
        let text = format!(
            "{} · Контрзаклинание → {} · спасбросок {value} против СЛ {dc} · {}",
            t.name,
            goal.name,
            if saved {
                format!("успех, «{}» действует", aimed.name)
            } else {
                format!("провал, «{}» сорвано, ячейка не потрачена", aimed.name)
            }
        );
        let note = entry(&w, actor, audience, ChatBody::Text { text }, 0);
        self.commit_battle(&mut w, edits, &[note], None)?;
        Ok(!saved)
    }

    /// Ответ на попадание: «Щит», «Невероятное уклонение» или отказ, после
    /// чего урон применяется.
    fn respond_hit(&self, wait: &CombatWait, option: &str) -> R {
        let source = {
            let w = self.lock();
            w.chat
                .iter()
                .find(|e| e.id == wait.entry)
                .and_then(|e| match &e.body {
                    ChatBody::Strike { outcome } => Some(outcome.source.clone()),
                    _ => None,
                })
        };
        self.watched(source.as_deref(), &Value::Null, || {
            self.resolve_hit(wait, option)
        })
    }

    fn resolve_hit(&self, wait: &CombatWait, option: &str) -> R {
        let mut w = self.lock();
        let mut message = w
            .chat
            .iter()
            .find(|e| e.id == wait.entry)
            .cloned()
            .ok_or("Реакция уже обработана.")?;
        let ChatBody::Strike { outcome } = &mut message.body else {
            return Err("Нет попадания.".into());
        };
        let pos = w.find_token(&outcome.target).ok_or("Цели нет на карте.")?;
        let t = w.scenes[pos.0].tokens[pos.1].clone();
        let mut combat = w.combat.clone().ok_or("Бой окончен.")?;
        let mut edits = Changes::default();
        let mut reports = vec![];
        match option {
            "shield" => {
                if !can_shield(&w, &t) {
                    return Err("Щит недоступен. Пропустите реакцию.".into());
                }
                let slot = cast_slot(&w, &t, "shield", None)?;
                // Решает владелец или мастер — в любой ход.
                combat.spend(true, &t.id, REACTION, 1)?;
                let round = combat.round;
                edits.combat = Some(combat);
                pay_spell(
                    &w,
                    &mut edits,
                    &t,
                    rules::spell("shield").ok_or("Нет заклинания.")?,
                    slot,
                );
                edits.token(&w, pos).effects.push(TimedEffect {
                    condition: "shield".into(),
                    source: None,
                    until_round: round.saturating_add(2),
                    drops_temp_hp: false,
                    spell: None,
                    circle: 0,
                });
                if kept(&outcome.roll) != 20 && outcome.roll.total < w.armor(&t) + 5 {
                    outcome.hit = false;
                    outcome.critical = false;
                    outcome.damage = None;
                    outcome.reason = Some("Щит отразил атаку".into());
                } else {
                    outcome.reason = Some("Щит наложен, атака всё равно попала".into());
                }
            }
            "dodge" => {
                combat.spend(true, &t.id, REACTION, 1)?;
                edits.combat = Some(combat);
                outcome.damage = outcome.damage.map(|n| n / 2);
                outcome.reason = Some("Невероятное уклонение: урон вдвое меньше".into());
            }
            _ => outcome.reason = Some("Цель пропустила реакцию".into()),
        }
        if let Some(n) = outcome.damage {
            edits.apply_hp(
                &mut w,
                pos,
                HpChange::Damage(n),
                outcome.critical,
                &mut reports,
            )?;
            outcome.applied = true;
        }
        message.buttons.clear();
        self.commit_battle(&mut w, edits, &reports, Some(message))
    }
}

/// Хиты вместе с временными: урон может снять только их.
fn total_hp(t: &Token) -> Option<u32> {
    t.hp().map(|hp| u32::from(hp.current) + u32::from(hp.temp))
}
