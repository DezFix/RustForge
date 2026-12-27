//! Умения при ударе: что меняет бросок, что добавляется к урону само и что
//! предлагает карточка после попадания или промаха.
use super::*;
use crate::sheet::Attack;

/// Безрассудная атака до начала следующего хода варвара.
pub(in crate::play::battle) const RECKLESS: &str = "reckless";
/// «Точное прицеливание»: преимущество следующей атаки этого хода.
pub(in crate::play::battle) const AIMED: &str = "steady-aim";
/// «Изученные атаки» воина на промахнувшейся цели.
const STUDIED: &str = "studied";
/// Следующая атака по цели — с преимуществом, кто бы ни бил.
pub(in crate::play::battle) const EXPOSED: &str = "exposed";
/// «Раскалывающий удар»: +5 к следующей атаке другого существа.
const SUNDERED: &str = "sundered";
/// Цель не может делать атак по возможности.
pub(in crate::play::battle) const HELPLESS: &str = "no-opportunity";
/// Помеха на следующий спасбросок.
pub(in crate::play::battle) const STAGGERED: &str = "staggered";
/// Цель «Броска в ад»: её нет на поле боя.
pub(in crate::play::battle) const HURLED: &str = "hurled";
/// Вибрации «Дрожащей ладони» ждут своего часа.
pub(in crate::play::battle) const QUIVERING: &str = "quivering";
/// Ослабевает от умения: действие, бонусное действие или движение — одно.
pub(in crate::play::battle) const DAZED: &str = "dazed";
pub(in crate::play::battle) const SACRED: &str = "sacred-weapon";
/// Жестокий удар: выбранный эффект — в хвосте.
const BRUTAL: &str = "brutal";
const TACTICAL: &str = "tactical";
const STUDY_MASTERY: [(&str, &str); 3] = [
    ("push", "Толчок"),
    ("sap", "Ослабление"),
    ("slow", "Замедление"),
];

thread_local! {
    /// Идёт атака по возможности.
    static LEAVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Этот удар дал «Шквал ударов».
    static PALM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Выполнить атаку по возможности: «Избегая орды» даёт ей помеху.
pub(in crate::play::battle) fn opportunity<T>(run: impl FnOnce() -> T) -> T {
    LEAVING.with(|l| l.set(true));
    let out = run();
    LEAVING.with(|l| l.set(false));
    out
}

/// Выполнить удар «Шквала»: с ним работает «Техника открытой ладони».
pub(in crate::play::battle) fn flurry<T>(on: bool, run: impl FnOnce() -> T) -> T {
    PALM.with(|p| p.set(on));
    let out = run();
    PALM.with(|p| p.set(false));
    out
}

/// Удар: кто, по какому правилу и чем.
pub(in crate::play::battle) struct Blow<'a> {
    pub caster: &'a Token,
    pub hero: Option<&'a Character>,
    pub rule: &'a AttackRule,
    pub spell: Option<&'a crate::srd::Spell>,
    /// Преимущество и помеха броска уже с учётом друг друга.
    pub up: bool,
    pub down: bool,
}

impl Blow<'_> {
    fn is(&self, class: &str, level: u8) -> bool {
        self.hero.is_some_and(|h| h.system.is(class, level))
    }

    fn sub(&self, id: &str, level: u8) -> bool {
        self.hero.is_some_and(|h| h.system.sub(id, level))
    }

    fn level(&self, class: &str) -> u8 {
        self.hero.map_or(0, |h| h.sheet.class_level(class))
    }

    /// Удар оружием, а не кулаком и не заклинанием.
    fn weapon(&self) -> bool {
        self.rule.own.is_some() && !self.fist()
    }

    fn fist(&self) -> bool {
        self.rule.own.is_some() && self.rule.name == UNARMED
    }

    fn own(&self) -> Option<&Attack> {
        self.rule.own.as_ref()
    }

    fn strong(&self) -> bool {
        self.own().is_some_and(|a| a.strength && !self.rule.ranged)
    }
}

/// Что меняет правило атаки ещё до броска.
pub(in crate::play::battle) fn prepare(caster: &Token, h: &Character, rule: &mut AttackRule) {
    let Some(own) = rule.own.clone() else { return };
    let fist = rule.name == UNARMED;
    if own.strength && !rule.ranged && super::super::turn::raging(caster) {
        plus(
            &mut rule.damage,
            rage_bonus(h.sheet.class_level("barbarian")),
        );
    }
    if has(caster, SACRED) && !fist && !rule.ranged {
        rule.bonus += modifier(h, Ability::Cha).max(1);
    }
    if let Some(kind) = chosen(caster, TACTICAL)
        && let Some((_, name)) = STUDY_MASTERY.iter().find(|(id, _)| *id == kind)
        && let Some(m) = &mut rule.mastery
    {
        m.name = (*name).into();
    }
}

/// Преимущество и помеха от умений.
#[allow(clippy::too_many_arguments)]
pub(in crate::play::battle) fn edges(
    w: &World,
    from: &Token,
    h: Option<&Character>,
    rule: &AttackRule,
    spell: Option<&crate::srd::Spell>,
    to: &Token,
    near: bool,
    (adv, dis): (bool, bool),
) -> (bool, bool) {
    let blow = Blow {
        caster: from,
        hero: h,
        rule,
        spell,
        up: adv,
        down: dis,
    };
    let mine = |id: &str, t: &Token| {
        t.effects
            .iter()
            .any(|e| e.condition == id && e.source.as_deref() == Some(from.id.as_str()))
    };
    let hunted = blow.is("ranger", 17) && mine("hunters-mark", to);
    let sorcery = spell.is_some()
        && h.is_some_and(|h| spell.is_some_and(|s| h.system.casts_as(&s.id, "sorcerer")))
        && has(from, spells::INNATE);
    let mut adv = adv
        || (has(from, RECKLESS) && blow.strong())
        || has(from, AIMED)
        || mine(STUDIED, to)
        || has(to, EXPOSED)
        || (has(to, RECKLESS) && able(to))
        || hunted
        || sorcery;
    let guarded = from.effects.iter().any(|e| {
        e.condition == "multiattack-defense" && e.source.as_deref() == Some(to.id.as_str())
    });
    let target = w.hero_on(to).filter(|_| beast_form(to).is_none());
    let slippery = LEAVING.with(std::cell::Cell::get)
        && target
            .as_ref()
            .is_some_and(|h| h.system.picked("defensive-tactics", "escape-the-horde"));
    let dis = dis || guarded || slippery;
    // «Слепое зрение» следопыта: рядом невидимых для него нет.
    let dis = dis
        && !(blow.is("ranger", 18)
            && near
            && has_any(to, &["invisible", "blinded"])
            && !guarded
            && !slippery
            && !has_any(from, &["frightened", "poisoned", "prone", "restrained"]));
    // «Неуловимость»: преимущества против плута не бывает, пока он на ногах.
    if target.is_some_and(|h| h.system.is("rogue", 18)) && !has(to, "incapacitated") && able(to) {
        adv = false;
    }
    // «Жестокий удар» отказывается от преимущества безрассудной атаки.
    if !dis && brutal(w, &blow) > 0 {
        adv = false;
    }
    (adv, dis)
}

/// Сколько костей добавит «Жестокий удар»; 0 — удар обычный.
fn brutal(w: &World, b: &Blow) -> u8 {
    let ready = b.is("barbarian", 9)
        && b.strong()
        && has(b.caster, RECKLESS)
        && chosen(b.caster, BRUTAL).is_some()
        && own_turn(w, b.caster)
        && !done(w, b.caster, BRUTAL);
    match (ready, b.level("barbarian")) {
        (false, _) => 0,
        (true, ..=16) => 1,
        _ => 2,
    }
}

/// С какого числа на к20 попадание критическое.
pub(in crate::play::battle) fn threshold(b: &Blow) -> u32 {
    match b.level("fighter") {
        _ if b.own().is_none() || !b.sub("champion", 3) => 20,
        ..=14 => 19,
        _ => 18,
    }
}

/// Промах: карточка со всем, чем его можно исправить. Меняет сам бросок.
/// `true` — «Дар боевого мастерства»: попадание без разговоров.
pub(in crate::play::battle) fn rescue(
    w: &mut World,
    b: &Blow,
    t: &Token,
    ac: i32,
    roll: &mut RollResult,
) -> R<bool> {
    let hits = |r: &RollResult| {
        let n = kept(r);
        n >= threshold(b) || (n != 1 && r.total >= ac)
    };
    let mut used: Vec<String> = Vec::new();
    while !hits(roll) {
        let gap = ac - roll.total;
        let natural = kept(roll);
        let answer = consult(|| {
            let me = w.token(&b.caster.id)?;
            let h = w.hero_on(me)?;
            let text = format!("промахивается: {} против КЗ цели «{}».", roll.total, t.name);
            let mut q = Question::new(me, "Промах", text);
            if done(w, me, HUSH) {
                return None;
            }
            let fresh = |id: &str| !used.iter().any(|u| u.split(':').next() == Some(id));
            // Кости помогают, только если могут дотянуть до попадания.
            let within = |die: u8| natural != 1 && gap <= i32::from(die);
            if fresh("luck") && h.pool("stroke-of-luck") > 0 {
                q = q.option("luck", "Удача: на к20 — 20", pool("stroke-of-luck", 1));
            }
            if let Some((id, die)) = inspired(me).filter(|(_, d)| fresh("bardic") && within(*d)) {
                let label = format!("Бардовское вдохновение: +1к{die}");
                // Кость уходит с токена до повтора: грани помнит сам ответ.
                q = q.option(&format!("bardic:{die}"), label, drop_effect(&id));
            }
            let own = bardic_die(h.sheet.class_level("bard"));
            if fresh("peerless")
                && h.system.sub("lore", 14)
                && h.pool("bardic-inspiration") > 0
                && within(own)
            {
                let label = format!("Непревзойдённое мастерство: +1к{own}");
                q = q.option("peerless", label, Vec::new());
            }
            if fresh("fate") && h.pool("boon-of-fate") > 0 && within(8) {
                q = q.option("fate", "Дар судьбы: +2к4", pool("boon-of-fate", 1));
            }
            if fresh("seeking")
                && b.spell.is_some()
                && h.system.picked("metamagic", "seeking")
                && h.pool("sorcery") > 0
            {
                let label = "Ищущее заклинание: перебросить к20 · 1 очко";
                q = q.option("seeking", label, pool("sorcery", 1));
            }
            Some(hushed(q))
        })?;
        let Some(id) = answer.filter(|a| a != HUSH) else {
            break;
        };
        match id.as_str() {
            "luck" => set_die(roll, 20),
            "seeking" => {
                let value = Formula::parse("1d20")?.roll(&mut w.rng).total as u32;
                set_die(roll, value);
            }
            "fate" => {
                let n = Formula::parse("2d4")?.roll(&mut w.rng).total;
                add_flat(roll, n);
            }
            _ => {
                let given = id.strip_prefix("bardic:").and_then(|d| d.parse().ok());
                let die: u8 = given.unwrap_or_else(|| bardic_die(b.level("bard")));
                let n = Formula::parse(&format!("1d{die}"))?.roll(&mut w.rng).total;
                add_flat(roll, n);
            }
        }
        used.push(id);
    }
    let prowess = !hits(roll)
        && b.hero.is_some_and(|h| {
            h.sheet
                .feats
                .iter()
                .any(|f| f.feat == "boon-of-combat-prowess")
        })
        && !has(b.caster, PROWESS);
    Ok(prowess)
}

/// «Дар боевого мастерства» потрачен до начала следующего хода.
const PROWESS: &str = "combat-prowess";

fn hushed(q: Question) -> Question {
    if q.options.is_empty() {
        return q;
    }
    q.option(HUSH, "Не спрашивать до конца хода", vec![Price::Hush])
}

/// Бросок костей оружия: «Сражение большим оружием» считает 1 и 2 за 3,
/// «Свирепый атакующий» раз в ход берёт лучший из двух бросков.
pub(in crate::play::battle) fn weapon_dice(
    w: &mut World,
    edits: &mut Changes,
    b: &Blow,
    formula: &Formula,
    critical: bool,
) -> i32 {
    let feat = |id: &str| {
        b.hero
            .is_some_and(|h| hero::Ctx::new(&h.sheet).has_feat(id))
    };
    let great =
        b.weapon() && b.own().is_some_and(|a| a.two_handed) && feat("great-weapon-fighting");
    let sum = |r: &RollResult| -> i32 {
        r.terms
            .iter()
            .map(|t| match t {
                RollTerm::Dice { dice, negative, .. } => {
                    let n: i32 = dice
                        .iter()
                        .filter(|d| d.kept)
                        .map(|d| d.value as i32)
                        .map(|n| if great { n.max(3) } else { n })
                        .sum();
                    if *negative { -n } else { n }
                }
                RollTerm::Flat { .. } => 0,
            })
            .sum()
    };
    let throw = |w: &mut World| {
        let roll = formula.roll(&mut w.rng);
        let flat = roll.total - dice_total(&roll);
        let more = if critical {
            sum(&formula.roll(&mut w.rng))
        } else {
            0
        };
        sum(&roll) + more + flat
    };
    let first = throw(w);
    let savage = b.weapon() && feat("savage-attacker") && !done(w, b.caster, "savage");
    if !savage {
        return first;
    }
    if let Some(pos) = w.find_token(&b.caster.id) {
        let t = edits.token(w, pos);
        mark(w, t, "savage");
    }
    first.max(throw(w))
}

/// Кости урона и последствия, выбранные к этому попаданию.
#[derive(Default)]
pub(in crate::play::battle) struct Riders {
    /// Формула и вид добавочного урона.
    pub dice: Vec<(String, String)>,
    /// Что случится с целью после урона.
    after: Vec<String>,
    /// Что добавилось — для летописи.
    names: Vec<String>,
}

impl Riders {
    fn add(&mut self, name: &str, dice: String, kind: &str) {
        self.dice.push((dice, kind.into()));
        self.names.push(name.into());
    }

    pub fn note(&self) -> Option<String> {
        (!self.names.is_empty()).then(|| self.names.join(" + "))
    }
}

fn wounded(t: &Token) -> bool {
    t.hp().is_some_and(|hp| hp.current < hp.max)
}

/// Кости «Скрытой атаки»; 0 — для неё сейчас нет условий.
fn sneak(w: &World, si: usize, b: &Blow, t: &Token) -> u8 {
    let fits = b.is("rogue", 1)
        && b.weapon()
        && b.own().is_some_and(|a| a.finesse || a.ranged)
        && !b.down
        && !done(w, b.caster, "sneak");
    if !fits {
        return 0;
    }
    let side = ability::players_side(b.caster);
    let helped = || {
        let sd = &w.scenes[si];
        sd.tokens.iter().any(|a| {
            a.id != b.caster.id
                && a.id != t.id
                && !a.hidden
                && ability::players_side(a) == side
                && able(a)
                && within(&sd.scene.grid, a, t, 5)
        })
    };
    if b.up || helped() {
        b.level("rogue").div_ceil(2)
    } else {
        0
    }
}

/// Попадание: добавки, которые прибавляются сами, и карточка с остальными.
pub(in crate::play::battle) fn riders(
    w: &mut World,
    edits: &mut Changes,
    si: usize,
    b: &Blow,
    t: &Token,
) -> R<Riders> {
    let mut out = Riders::default();
    let Some(h) = b.hero else { return Ok(out) };
    let Some(pos) = w.find_token(&b.caster.id) else {
        return Ok(out);
    };
    let level = b.level("barbarian");
    let turn = own_turn(w, b.caster);
    let mut spent: Vec<&str> = Vec::new();
    let once = |id: &str| !done(w, b.caster, id);

    let mut sneak = sneak(w, si, b, t);
    let mut cunning: Vec<String> = Vec::new();
    if b.own().is_some() {
        if b.sub("berserker", 3)
            && b.strong()
            && turn
            && has(b.caster, RECKLESS)
            && super::super::turn::raging(b.caster)
            && once("frenzy")
        {
            spent.push("frenzy");
            out.add(
                "Бешенство",
                format!("{}d6", rage_bonus(level)),
                &b.rule.kind,
            );
        }
        let blows = brutal(w, b);
        if blows > 0 && !b.up && !b.down {
            spent.push(BRUTAL);
            out.add("Жестокий удар", format!("{blows}d10"), &b.rule.kind);
            let picked = b.caster.effects.iter().filter_map(|e| {
                let id = e.condition.strip_prefix("brutal:")?;
                Some(format!("brutal:{id}"))
            });
            out.after
                .extend(picked.take(usize::from(1 + u8::from(level >= 17))));
        }
        if b.weapon() && turn && once("divine-strike") {
            let dice = |class, from| if b.is(class, from) { "2d8" } else { "1d8" };
            if h.system.picked("blessed-strikes", "divine-strike") {
                spent.push("divine-strike");
                let kind = best(w, t, &["излучен", "некрот"]);
                out.add("Божественный удар", dice("cleric", 14).into(), kind);
            } else if h.system.picked("elemental-fury", "primal-strike") {
                spent.push("divine-strike");
                let kind = best(w, t, &["холод", "огн", "электр", "зву"]);
                out.add("Первобытный удар", dice("druid", 15).into(), kind);
            }
        }
        if b.is("paladin", 11) && !b.rule.ranged {
            out.add("Сияющие удары", "1d8".into(), "излучен");
        }
        if b.weapon()
            && h.system.picked("hunters-prey", "colossus-slayer")
            && wounded(t)
            && once("colossus")
        {
            spent.push("colossus");
            out.add("Убийца колоссов", "1d8".into(), &b.rule.kind);
        }
        if b.own().is_some_and(|a| a.pact)
            && crate::options::invocation(&h.sheet, "lifedrinker")
            && once("lifedrinker")
        {
            spent.push("lifedrinker");
            let kind = best(w, t, &["некрот", "излучен", "псих"]);
            out.add("Похититель жизни", "1d6".into(), kind);
        }
    }
    let drained = spent.contains(&"lifedrinker");

    // Остальное — на выбор героя, пока есть что предложить.
    let mut chosen: Vec<String> = Vec::new();
    loop {
        let answer = consult(|| offer(w, si, b, t, sneak, &cunning, &chosen, drained))?;
        let Some(id) = answer.filter(|a| a != HUSH) else {
            break;
        };
        let (kind, tail) = id.split_once(':').unwrap_or((id.as_str(), ""));
        match kind {
            "sneak" => {
                sneak = sneak.saturating_sub(cunning_cost(tail));
                cunning.push(tail.into());
                out.after.push(id.clone());
            }
            "smite" => {
                use crate::creature::CreatureType::{Fiend, Undead};
                let circle: u8 = tail.parse().unwrap_or(1).max(1);
                let foul = matches!(kinds::creature_type(w, t), Some(Fiend | Undead));
                let dice = 1 + circle + u8::from(foul);
                out.add("Божественная кара", format!("{dice}d8"), "излучен");
                out.after.push("smite".into());
            }
            "eldritch" => {
                let circle: u8 = tail.parse().unwrap_or(1).max(1);
                out.add("Мистическая кара", format!("{}d8", 1 + circle), "силов");
                out.after.push("eldritch".into());
                spent.push("eldritch-smite");
            }
            "giant" => {
                match tail {
                    "fire" => out.add("Ожог огня", "1d10".into(), "огн"),
                    "frost" => out.add("Холод мороза", "1d6".into(), "холод"),
                    _ => {}
                }
                out.after.push(id.clone());
                spent.push("giant");
            }
            "stun" | "hurl" => {
                out.after.push(id.clone());
                spent.push(if kind == "stun" { "stun" } else { "hurl" });
            }
            _ => out.after.push(id.clone()),
        }
        chosen.push(id);
    }
    if sneak > 0 {
        spent.push("sneak");
        out.add("Скрытая атака", format!("{sneak}d6"), &b.rule.kind);
    } else if !cunning.is_empty() {
        spent.push("sneak");
    }
    let me = edits.token(w, pos);
    for id in spent {
        if id == BRUTAL {
            strain(w, me);
        } else {
            mark(w, me, id);
        }
    }
    Ok(out)
}

/// Сколько костей «Скрытой атаки» стоит эффект.
fn cunning_cost(id: &str) -> u8 {
    match id {
        "daze" => 2,
        "obscure" => 3,
        "knockout" => 6,
        _ => 1,
    }
}

/// Что предложить после попадания.
#[allow(clippy::too_many_arguments)]
fn offer(
    w: &World,
    si: usize,
    b: &Blow,
    t: &Token,
    sneak: u8,
    cunning: &[String],
    chosen: &[String],
    drained: bool,
) -> Option<Question> {
    let me = w.token(&b.caster.id)?;
    let h = w.hero_on(me).filter(|_| beast_form(me).is_none())?;
    if done(w, me, HUSH) || w.combat.is_none() {
        return None;
    }
    let level = h.sheet.class_level("rogue");
    let fresh = |id: &str| !chosen.iter().any(|c| c.split(':').next() == Some(id));
    let text = format!("попадает: {} · {}.", t.name, b.rule.name);
    let mut q = Question::new(me, "Попадание", text);
    q.pass = "Без добавок".into();
    let melee = b.own().is_some() && !b.rule.ranged;
    // «Хитрый удар»: меньше костей — особый эффект.
    let many = 1 + usize::from(level >= 11);
    if sneak > 0 && level >= 5 && cunning.len() < many {
        let kit = h
            .sheet
            .inventory
            .iter()
            .any(|i| i.item == "poisoners-kit" && i.qty > 0);
        let list: [(&str, &str, bool); 6] = [
            ("trip", "Опрокинуть", t.size <= 2),
            ("withdraw", "Отойти на половину скорости", true),
            ("poison", "Отравить", kit),
            ("daze", "Ошеломить", level >= 14),
            ("obscure", "Ослепить", level >= 14),
            ("knockout", "Лишить чувств", level >= 14),
        ];
        for (id, name, fits) in list {
            let cost = cunning_cost(id);
            if fits && sneak >= cost && !cunning.iter().any(|c| c == id) {
                let label = format!("{name} · скрытая атака −{cost}к6");
                q = q.option(&format!("sneak:{id}"), label, Vec::new());
            }
        }
    }
    let bonus = left(w, &me.id, crate::casting::BONUS);
    let calm = !has(me, super::super::turn::RAGE);
    // «Божественная кара»: бонусное действие и ячейка.
    if melee && bonus && calm && fresh("smite") && known_spell(&h, "divine-smite") {
        let act = Price::Turn {
            resource: crate::casting::BONUS.into(),
        };
        let mut add = |id: &str, circle: u8, note: &str, price: Price| {
            let label = format!("Божественная кара · {note} · +{}к8", 1 + circle);
            q = std::mem::take(&mut q).option(id, label, vec![act.clone(), price]);
        };
        let free = "free:divine-smite";
        if h.pool(free) > 0 {
            add(
                "smite:free",
                1,
                "без ячейки",
                Price::Pool {
                    id: free.into(),
                    n: 1,
                },
            );
        }
        for circle in slots(w, &h, h.pool(free) > 0) {
            add(
                &format!("smite:{circle}"),
                circle,
                &format!("{circle} круг"),
                Price::Slot { level: circle },
            );
        }
    }
    if b.own().is_some_and(|a| a.pact)
        && calm
        && fresh("eldritch")
        && crate::options::invocation(&h.sheet, "eldritch-smite")
        && !done(w, me, "eldritch-smite")
        && let Some(circle) = slots(w, &h, false).last().copied()
    {
        let label = format!("Мистическая кара · {circle} круг · +{}к8", 1 + circle);
        let price = vec![Price::Slot { level: circle }];
        q = q.option(&format!("eldritch:{circle}"), label, price);
    }
    let focus = h.pool("focus");
    if b.own().is_some_and(|a| a.monk)
        && h.system.is("monk", 5)
        && focus > 0
        && fresh("stun")
        && !done(w, me, "stun")
    {
        q = q.option("stun", "Ошеломляющий удар · 1 очко", pool("focus", 1));
    }
    if b.fist() && h.system.sub("open-hand", 3) && fresh("palm") && PALM.with(std::cell::Cell::get)
    {
        q = q
            .option("palm:addle", "Ладонь: без атак по возможности", Vec::new())
            .option("palm:push", "Ладонь: оттолкнуть на 15 фт", Vec::new())
            .option("palm:topple", "Ладонь: сбить с ног", Vec::new());
    }
    if b.fist() && h.system.sub("open-hand", 17) && focus >= 4 && fresh("quiver") {
        q = q.option("quiver", "Дрожащая ладонь · 4 очка", pool("focus", 4));
    }
    if h.pool("giant") > 0 && fresh("giant") {
        q = match h.sheet.lineage.as_str() {
            "fire" => q.option("giant:fire", "Ожог огня · +1к10", pool("giant", 1)),
            "frost" => q.option("giant:frost", "Холод мороза · +1к6", pool("giant", 1)),
            "hill" if t.size <= 2 => q.option("giant:hill", "Опрокинуть · холмы", pool("giant", 1)),
            _ => q,
        };
    }
    if h.system.sub("fiend", 14) && fresh("hurl") && !done(w, me, "hurl") {
        if h.pool("hurl") > 0 {
            q = q.option("hurl", "Бросок в ад", pool("hurl", 1));
        } else if let Some(circle) = slots(w, &h, false).last().copied() {
            let price = vec![Price::Slot { level: circle }];
            q = q.option("hurl", "Бросок в ад · ячейка договора", price);
        }
    }
    if drained
        && fresh("drain")
        && hero::best_die(&h.sheet).is_some()
        && h.derived.hp < h.derived.hp_max
    {
        q = q.option("drain", "Вытянуть жизнь · кость хитов", vec![Price::HitDie]);
    }
    // «Превосходная добыча»: урон «Метки охотника» — ещё одному врагу.
    if h.system.sub("hunter", 11)
        && marked(t, "hunters-mark", &me.id)
        && fresh("prey")
        && !done(w, me, "prey")
    {
        let sd = &w.scenes[si];
        let side = ability::players_side(me);
        let near = sd.tokens.iter().filter(|o| {
            o.id != t.id
                && !o.hidden
                && ability::players_side(o) != side
                && o.hp().is_some_and(|hp| hp.current > 0)
                && within(&sd.scene.grid, t, o, 30)
        });
        for o in near.take(3) {
            let label = format!("Превосходная добыча: {}", o.name);
            q = q.option(&format!("prey:{}", o.id), label, Vec::new());
        }
    }
    Some(hushed(q))
}

pub(super) fn marked(t: &Token, id: &str, by: &str) -> bool {
    t.effects
        .iter()
        .any(|e| e.condition == id && e.source.as_deref() == Some(by))
}

/// Круги, на которые есть ячейки; пусто, если ячейка в этот ход уже ушла.
fn slots(w: &World, h: &Character, enough: bool) -> Vec<u8> {
    if check_slot_turn(w, &h.id, Some(1)).is_err() {
        return Vec::new();
    }
    let all = (1..=9).filter(|&l| crate::casting::free_slots(&h.sheet, &h.derived, l) > 0);
    // Бесплатная кара уже в списке: ячеек — не больше четырёх строк.
    all.take(if enough { 3 } else { 4 }).collect()
}

/// Идёт «Шквал ударов»: его удары кулаком несут «Технику открытой ладони».
pub(in crate::play::battle) const FLURRY: &str = "flurry";

/// Последствия попадания: спасброски цели, толчки, состояния.
#[allow(clippy::too_many_arguments)]
pub(in crate::play::battle) fn after(
    w: &mut World,
    edits: &mut Changes,
    reports: &mut Vec<ChatEntry>,
    b: &Blow,
    t: &Token,
    riders: &Riders,
    critical: bool,
) -> R {
    let Some(h) = b.hero else { return Ok(()) };
    let (Some(me), Some(at)) = (w.find_token(&b.caster.id), w.find_token(&t.id)) else {
        return Ok(());
    };
    let grid = w.scenes[at.0].scene.grid.clone();
    let from = center(&grid, b.caster);
    let half = walking_speed(w, b.caster) / 2;
    let mine = b.caster.id.clone();
    // «Отталкивающий взрыв»: каждый попавший луч — на 10 футов.
    if b.spell.is_some_and(|s| s.id == "eldritch-blast")
        && crate::options::invocation(&h.sheet, "repelling-blast")
        && t.size <= 2
    {
        push_away(w, edits, at, from, 10);
    }
    for id in &riders.after {
        let standing = edits
            .token(w, at)
            .hp()
            .is_none_or(|hp| hp.max == 0 || hp.current > 0);
        let (kind, tail) = id.split_once(':').unwrap_or((id.as_str(), ""));
        // Эти умения действуют и тогда, когда цель пала.
        match (kind, tail) {
            ("sneak", "withdraw") => {
                stride(w, edits, me, half, true);
                say(
                    w,
                    reports,
                    b.caster,
                    format!(
                        "{} · Хитрый удар: ещё {half} фт без атак по возможности",
                        b.caster.name
                    ),
                );
                continue;
            }
            ("brutal", "forceful") => stride(w, edits, me, half, true),
            ("smite", _) => {
                if h.system.sub("devotion", 15) {
                    auras::guard_smite(w, edits, me);
                }
                continue;
            }
            ("drain", _) => {
                let con = modifier(h, Ability::Con);
                let die = hero::best_die(&h.sheet).unwrap_or(h.derived.hit_die);
                let n = Formula::parse(&format!("1d{die}{con:+}"))?
                    .roll(&mut w.rng)
                    .total
                    .max(1) as u16;
                edits.apply_hp(w, me, HpChange::Heal(n), false, reports)?;
                let text = format!("{} · Похититель жизни: +{n} хитов", b.caster.name);
                say(w, reports, b.caster, text);
                continue;
            }
            ("prey", other) => {
                prey(w, edits, reports, b, me, other)?;
                continue;
            }
            _ => {}
        }
        if !standing {
            continue;
        }
        let try_save = |w: &mut World, name: &str, ability, dc, against: &[&'static str]| {
            let _guard = save::against(against);
            let (ok, value) = super::super::save(w, t, ability, dc)?;
            let result = if ok { "успех" } else { "провал" };
            Ok::<_, String>((
                ok,
                format!(
                    "{} · {name}: {} {} против СЛ {dc} · {result}",
                    t.name,
                    ["Сил", "Лов", "Тел", "Инт", "Мдр", "Хар"][ability.index()],
                    kinds::rolled(ok, value)
                ),
            ))
        };
        let rogue = dc(h, Ability::Dex);
        let monk = dc(h, Ability::Wis);
        let now = round(w);
        // Состояние с повтором спасброска в конце хода; `hurt` — его снимает урон.
        let lasting = |id: &str, ability: Ability, dc: u8, hurt: bool| {
            let tail = if hurt { ":hurt" } else { "" };
            let term = format!("save:{}:{dc}{tail}", ability.index());
            effect(id, &mine, now + 10, &term)
        };
        let text = match (kind, tail) {
            ("sneak", "trip") => {
                let (ok, text) = try_save(w, "Хитрый удар", Ability::Dex, rogue, &[])?;
                if !ok {
                    topple(edits.token(w, at));
                }
                text
            }
            ("sneak", "poison") => {
                let (ok, text) =
                    try_save(w, "Хитрый удар: яд", Ability::Con, rogue, &["poisoned"])?;
                if !ok && !kinds::immune_now(w, t, "poisoned") {
                    lay(
                        edits.token(w, at),
                        lasting("poisoned", Ability::Con, rogue, false),
                    );
                }
                text
            }
            ("sneak", "daze") => {
                let (ok, text) = try_save(w, "Коварный удар", Ability::Con, rogue, &[])?;
                if !ok {
                    let until = terms::own_until(w, &t.id);
                    lay(
                        edits.token(w, at),
                        effect(DAZED, &mine, until, terms::OWN_END),
                    );
                }
                text
            }
            ("sneak", "obscure") => {
                let (ok, text) = try_save(w, "Коварный удар", Ability::Dex, rogue, &[])?;
                if !ok && !kinds::immune_now(w, t, "blinded") {
                    let until = terms::own_until(w, &t.id);
                    lay(
                        edits.token(w, at),
                        effect("blinded", &mine, until, terms::OWN_END),
                    );
                }
                text
            }
            ("sneak", "knockout") => {
                let (ok, text) = try_save(w, "Коварный удар", Ability::Con, rogue, &[])?;
                if !ok && !kinds::immune_now(w, t, "unconscious") {
                    edits.break_concentration(w, at);
                    lay(
                        edits.token(w, at),
                        lasting("unconscious", Ability::Con, rogue, true),
                    );
                }
                text
            }
            ("brutal", "forceful") => {
                push_away(w, edits, at, from, 15);
                format!("{} · Мощный удар: отброшен на 15 фт", t.name)
            }
            ("brutal", "hamstring") => {
                lay(edits.token(w, at), till_next(w, HAMSTRUNG, &mine));
                format!("{} · Подрезающий удар: скорость −15 фт", t.name)
            }
            ("brutal", "staggering") => {
                let target = edits.token(w, at);
                lay(target, till_next(w, STAGGERED, &mine));
                lay(target, till_next(w, HELPLESS, &mine));
                format!(
                    "{} · Потрясающий удар: помеха на следующий спасбросок, нет атак по возможности",
                    t.name
                )
            }
            ("brutal", "sundering") => {
                lay(edits.token(w, at), till_next(w, SUNDERED, &mine));
                format!(
                    "{} · Раскалывающий удар: следующей атаке союзника +5",
                    t.name
                )
            }
            ("eldritch", _) if t.size <= 3 => {
                topple(edits.token(w, at));
                format!("{} · Мистическая кара: сбит с ног", t.name)
            }
            ("stun", _) => {
                let (ok, text) =
                    try_save(w, "Ошеломляющий удар", Ability::Con, monk, &["stunned"])?;
                if ok {
                    let target = edits.token(w, at);
                    lay(target, till_next(w, "speed-half", &mine));
                    lay(target, till_next(w, EXPOSED, &mine));
                } else if !kinds::immune_now(w, t, "stunned") {
                    edits.break_concentration(w, at);
                    lay(edits.token(w, at), till_next(w, "stunned", &mine));
                }
                text
            }
            ("palm", "addle") => {
                let until = terms::own_until(w, &t.id);
                lay(
                    edits.token(w, at),
                    effect(HELPLESS, &mine, until, terms::OWN_START),
                );
                format!("{} · Открытая ладонь: без атак по возможности", t.name)
            }
            ("palm", "push") => {
                let (ok, text) = try_save(w, "Открытая ладонь", Ability::Str, monk, &[])?;
                if !ok {
                    push_away(w, edits, at, from, 15);
                }
                text
            }
            ("palm", "topple") => {
                let (ok, text) = try_save(w, "Открытая ладонь", Ability::Dex, monk, &[])?;
                if !ok {
                    topple(edits.token(w, at));
                }
                text
            }
            ("quiver", _) => {
                // Одна цель за раз.
                for (si, ti) in kinds::everyone(w) {
                    let held = edits
                        .tokens
                        .get(&(si, ti))
                        .unwrap_or(&w.scenes[si].tokens[ti]);
                    if marked(held, QUIVERING, &mine) {
                        let held = edits.token(w, (si, ti));
                        held.effects.retain(|e| {
                            e.condition != QUIVERING || e.source.as_deref() != Some(&mine)
                        });
                    }
                }
                lay(edits.token(w, at), effect(QUIVERING, &mine, u32::MAX, ""));
                format!("{} · Дрожащая ладонь: вибрации ждут сигнала", t.name)
            }
            ("giant", "frost") => {
                lay(edits.token(w, at), till_next(w, CHILLED, &mine));
                format!("{} · Холод мороза: скорость −10 фт", t.name)
            }
            ("giant", "hill") => {
                topple(edits.token(w, at));
                format!("{} · сбит с ног силой холмов", t.name)
            }
            ("hurl", _) => {
                let spell_dc = spells::dc(b.caster, h, "");
                let (ok, text) = try_save(w, "Бросок в ад", Ability::Cha, spell_dc, &[])?;
                if !ok {
                    let fiend =
                        kinds::creature_type(w, t) == Some(crate::creature::CreatureType::Fiend);
                    if !fiend {
                        let n = Formula::parse("8d10")?.roll(&mut w.rng).total as u16;
                        let n = adjust_damage(w, t, n, "псих");
                        edits.apply_hp(w, at, HpChange::Damage(n), false, reports)?;
                    }
                    let until = terms::next_turn_round(w, &mine);
                    let target = edits.token(w, at);
                    for id in [HURLED, "incapacitated"] {
                        lay(target, effect(id, &mine, until, terms::SOURCE_END));
                    }
                }
                text
            }
            _ => continue,
        };
        say(w, reports, t, text);
    }
    // «Выдающийся атлет»: после крита — половина скорости без атак вслед.
    if critical && b.own().is_some() && b.sub("champion", 3) {
        stride(w, edits, me, half, true);
        let text = format!(
            "{} · Выдающийся атлет: ещё {half} фт без атак по возможности",
            b.caster.name
        );
        say(w, reports, b.caster, text);
    }
    Ok(())
}

/// «Подрезающий удар»: −15 футов.
pub(in crate::play::battle) const HAMSTRUNG: &str = "hamstrung";
/// «Холод мороза»: −10 футов.
pub(in crate::play::battle) const CHILLED: &str = "chilled";

fn topple(t: &mut Token) {
    if !kinds::immune(t, "prone") && !t.conditions.iter().any(|c| c == "prone") {
        t.conditions.push("prone".into());
    }
}

/// «Превосходная добыча»: урон метки второму врагу в 30 футах от первого.
fn prey(
    w: &mut World,
    edits: &mut Changes,
    reports: &mut Vec<ChatEntry>,
    b: &Blow,
    me: (usize, usize),
    other: &str,
) -> R {
    let Some(at) = w.find_token(other) else {
        return Ok(());
    };
    let t = w.scenes[at.0].tokens[at.1].clone();
    let n = Formula::parse(mark_die(b))?.roll(&mut w.rng).total as u16;
    let n = adjust_damage(w, &t, n, "силов");
    if n > 0 && t.hp().is_some_and(|hp| hp.max > 0) {
        edits.apply_hp(w, at, HpChange::Damage(n), false, reports)?;
    }
    let own = edits.token(w, me);
    mark(w, own, "prey");
    say(
        w,
        reports,
        &t,
        format!("{} · Превосходная добыча охотника: {n} урона", t.name),
    );
    Ok(())
}

/// Кость «Метки охотника»: у «Убийцы врагов» — к10.
pub(in crate::play::battle) fn mark_die(b: &Blow) -> &'static str {
    if b.is("ranger", 20) { "1d10" } else { "1d6" }
}

/// «Жестокий удар» — одна атака за ход, попала она или нет: переключатель гаснет.
fn strain(w: &World, me: &mut Token) {
    mark(w, me, BRUTAL);
    me.effects.retain(|e| !e.condition.starts_with("brutal:"));
}

/// Промах: «Изученные атаки» воина с 13 уровня, «Жестокий удар» потрачен.
pub(in crate::play::battle) fn missed(w: &World, edits: &mut Changes, b: &Blow, t: &Token) {
    if brutal(w, b) > 0
        && !b.up
        && !b.down
        && let Some(at) = w.find_token(&b.caster.id)
    {
        strain(w, edits.token(w, at));
    }
    if b.is("fighter", 13)
        && b.own().is_some()
        && let Some(at) = w.find_token(&t.id)
    {
        let until = terms::next_turn_round(w, &b.caster.id);
        let studied = effect(STUDIED, &b.caster.id, until, terms::SOURCE_END);
        lay(edits.token(w, at), studied);
    }
}

/// Бросок сделан: одноразовые метки потрачены.
pub(in crate::play::battle) fn spend(
    w: &World,
    edits: &mut Changes,
    b: &Blow,
    t: &Token,
    prowess: bool,
) {
    let id = &b.caster.id;
    if let Some(me) = w.find_token(id) {
        if has(b.caster, AIMED) {
            lift(edits.token(w, me), AIMED);
        }
        if prowess {
            let used = till_next(w, PROWESS, id);
            lay(edits.token(w, me), used);
        }
    }
    if let Some(at) = w.find_token(&t.id) {
        let over = |e: &TimedEffect| match e.condition.as_str() {
            STUDIED => e.source.as_deref() == Some(id),
            EXPOSED => true,
            SUNDERED => e.source.as_deref() != Some(id),
            _ => false,
        };
        if t.effects.iter().any(over) {
            edits.token(w, at).effects.retain(|e| !over(e));
        }
    }
}

/// Прибавка к броску атаки от «Раскалывающего удара».
pub(in crate::play::battle) fn sundered(from: &Token, to: &Token) -> i32 {
    let open = to
        .effects
        .iter()
        .any(|e| e.condition == SUNDERED && e.source.as_deref() != Some(from.id.as_str()));
    5 * i32::from(open)
}

/// Попадание по следопыту с «Защитой от мультиатаки»: остальные атаки врага в
/// этот ход — с помехой.
pub(in crate::play::battle) fn wary(w: &World, edits: &mut Changes, from: &Token, to: &Token) {
    let careful = w
        .hero_on(to)
        .is_some_and(|h| h.system.picked("defensive-tactics", "multiattack-defense"));
    if careful
        && let Some(c) = &w.combat
        && let Some(at) = w.find_token(&from.id)
    {
        let turn = c.current().unwrap_or(&from.id).to_owned();
        let mut e = this_turn(w, "multiattack-defense", &to.id);
        // Срок — конец текущего хода, чей бы он ни был.
        e.spell = Some(format!("{}{turn}", terms::TURN_OF));
        lay(edits.token(w, at), e);
    }
}

/// Попадание по герою: чем он смягчит урон реакцией. Меняет сам урон.
#[allow(clippy::too_many_arguments)]
pub(in crate::play::battle) fn parry(
    w: &mut World,
    edits: &mut Changes,
    reports: &mut Vec<ChatEntry>,
    si: usize,
    b: &Blow,
    t: &Token,
    roll: &mut RollResult,
    critical: bool,
    damage: &mut u16,
    ac: i32,
) -> R<bool> {
    let physical = matches!(
        damage_kind(&b.rule.kind.to_lowercase()),
        "дробящ" | "колющ" | "рубящ"
    );
    // «Острые слова»: бард рядом вычитает кость из броска атаки или урона.
    let mut jeers = Vec::new();
    for bard in bards(w, si, b.caster, t) {
        let answer = consult(|| {
            let bard = w.token(&bard)?;
            let h = w.hero_on(bard)?;
            if !reaction::ready(w, bard) || h.pool("bardic-inspiration") == 0 {
                return None;
            }
            let die = bardic_die(h.sheet.class_level("bard"));
            let text = format!(
                "попадает: {}, {} против КЗ, урон {damage}.",
                t.name, roll.total
            );
            let mut q = Question::new(bard, "Острые слова", text);
            q.who = b.caster.name.clone();
            let price = || reacts(pool("bardic-inspiration", 1));
            if !critical && roll.total - i32::from(die) < ac {
                q = q.option("attack", format!("Из атаки −1к{die}"), price());
            }
            Some(q.option("damage", format!("Из урона −1к{die}"), price()))
        })?;
        if let Some(what) = answer {
            jeers.push((bard, what));
        }
    }
    for (bard, what) in jeers {
        let Some(name) = w.token(&bard).cloned() else {
            continue;
        };
        let die = w
            .hero_on(&name)
            .map_or(6, |h| bardic_die(h.sheet.class_level("bard")));
        let n = Formula::parse(&format!("1d{die}"))?.roll(&mut w.rng).total;
        let text = if what == "attack" {
            add_flat(roll, -n);
            format!("{} · Острые слова: −{n} к броску атаки", name.name)
        } else {
            *damage = damage.saturating_sub(n as u16);
            format!("{} · Острые слова: −{n} урона", name.name)
        };
        say(w, reports, &name, text);
        if what == "attack" && roll.total < ac {
            return Ok(false);
        }
    }
    let answer = consult(|| {
        let me = w.token(&t.id)?;
        let h = w.hero_on(me).filter(|_| beast_form(me).is_none())?;
        if *damage == 0 || !reaction::ready(w, me) || b.caster.id == t.id {
            return None;
        }
        let level = h.sheet.class_level("monk");
        let text = format!("попадает по вам: {}, урон {damage}.", roll.total);
        let mut q = Question::new(me, "Попадание по вам", text);
        q.who = b.caster.name.clone();
        q.pass = "Принять удар".into();
        if h.system.is("monk", 3) && (physical || level >= 13) {
            let flat = modifier(&h, Ability::Dex) + i32::from(level);
            let label = format!("Отразить атаку · −(1к10 + {flat})");
            q = q.option("deflect", label, reacts(Vec::new()));
        }
        if h.sheet.lineage == "stone" && h.pool("giant") > 0 {
            let con = modifier(&h, Ability::Con);
            let label = format!("Каменная стойкость · −(1к12 {con:+})");
            q = q.option("stone", label, reacts(pool("giant", 1)));
        }
        if h.system.sub("hunter", 15) {
            let label = "Превосходная защита · сопротивление этому урону";
            q = q.option("resist", label, reacts(Vec::new()));
        }
        Some(q)
    })?;
    let Some(id) = answer else { return Ok(true) };
    let (Some(h), Some(at)) = (w.hero_on(t), w.find_token(&t.id)) else {
        return Ok(true);
    };
    match id.as_str() {
        "resist" => {
            *damage /= 2;
            let kind = damage_kind(&b.rule.kind.to_lowercase());
            let mut e = this_turn(w, &format!("hunter-resist:{kind}"), &t.id);
            let turn = w.combat.as_ref().and_then(|c| c.current());
            e.spell = Some(format!("{}{}", terms::TURN_OF, turn.unwrap_or(&t.id)));
            lay(edits.token(w, at), e);
            say(
                w,
                reports,
                t,
                format!(
                    "{} · Превосходная защита охотника: урон вдвое меньше",
                    t.name
                ),
            );
        }
        what => {
            let (die, flat) = if what == "deflect" {
                (
                    10,
                    modifier(&h, Ability::Dex) + i32::from(h.sheet.class_level("monk")),
                )
            } else {
                (12, modifier(&h, Ability::Con))
            };
            let n = Formula::parse(&format!("1d{die}"))?.roll(&mut w.rng).total + flat;
            *damage = damage.saturating_sub(n.max(0) as u16);
            let name = if what == "deflect" {
                "Отражение атак"
            } else {
                "Каменная стойкость"
            };
            say(
                w,
                reports,
                t,
                format!("{} · {name}: −{} урона", t.name, n.max(0)),
            );
            if what == "deflect" && *damage == 0 {
                redirect(w, edits, reports, si, b, t, &h)?;
            }
        }
    }
    Ok(true)
}

/// Барды стороны цели, которым есть что сказать.
fn bards(w: &World, si: usize, from: &Token, t: &Token) -> Vec<String> {
    let side = ability::players_side(t);
    if ability::players_side(from) == side {
        return Vec::new();
    }
    let sd = &w.scenes[si];
    sd.tokens
        .iter()
        .filter(|a| {
            a.character.is_some()
                && ability::players_side(a) == side
                && within(&sd.scene.grid, a, from, 60)
                && w.hero_on(a).is_some_and(|h| h.system.sub("lore", 3))
                && reaction::sees(w, si, a, from)
        })
        .map(|a| a.id.clone())
        .collect()
}

/// Отражённая атака летит обратно: 1 очко сосредоточенности.
fn redirect(
    w: &mut World,
    edits: &mut Changes,
    reports: &mut Vec<ChatEntry>,
    si: usize,
    b: &Blow,
    t: &Token,
    h: &Character,
) -> R {
    let reach = if b.rule.ranged { 60 } else { 5 };
    let answer = consult(|| {
        let me = w.token(&t.id)?;
        let sd = &w.scenes[si];
        if w.hero_on(me)?.pool("focus") == 0 {
            return None;
        }
        let mut q = Question::new(
            me,
            "Отражение атак",
            "отражает удар полностью: перенаправить его?",
        );
        let side = ability::players_side(me);
        let foes = sd.tokens.iter().filter(|o| {
            !o.hidden
                && ability::players_side(o) != side
                && o.hp().is_some_and(|hp| hp.current > 0)
                && within(&sd.scene.grid, me, o, reach)
        });
        for o in foes.take(4) {
            q = q.option(&o.id, format!("{} · 1 очко", o.name), pool("focus", 1));
        }
        Some(q)
    })?;
    let Some(at) = answer.as_deref().and_then(|id| w.find_token(id)) else {
        return Ok(());
    };
    let foe = w.scenes[at.0].tokens[at.1].clone();
    let dc = dc(h, Ability::Wis);
    let (ok, value) = super::super::save(w, &foe, Ability::Dex, dc)?;
    let mut line = format!(
        "{} · отражённый удар: Лов {} против СЛ {dc}",
        foe.name,
        kinds::rolled(ok, value)
    );
    if ok {
        line.push_str(" · успех");
    } else {
        let die = martial_die(h.sheet.class_level("monk"));
        let n =
            Formula::parse(&format!("2d{die}"))?.roll(&mut w.rng).total + modifier(h, Ability::Dex);
        let n = adjust_damage(w, &foe, n.max(0) as u16, &b.rule.kind);
        if n > 0 && foe.hp().is_some_and(|hp| hp.max > 0) {
            edits.apply_hp(w, at, HpChange::Damage(n), false, reports)?;
        }
        line.push_str(&format!(" · {n} урона"));
    }
    say(w, reports, &foe, line);
    Ok(())
}
