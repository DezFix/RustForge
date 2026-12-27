//! Умения классов, видов и черт в бою: что срабатывает само, что включает
//! кнопка и о чём спрашивает карточка.

use super::automation_tests::{allowed, foe, put};
use super::level_tests::refused;
use super::turn_tests::{Fight, armed, hero, item};
use super::*;
use rustforge_dnd5e::actions::{AttackChoice, BattleAction, SheetRoll};
use rustforge_dnd5e::sheet::Sheet;
use rustforge_dnd5e::srd::{Ability, Skill};
use rustforge_protocol::RequestAnswer;
use rustforge_protocol::combat::{CombatPrompt, PlacedArea, StrikeOutcome, TokenHp};
use rustforge_protocol::wiki::AreaShape;

/// Союзник: ещё один токен игрока без листа.
fn friend(f: &Fight, id: &str, col: i32, row: i32, hp: (u16, u16)) {
    let mut token = draft(id, None, false);
    token.owner = Some(f.player.clone());
    (token.col, token.row) = (col, row);
    let (current, max) = hp;
    let hp = TokenHp {
        current,
        max,
        temp: 0,
    };
    token.resources.insert("hp".into(), hp);
    put(&f.t, &f.scene, id, token);
}

/// Чудовище бестиария с 200 хитами.
fn beast(f: &Fight, id: &str, stat: &str, col: i32, row: i32) {
    let mut token = draft(id, None, false);
    token.stat = Some(stat.into());
    (token.col, token.row) = (col, row);
    let hp = TokenHp {
        current: 200,
        max: 200,
        temp: 0,
    };
    token.resources.insert("hp".into(), hp);
    put(&f.t, &f.scene, id, token);
}

fn pick(s: &mut Sheet, group: &str, options: &[&str]) {
    let list = options.iter().map(|o| (*o).to_owned()).collect();
    s.options.insert(group.into(), list);
}

impl Fight {
    pub(super) fn asked(&self) -> Option<CombatPrompt> {
        self.t.snapshot(&self.player, None).prompt
    }

    fn reply(&self, option: &str) {
        let p = self.asked().expect("игрока спрашивают");
        let msg = ClientMsg::AnswerPrompt {
            id: p.id,
            option: option.into(),
        };
        allowed(&self.t, &self.player, msg);
    }

    /// Отказаться от всех карточек.
    pub(super) fn pass(&self) {
        for _ in 0..6 {
            if self.asked().is_none() {
                return;
            }
            self.reply("pass");
        }
        panic!("карточки не кончаются: {:?}", self.asked());
    }

    fn hp(&self, id: &str) -> TokenHp {
        self.t.lock().token(id).unwrap().resource("hp").unwrap()
    }

    fn set_hp(&self, id: &str, current: u16) {
        let mut w = self.t.lock();
        let (s, i) = w.find_token(id).unwrap();
        let hp = w.scenes[s].tokens[i].resources.get_mut("hp").unwrap();
        hp.current = current;
        if id == "caster" {
            let mut hero = w.characters.hero(0);
            hero.sheet.hp.current = Some(current);
            hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
            w.characters[0] = hero.to_record().unwrap();
        }
    }

    fn has(&self, id: &str, effect: &str) -> bool {
        let w = self.t.lock();
        let t = w.token(id).unwrap();
        t.effects.iter().any(|e| e.condition == effect) || t.conditions.iter().any(|c| c == effect)
    }

    fn seed(&self, n: u64) {
        self.t.lock().rng.seed(n);
    }

    pub(super) fn sheet(&self) -> rustforge_dnd5e::sheet::Character {
        self.t.lock().characters.hero(0)
    }

    fn pool(&self, id: &str) -> u8 {
        let hero = self.sheet();
        let mut all = hero.derived.resources.iter();
        all.find(|r| r.id == id).map_or(0, |r| r.remaining)
    }

    fn choose(&self, action: &str, target: Option<&str>, choice: &str) {
        let mut msg = self.action(action, target);
        if let Dnd5eMsg::UseAction { choice: c, .. } = &mut msg {
            *c = Some(choice.into());
        }
        allowed(&self.t, &self.player, msg);
    }

    /// Область с центром в клетке.
    fn area(&self, action: &str, shape: AreaShape, feet: u16, col: i32, row: i32) {
        let x = (col as f32 + 0.5) * 70.;
        let y = (row as f32 + 0.5) * 70.;
        let mut msg = self.action(action, None);
        if let Dnd5eMsg::UseAction { placement, .. } = &mut msg {
            *placement = Some(PlacedArea {
                shape,
                feet,
                label: String::new(),
                x,
                y,
                tx: x,
                ty: y,
                more: None,
                follow: None,
            });
        }
        allowed(&self.t, &self.player, msg);
    }

    fn last(&self) -> StrikeOutcome {
        self.strikes().pop().expect("был удар")
    }

    /// Бить `action` по `target`, пока кости не дадут попадание (без крита).
    /// Удар с карточкой ещё не записан: он ждёт ответа.
    fn hit(&self, action: &str, target: &str) {
        for n in 0..40 {
            self.seed(n);
            let before = self.strikes().len();
            self.ok(action, Some(target));
            let list = self.strikes();
            if list.len() == before || (list[before].hit && !list[before].critical) {
                return;
            }
            self.pass();
            self.again();
        }
        panic!("попадания нет");
    }

    fn said(&self, word: &str) -> bool {
        let w = self.t.lock();
        w.chat.iter().any(|e| match &e.body {
            ChatBody::Text { text } => text.contains(word),
            _ => false,
        })
    }

    fn weapon(&self, name: &str) -> String {
        self.find("weapon", name)
    }

    /// Чудовище бьёт героя, пока не попадёт.
    fn struck(&self, source: &str, attack: &str) {
        for n in 0..40 {
            self.seed(n);
            let before = self.strikes().len();
            let action = BattleAction::Attack {
                source: source.into(),
                target: "caster".into(),
                attack: AttackChoice::Monster(attack.into()),
            };
            self.t.act(
                MASTER_ID,
                Dnd5eMsg::Battle {
                    action: Box::new(action),
                },
            );
            if self.asked().is_some() || self.strikes().get(before).is_some_and(|s| s.hit) {
                return;
            }
        }
        panic!("враг не попал");
    }
}

fn reason(s: &StrikeOutcome) -> &str {
    s.reason.as_deref().unwrap_or_default()
}

// --- Воин ---

#[test]
fn a_champion_crits_on_nineteen() {
    let f = armed("fighter", 3, &["longsword"], &[]);
    {
        let mut w = f.t.lock();
        let mut h = w.characters.hero(0);
        h.sheet.subclass = "champion".into();
        h.derived = rustforge_dnd5e::hero::derive(&h.sheet);
        w.characters[0] = h.to_record().unwrap();
    }
    let sword = f.weapon("Длинный меч");
    for n in 0..80 {
        f.seed(n);
        f.ok(&sword, Some("near"));
        f.t.act(MASTER_ID, ClientMsg::EndCombat);
        f.set_hp("near", 200);
    }
    let crits: Vec<i32> = f
        .strikes()
        .iter()
        .filter(|s| s.critical)
        .map(|s| s.roll.total)
        .collect();
    let low = crits.iter().min().unwrap();
    assert!(crits.iter().any(|n| n == low) && crits.iter().max().unwrap() - low == 1);
}

#[test]
fn action_surge_gives_one_more_action_but_no_magic() {
    let f = armed("fighter", 2, &["longsword"], &[]);
    f.start();
    let sword = f.weapon("Длинный меч");
    f.ok(&sword, Some("near"));
    f.refused(&sword, Some("near"));
    f.ok("feat:action-surge", None);
    assert_eq!((f.left("surge"), f.pool("action-surge")), (1, 0));
    f.ok(&sword, Some("near"));
    assert_eq!(f.left("surge"), 0);
    f.refused(&sword, Some("near"));
}

#[test]
fn second_wind_lets_a_veteran_step_away() {
    let f = armed("fighter", 5, &["longsword"], &[]);
    f.start();
    f.set_hp("caster", 10);
    let before = f.left("movement");
    f.ok("second-wind:", None);
    assert_eq!(f.left("movement"), before + 15);
    let step = ClientMsg::MoveToken {
        id: "caster".into(),
        col: 3,
        row: 5,
    };
    allowed(&f.t, &f.player, step);
    assert!(
        f.t.snapshot(MASTER_ID, None).prompt.is_none(),
        "отход безопасен"
    );
}

#[test]
fn studied_attacks_help_after_a_miss() {
    let f = armed("fighter", 13, &["longsword"], &[]);
    beast(&f, "wall", "tarrasque", 5, 6);
    f.start();
    let sword = f.weapon("Длинный меч");
    for n in 0..40 {
        f.seed(n);
        f.ok(&sword, Some("wall"));
        if !f.last().hit {
            break;
        }
        f.again();
    }
    assert!(f.has("wall", "studied"));
    f.ok(&sword, Some("wall"));
    assert!(
        f.last().roll.formula.contains("2d20kh"),
        "{:?}",
        f.last().roll
    );
}

// --- Жрец ---

#[test]
fn divine_spark_heals_and_harms() {
    let f = hero("cleric", 2, |_| {});
    friend(&f, "ally", 7, 5, (5, 60));
    foe(&f.t, &f.scene, "near", 6, 5);
    f.start();
    f.choose("feat:divine-spark", Some("ally"), "heal");
    assert!(f.hp("ally").current > 5);
    assert_eq!(f.pool("channel-divinity"), 1);
    f.again();
    // Единица на кости при успехе спасброска урона не даёт.
    f.seed(3);
    f.choose("feat:divine-spark", Some("near"), "radiant");
    assert!(f.hp("near").current < 200);
    f.again();
    f.refused("feat:divine-spark", Some("near"));
}

#[test]
fn preserve_life_stops_at_half() {
    let f = hero("cleric", 5, |s| s.subclass = "life".into());
    friend(&f, "ally", 7, 5, (1, 40));
    friend(&f, "far", 20, 5, (1, 40));
    f.start();
    f.ok("feat:preserve-life", None);
    assert_eq!(f.hp("ally").current, 20);
    assert_eq!(f.hp("far").current, 1);
}

#[test]
fn blessed_strikes_add_damage_once_a_turn() {
    let f = hero("cleric", 7, |s| {
        s.base = [16, 10, 10, 10, 10, 10];
        s.inventory = vec![item("mace", true)];
        pick(s, "blessed-strikes", &["divine-strike"]);
    });
    foe(&f.t, &f.scene, "near", 6, 5);
    f.start();
    let mace = f.weapon("Булава");
    f.hit(&mace, "near");
    let s = f.last();
    assert!(reason(&s).contains("Божественный удар"), "{s:?}");
}

#[test]
fn divine_intervention_casts_without_a_slot() {
    let f = hero("cleric", 10, |_| {});
    friend(&f, "ally", 6, 5, (1, 90));
    f.start();
    f.choose("feat:divine-intervention", None, "mass-cure-wounds");
    let slots: u8 = f.sheet().sheet.slots_used.iter().sum();
    assert_eq!((slots, f.pool("divine-intervention")), (0, 0));
    assert!(
        f.sheet()
            .derived
            .actions
            .iter()
            .any(|a| a.id == "spell:mass-cure-wounds" && a.unavailable.is_none())
    );
}

// --- Плут ---

fn rogue(level: u8, edit: impl Fn(&mut Sheet)) -> Fight {
    let f = hero("rogue", level, |s| {
        s.base = [10, 16, 10, 10, 10, 10];
        s.inventory = vec![item("rapier", true)];
        edit(s);
    });
    foe(&f.t, &f.scene, "near", 6, 5);
    f
}

#[test]
fn sneak_attack_needs_an_ally_and_adds_itself() {
    let f = rogue(4, |_| {});
    f.start();
    let rapier = f.weapon("Рапира");
    f.hit(&rapier, "near");
    let s = f.last();
    assert!(!reason(&s).contains("Скрытая атака"), "{s:?}");
    friend(&f, "ally", 7, 5, (30, 30));
    f.again();
    f.hit(&rapier, "near");
    let s = f.last();
    assert!(reason(&s).contains("Скрытая атака"), "{s:?}");
    assert!(f.asked().is_none(), "до 5 уровня карточки нет");
}

#[test]
fn cunning_strike_trades_a_die_for_a_fall() {
    let f = rogue(5, |_| {});
    friend(&f, "ally", 7, 5, (30, 30));
    f.start();
    let rapier = f.weapon("Рапира");
    for n in 0..60 {
        f.seed(n);
        f.ok(&rapier, Some("near"));
        if let Some(p) = f.asked() {
            assert_eq!(p.pass.as_deref(), Some("Без добавок"));
            assert!(p.options.iter().any(|o| o.id == "sneak:trip"), "{p:?}");
            f.reply("sneak:trip");
            assert!(reason(&f.last()).contains("2d6") || f.last().damage.is_some());
            if f.has("near", "prone") {
                return;
            }
        }
        f.again();
    }
    panic!("цель не упала");
}

#[test]
fn silence_until_the_end_of_the_turn() {
    let f = armed("paladin", 5, &["longsword"], &[]);
    f.start();
    let sword = f.weapon("Длинный меч");
    f.hit(&sword, "near");
    assert!(f.asked().is_some(), "кара предлагается");
    f.reply("hush");
    let before = f.strikes().len();
    f.ok(&sword, Some("near"));
    assert!(f.asked().is_none());
    assert_eq!(f.strikes().len(), before + 1);
}

#[test]
fn steady_aim_gives_advantage_and_roots() {
    let f = rogue(3, |_| {});
    f.start();
    f.ok("feat:steady-aim", None);
    assert_eq!(f.left("movement"), 0);
    let rapier = f.weapon("Рапира");
    f.ok(&rapier, Some("near"));
    assert!(f.last().roll.formula.contains("kh"), "{:?}", f.last().roll);
}

// --- Варвар ---

#[test]
fn rage_adds_damage_and_reckless_attack_gives_advantage() {
    let f = armed("barbarian", 2, &["longsword"], &[]);
    f.start();
    f.ok("feat:reckless", None);
    f.ok("rage:", None);
    let sword = f.weapon("Длинный меч");
    f.hit(&sword, "near");
    let s = f.last();
    assert!(s.roll.formula.contains("kh"), "{:?}", s.roll);
    assert!(f.has("caster", "reckless"));
    f.refused("feat:reckless", None);
}

#[test]
fn a_brutal_strike_pushes() {
    let f = armed("barbarian", 9, &["longsword"], &[]);
    f.start();
    f.ok("feat:reckless", None);
    f.choose("feat:brutal", None, "forceful");
    let sword = f.weapon("Длинный меч");
    let s = f.hit_with(&sword, "near", || {
        f.ok("feat:reckless", None);
        f.choose("feat:brutal", None, "forceful");
    });
    assert!(reason(&s).contains("Жестокий удар"), "{s:?}");
    let col = f.t.lock().token("near").unwrap().col;
    assert_eq!(col, 9, "отброшен на 15 футов");
    let on = |f: &Fight| {
        let w = f.t.lock();
        let t = w.token("caster").unwrap();
        t.effects.iter().any(|e| e.condition.starts_with("brutal:"))
    };
    assert!(!on(&f), "один раз за ход: переключатель гаснет");
}

#[test]
fn a_missed_brutal_strike_is_spent_too() {
    let f = armed("barbarian", 9, &["longsword"], &[]);
    f.start();
    let sword = f.weapon("Длинный меч");
    for n in 0..80 {
        f.seed(n);
        f.ok("feat:reckless", None);
        f.choose("feat:brutal", None, "forceful");
        f.ok(&sword, Some("near"));
        let w = f.t.lock();
        let me = w.token("caster").unwrap();
        assert!(
            !me.effects
                .iter()
                .any(|e| e.condition.starts_with("brutal:"))
        );
        drop(w);
        if !f.last().hit {
            return;
        }
        {
            let mut w = f.t.lock();
            let (s, i) = w.find_token("near").unwrap();
            w.scenes[s].tokens[i].col = 6;
        }
        f.again();
    }
    panic!("промаха нет");
}

impl Fight {
    /// Как [`Fight::hit`], но с подготовкой в начале каждого хода.
    fn hit_with(&self, action: &str, target: &str, ready: impl Fn()) -> StrikeOutcome {
        for n in 0..40 {
            self.seed(n);
            self.ok(action, Some(target));
            let s = self.last();
            if s.hit && !s.critical {
                return s;
            }
            self.pass();
            self.again();
            ready();
        }
        panic!("попадания нет");
    }
}

#[test]
fn relentless_rage_keeps_the_barbarian_up() {
    let f = hero("barbarian", 11, |s| s.base = [16, 10, 18, 10, 10, 10]);
    beast(&f, "ogre", "ogre", 6, 5);
    f.start();
    for n in 0..60 {
        f.set_hp("caster", 5);
        if !f.has("caster", "rage") {
            f.ok("rage:", None);
        }
        f.seed(n);
        let action = BattleAction::Attack {
            source: "ogre".into(),
            target: "caster".into(),
            attack: AttackChoice::Monster("Палица".into()),
        };
        f.t.act(
            MASTER_ID,
            Dnd5eMsg::Battle {
                action: Box::new(action),
            },
        );
        if f.hp("caster").current == 22 {
            assert!(f.said("Неукротимая ярость"));
            return;
        }
        assert!(n < 59, "ярость не удержала: {:?}", f.hp("caster"));
        f.set_hp("caster", 5);
        f.t.act(MASTER_ID, ClientMsg::EndCombat);
        f.start();
    }
}

// --- Волшебник ---

#[test]
fn an_evoker_spares_friends() {
    let f = hero("wizard", 6, |s| {
        s.subclass = "evoker".into();
        s.spells = vec!["fireball".into()];
    });
    friend(&f, "ally", 9, 5, (30, 30));
    foe(&f.t, &f.scene, "near", 10, 5);
    f.start();
    f.area("spell:fireball", AreaShape::Sphere, 20, 9, 5);
    assert_eq!(f.hp("ally").current, 30);
    assert!(f.hp("near").current < 200);
}

#[test]
fn overchannel_maximizes_damage() {
    let f = hero("wizard", 14, |s| {
        s.subclass = "evoker".into();
        s.spells = vec!["fireball".into()];
    });
    foe(&f.t, &f.scene, "near", 10, 5);
    f.start();
    f.ok("feat:overchannel", None);
    f.area("spell:fireball", AreaShape::Sphere, 20, 10, 5);
    // 48 наибольший урон и модификатор Интеллекта; при успехе — половина.
    let int = i32::from(f.sheet().derived.mods[3]);
    let full = 48 + int;
    let lost = 200 - i32::from(f.hp("near").current);
    assert!(lost == full || lost == full / 2, "{lost} из {full}");
    assert!(!f.has("caster", "overchannel"));
}

// --- Паладин ---

#[test]
fn a_paladin_shields_allies_with_the_aura() {
    let f = hero("paladin", 6, |s| s.base = [10, 10, 10, 10, 10, 16]);
    friend(&f, "ally", 6, 5, (30, 30));
    assert_eq!(f.t.lock().heroes()[0].aura, 10);
    f.start();
    let far = {
        let w = f.t.lock();
        w.token("ally").unwrap().col
    };
    assert_eq!(far, 6);
}

#[test]
fn divine_smite_is_offered_after_a_hit() {
    let f = armed("paladin", 2, &["longsword"], &[]);
    f.start();
    let sword = f.weapon("Длинный меч");
    f.hit(&sword, "near");
    let p = f.asked().expect("кара предлагается");
    assert!(p.options[0].id.starts_with("smite:"), "{p:?}");
    let slots = |f: &Fight| f.sheet().sheet.slots_used[0];
    assert_eq!((slots(&f), f.left("bonus")), (0, 1));
    let paid = p
        .options
        .iter()
        .find(|o| o.label.contains("1 круг"))
        .unwrap();
    f.reply(&paid.id);
    assert_eq!((slots(&f), f.left("bonus")), (1, 0));
    assert!(
        reason(&f.last()).contains("Божественная кара"),
        "{:?}",
        f.last()
    );
}

#[test]
fn lay_on_hands_heals_and_cures() {
    let f = hero("paladin", 5, |_| {});
    friend(&f, "ally", 6, 5, (5, 60));
    {
        let mut w = f.t.lock();
        let (s, i) = w.find_token("ally").unwrap();
        w.scenes[s].tokens[i].conditions.push("poisoned".into());
    }
    f.start();
    f.choose("feat:lay-on-hands", Some("ally"), "12|poisoned");
    assert_eq!(f.hp("ally").current, 17);
    assert!(!f.has("ally", "poisoned"));
    assert_eq!(f.pool("lay-on-hands"), 25 - 12 - 5);
    assert_eq!(f.left("bonus"), 0);
}

// --- Монах ---

fn monk(level: u8) -> Fight {
    let f = hero("monk", level, |s| {
        s.base = [10, 16, 10, 10, 16, 10];
        s.subclass = if level >= 3 { "open-hand" } else { "" }.into();
    });
    foe(&f.t, &f.scene, "near", 6, 5);
    f
}

#[test]
fn a_flurry_strikes_twice_and_offers_the_open_hand() {
    let f = monk(3);
    f.start();
    f.ok("feat:flurry", None);
    assert_eq!((f.left("flurry"), f.pool("focus")), (2, 2));
    let fist = f.weapon("Безоружный удар");
    for n in 0..20 {
        f.seed(n);
        f.ok(&fist, Some("near"));
        if let Some(p) = f.asked() {
            assert!(p.options.iter().any(|o| o.id == "palm:addle"), "{p:?}");
            f.reply("palm:addle");
            assert!(f.has("near", "no-opportunity"));
            assert_eq!(f.left("action"), 1, "действие цело");
            return;
        }
        if f.left("flurry") == 0 {
            f.again();
            f.ok("feat:flurry", None);
        }
    }
    panic!("карточки нет");
}

#[test]
fn a_stunning_strike_asks_and_stuns() {
    let f = monk(5);
    f.start();
    let fist = f.weapon("Безоружный удар");
    for n in 0..60 {
        f.seed(n);
        f.ok(&fist, Some("near"));
        if f.asked()
            .is_some_and(|p| p.options.iter().any(|o| o.id == "stun"))
        {
            f.reply("stun");
            if f.has("near", "stunned") {
                return;
            }
            assert!(
                f.has("near", "exposed"),
                "успех: преимущество следующей атаке"
            );
        }
        f.pass();
        f.again();
        f.t.lock().characters.hero(0);
        if f.pool("focus") == 0 {
            return;
        }
    }
}

#[test]
fn a_monk_deflects_a_weapon_hit() {
    let f = hero("monk", 8, |s| s.base = [10, 16, 10, 10, 16, 10]);
    beast(&f, "bandit", "bandit", 6, 5);
    f.start();
    let full = f.hp("caster").current;
    f.struck("bandit", "Скимитар");
    let p = f.asked().expect("монаха спрашивают");
    assert_eq!(p.options[0].id, "deflect");
    f.reply("deflect");
    f.pass();
    assert_eq!(f.hp("caster").current, full);
    assert!(f.said("Отражение атак"));
}

// --- Следопыт ---

#[test]
fn a_hunter_slays_the_wounded() {
    let f = armed("ranger", 3, &["longsword"], &[]);
    f.edit(|s| {
        s.subclass = "hunter".into();
        pick(s, "hunters-prey", &["colossus-slayer"]);
    });
    f.start();
    f.set_hp("near", 150);
    let sword = f.weapon("Длинный меч");
    f.hit(&sword, "near");
    let s = f.last();
    assert!(reason(&s).contains("Убийца колоссов"), "{s:?}");
}

#[test]
fn a_horde_breaker_gets_a_second_target() {
    let f = armed("ranger", 3, &["longsword"], &[]);
    f.edit(|s| {
        s.subclass = "hunter".into();
        pick(s, "hunters-prey", &["horde-breaker"]);
    });
    foe(&f.t, &f.scene, "side", 6, 6);
    f.start();
    let sword = f.weapon("Длинный меч");
    f.ok(&sword, Some("near"));
    f.refused(&sword, Some("near"));
    f.ok(&sword, Some("side"));
    f.refused(&sword, Some("side"));
}

impl Fight {
    fn edit(&self, run: impl Fn(&mut Sheet)) {
        let mut w = self.t.lock();
        let mut h = w.characters.hero(0);
        run(&mut h.sheet);
        h.derived = rustforge_dnd5e::hero::derive(&h.sheet);
        w.characters[0] = h.to_record().unwrap();
    }
}

// --- Бард ---

#[test]
fn a_bard_inspires_an_ally() {
    let f = hero("bard", 5, |s| s.base = [10, 10, 10, 10, 10, 16]);
    friend(&f, "ally", 6, 5, (30, 30));
    f.start();
    let had = f.pool("bardic-inspiration");
    f.ok("feat:inspire", Some("ally"));
    assert!(f.has("ally", "bardic:8"));
    assert_eq!(f.pool("bardic-inspiration"), had - 1);
    f.again();
    f.refused("feat:inspire", Some("ally"));
    f.choose("feat:inspiration-font", None, "1");
    assert_eq!(f.pool("bardic-inspiration"), had);
    assert_eq!(f.sheet().sheet.slots_used[0], 1);
}

// --- Друид ---

#[test]
fn a_druid_turns_into_a_known_beast() {
    let f = hero("druid", 2, |s| pick(s, "wild-shapes", &["wolf", "rat"]));
    let msg = Dnd5eMsg::ChooseOptions {
        id: "mage".into(),
        options: [(
            "wild-shapes".to_owned(),
            vec!["wolf".into(), "rat".into(), "cat".into()],
        )]
        .into(),
    };
    allowed(&f.t, &f.player, msg);
    f.start();
    f.choose("feat:wild-shape", None, "wild:wolf");
    let h = f.sheet();
    assert_eq!((h.sheet.form.as_str(), h.sheet.hp.temp), ("wild:wolf", 2));
    assert_eq!((f.pool("wild-shape"), f.left("bonus")), (1, 0));
}

#[test]
fn lands_aid_harms_and_heals() {
    let f = hero("druid", 3, |s| {
        s.subclass = "land".into();
        s.base = [10, 10, 10, 10, 16, 10];
    });
    friend(&f, "ally", 9, 5, (5, 60));
    foe(&f.t, &f.scene, "near", 10, 5);
    f.start();
    f.area("feat:lands-aid", AreaShape::Sphere, 10, 9, 5);
    assert!(f.hp("ally").current > 5);
    assert!(f.hp("near").current < 200);
}

// --- Чародей ---

#[test]
fn quickened_magic_costs_a_bonus_action() {
    let f = hero("sorcerer", 5, |s| {
        s.spells = vec!["fireball".into()];
        pick(s, "metamagic", &["quickened", "subtle"]);
    });
    foe(&f.t, &f.scene, "near", 10, 5);
    f.start();
    f.ok("feat:meta:quickened", None);
    f.area("spell:fireball", AreaShape::Sphere, 20, 10, 5);
    assert_eq!((f.left("action"), f.left("bonus")), (1, 0));
    assert_eq!(f.pool("sorcery"), 3);
    assert!(!f.has("caster", "meta:quickened"));
}

/// «Усиленное заклинание»: отказ оставляет урон как есть, согласие за очко
/// перебрасывает низкие кости.
#[test]
fn empowered_magic_rerolls_low_damage_dice() {
    let cast = |seed: u64, option: &str| {
        let f = hero("sorcerer", 5, |s| {
            // Случайные характеристики сдвигали бы бросок атаки между повторами.
            s.base = [10, 10, 10, 10, 10, 16];
            s.bonus = [0; 6];
            s.cantrips = vec!["fire-bolt".into()];
            pick(s, "metamagic", &["empowered", "subtle"]);
        });
        foe(&f.t, &f.scene, "near", 10, 5);
        f.set_hp("near", 200);
        f.start();
        f.seed(seed);
        f.ok("spell:fire-bolt", Some("near"));
        let p = f.asked()?;
        assert_eq!(p.title.as_deref(), Some("Усиленное заклинание"));
        f.reply(option);
        let dealt = 200 - f.hp("near").current;
        let kept = p.text == format!("наносит заклинанием {dealt} урона.");
        Some((kept, f.pool("sorcery")))
    };
    let mut changed = false;
    for seed in 0..12 {
        let Some((kept, left)) = cast(seed, "pass") else {
            continue;
        };
        assert!(kept);
        assert_eq!(left, 5);
        let (kept, left) = cast(seed, "empowered").unwrap();
        assert_eq!(left, 4);
        changed |= !kept;
    }
    assert!(changed, "кости перебросились");
}

#[test]
fn sorcery_points_become_a_slot() {
    let f = hero("sorcerer", 3, |_| {});
    f.start();
    let slots = f.sheet().derived.spellcasting.as_ref().unwrap().slots[0];
    f.choose("feat:sorcery-font", None, "slot:1");
    assert_eq!(
        f.sheet().derived.spellcasting.as_ref().unwrap().slots[0],
        slots + 1
    );
    assert_eq!(f.pool("sorcery"), 1);
}

#[test]
fn innate_sorcery_raises_the_save() {
    let f = hero("sorcerer", 1, |_| {});
    f.start();
    f.ok("feat:innate-sorcery", None);
    assert!(f.has("caster", "innate-sorcery"));
    assert_eq!(f.pool("innate-sorcery"), 1);
}

// --- Колдун ---

#[test]
fn the_dark_one_blesses_a_kill() {
    let f = hero("warlock", 5, |s| {
        s.subclass = "fiend".into();
        s.base = [10, 10, 10, 10, 10, 16];
        s.cantrips = vec!["eldritch-blast".into()];
        pick(s, "invocations", &["agonizing-blast", "repelling-blast"]);
    });
    foe(&f.t, &f.scene, "near", 8, 5);
    f.start();
    f.set_hp("near", 1);
    for n in 0..40 {
        f.seed(n);
        f.ok("spell:eldritch-blast", Some("near"));
        if f.hp("near").current == 0 {
            break;
        }
        f.pass();
        f.again();
    }
    assert!(f.hp("caster").temp >= 5, "{:?}", f.hp("caster"));
}

#[test]
fn magical_cunning_returns_half_the_pact() {
    let f = hero("warlock", 11, |_| {});
    f.edit(|s| s.slots_used[4] = 3);
    f.ok("feat:magical-cunning", None);
    assert_eq!(f.sheet().sheet.slots_used[4], 1);
    f.refused("feat:magical-cunning", None);
}

// --- Виды ---

#[test]
fn a_dragonborn_breathes_instead_of_one_attack() {
    let f = armed("fighter", 5, &["longsword"], &[]);
    f.edit(|s| {
        s.species = "dragonborn".into();
        s.lineage = "red".into();
    });
    f.start();
    let sword = f.weapon("Длинный меч");
    let action = f.action("feat:breath-cone", None);
    let mut msg = action;
    if let Dnd5eMsg::UseAction { placement, .. } = &mut msg {
        *placement = Some(PlacedArea {
            shape: AreaShape::Cone,
            feet: 15,
            label: String::new(),
            x: 5.5 * 70.,
            y: 5.5 * 70.,
            tx: 7.5 * 70.,
            ty: 5.5 * 70.,
            more: None,
            follow: None,
        });
    }
    allowed(&f.t, &f.player, msg);
    assert!(f.hp("near").current < 200);
    f.ok(&sword, Some("near"));
    f.refused(&sword, Some("near"));
}

#[test]
fn an_orc_stays_at_one_hit_point() {
    let f = hero("fighter", 3, |s| s.species = "orc".into());
    beast(&f, "ogre", "ogre", 6, 5);
    f.start();
    f.set_hp("caster", 3);
    f.struck("ogre", "Палица");
    assert_eq!(f.hp("caster").current, 1);
    assert!(f.said("Неукротимость орка"));
}

/// Старые герои без выбора открываются и знают, чего не хватает.
#[test]
fn a_finished_hero_picks_what_is_missing() {
    let f = hero("sorcerer", 2, |_| {});
    let msg = |ids: &[&str]| Dnd5eMsg::ChooseOptions {
        id: "mage".into(),
        options: [(
            "metamagic".to_owned(),
            ids.iter().map(|i| (*i).to_owned()).collect(),
        )]
        .into(),
    };
    allowed(&f.t, &f.player, msg(&["subtle", "careful"]));
    assert_eq!(f.sheet().sheet.options["metamagic"], ["subtle", "careful"]);
    let mut rx = f.t.subscribe();
    f.t.act(&f.player, msg(&["subtle", "distant"]));
    assert!(
        denied(&seen(&mut rx, &f.player)),
        "замена — только с уровнем"
    );
}

// --- Проверки и броски с листа ---

impl Fight {
    /// Бросок с листа: итог, формула и подпись.
    fn sheet_roll(&self, roll: SheetRoll) -> (i32, String, String) {
        let msg = Dnd5eMsg::SheetRoll {
            id: self.sheet().id.clone(),
            roll,
            audience: Audience::Public,
        };
        allowed(&self.t, &self.player, msg);
        let w = self.t.lock();
        match &w.chat.back().unwrap().body {
            ChatBody::Roll { label, roll, .. } => (
                roll.total,
                roll.formula.clone(),
                label.clone().unwrap_or_default(),
            ),
            other => panic!("{other:?}"),
        }
    }

    /// Мастер просит героя о проверке; герой бросает.
    fn request(&self, roll: SheetRoll, dc: i32) -> (u32, RequestAnswer) {
        let msg = Dnd5eMsg::RequestRoll {
            roll,
            dc: Some(dc),
            hide_dc: true,
            heroes: vec![self.sheet().id.clone()],
        };
        allowed(&self.t, MASTER_ID, msg);
        let entry = self.answer().0;
        self.answer_with(entry, None);
        self.answer()
    }

    fn answer_with(&self, entry: u32, fix: Option<&str>) {
        let msg = Dnd5eMsg::AnswerRequest {
            entry,
            hero: self.sheet().id.clone(),
            fix: fix.map(Into::into),
        };
        allowed(&self.t, &self.player, msg);
    }

    fn answer(&self) -> (u32, RequestAnswer) {
        let w = self.t.lock();
        let mut all = w.chat.iter().rev();
        all.find_map(|e| match &e.body {
            ChatBody::Request { answers, .. } => Some((e.id, answers[0].clone())),
            _ => None,
        })
        .expect("запрос в летописи")
    }
}

fn str_check() -> SheetRoll {
    SheetRoll::Ability {
        ability: Ability::Str,
    }
}

#[test]
fn reliable_talent_never_rolls_low() {
    let f = hero("rogue", 7, |s| s.skills = vec![Skill::Stealth]);
    let bonus = |f: &Fight, skill: Skill| {
        let h = f.sheet();
        let mut lines = h.derived.skills.iter();
        i32::from(lines.find(|l| l.skill == skill).unwrap().bonus)
    };
    let own = bonus(&f, Skill::Stealth);
    let mut noted = false;
    for n in 0..40 {
        f.seed(n);
        let skill = Skill::Stealth;
        let (total, _, label) = f.sheet_roll(SheetRoll::Skill { skill });
        assert!(total >= 10 + own, "{total} {label}");
        noted |= label.contains("надёжный талант");
    }
    assert!(noted);
    // Без владения навыком талант не помогает.
    let skill = Skill::Arcana;
    let low = (0..40).any(|n| {
        f.seed(n);
        f.sheet_roll(SheetRoll::Skill { skill }).0 < 10 + bonus(&f, skill)
    });
    assert!(low || bonus(&f, skill) > 0);
}

#[test]
fn indomitable_might_uses_the_strength_score() {
    let f = hero("barbarian", 18, |s| s.base = [18, 10, 10, 10, 10, 10]);
    let score = i32::from(f.sheet().derived.scores[0]);
    let lowest = (0..40)
        .map(|n| {
            f.seed(n);
            f.sheet_roll(str_check()).0
        })
        .min();
    assert_eq!(lowest, Some(score));
}

#[test]
fn rage_and_instinct_help_checks() {
    let f = hero("barbarian", 7, |_| {});
    let id = "caster";
    let initiative = |f: &Fight| {
        let w = f.t.lock();
        w.system.initiative_formula(&w, w.token(id).unwrap())
    };
    assert!(initiative(&f).starts_with("2d20kh1"), "дикий инстинкт");
    assert!(f.sheet_roll(str_check()).1.starts_with("1d20"));
    f.start();
    f.ok("rage:", None);
    let (_, formula, label) = f.sheet_roll(str_check());
    assert!(formula.starts_with("2d20kh1"), "{formula}");
    assert!(label.contains("ярость"), "{label}");
    // «Знание дикости»: в ярости Восприятие — тоже проверка Силы.
    let skill = Skill::Perception;
    let (_, formula, _) = f.sheet_roll(SheetRoll::Skill { skill });
    assert!(formula.starts_with("2d20kh1"), "{formula}");
}

#[test]
fn a_halfling_rerolls_ones_on_initiative() {
    let f = hero("fighter", 1, |s| s.species = "halfling".into());
    let w = f.t.lock();
    let formula = w.system.initiative_formula(&w, w.token("caster").unwrap());
    assert!(formula.contains("d20r1"), "{formula}");
}

/// «Тактический ум»: +1к10 после провала, «Второе дыхание» тратится, только
/// если помогло.
#[test]
fn tactical_mind_costs_a_breath_only_on_success() {
    let f = hero("fighter", 2, |s| s.base = [10; 6]);
    let (mut helped, mut wasted) = (false, false);
    for n in 0..60 {
        if helped && wasted {
            break;
        }
        f.seed(n);
        let left = f.pool("second-wind");
        if left == 0 {
            break;
        }
        let (entry, a) = f.request(str_check(), 15);
        let Some(fix) = a.fixes.iter().find(|x| x.id == "tactical-mind") else {
            continue;
        };
        assert_eq!(a.success, Some(false));
        assert!(!fix.label.contains("15"), "сложность скрыта");
        f.answer_with(entry, Some("tactical-mind"));
        let after = f.answer().1;
        assert!(after.total > a.total);
        assert!(after.fixes.is_empty(), "второй раз тем же не помочь");
        let good = after.success == Some(true);
        assert_eq!(f.pool("second-wind"), left - u8::from(good));
        helped |= good;
        wasted |= !good;
    }
    assert!(helped && wasted);
}

#[test]
fn accepting_a_failure_clears_the_offer() {
    let f = hero("fighter", 2, |s| s.base = [10; 6]);
    for n in 0..40 {
        f.seed(n);
        let (entry, a) = f.request(str_check(), 12);
        if a.fixes.is_empty() {
            continue;
        }
        f.answer_with(entry, Some(""));
        let after = f.answer().1;
        assert_eq!((after.total, after.success), (a.total, Some(false)));
        assert!(after.fixes.is_empty() && after.roll.is_none());
        assert_eq!(f.pool("second-wind"), 2);
        let msg = Dnd5eMsg::AnswerRequest {
            entry,
            hero: f.sheet().id.clone(),
            fix: Some("tactical-mind".into()),
        };
        refused(&f.t, &f.player, msg);
        return;
    }
    panic!("провала не было");
}

/// «Рефлексы вора»: в первом раунде два хода, дальше один.
#[test]
fn a_master_thief_takes_two_turns_in_the_first_round() {
    let f = rogue(17, |s| s.subclass = "thief".into());
    f.start();
    let turns = |f: &Fight| {
        let w = f.t.lock();
        let c = w.combat.as_ref().unwrap();
        let own = c.order.iter().filter(|x| x.token == "caster").count();
        (c.round, c.current() == Some("caster"), own)
    };
    let mut first = 0;
    let mut second = 0;
    // Первый раунд начинается с хода вора.
    for _ in 0..12 {
        let (round, mine, own) = turns(&f);
        match round {
            1 => first += usize::from(mine),
            2 => {
                assert_eq!(own, 1);
                second += usize::from(mine);
            }
            _ => break,
        }
        f.t.act(MASTER_ID, ClientMsg::NextTurn);
    }
    assert_eq!((first, second), (2, 1));
}

/// Предпросмотр области умения показывает цели и ничего не тратит.
#[test]
fn a_feature_area_is_previewed_for_free() {
    let f = hero("fighter", 1, |s| {
        s.species = "dragonborn".into();
        s.lineage = rustforge_dnd5e::rules::species("dragonborn")
            .unwrap()
            .lineages[0]
            .id
            .clone();
    });
    foe(&f.t, &f.scene, "near", 6, 5);
    f.start();
    let before = (f.pool("breath"), f.left("action"));
    let (x, y) = (5.5 * 70., 5.5 * 70.);
    let action = BattleAction::PreviewArea {
        source: "caster".into(),
        spell: "feat:breath-line".into(),
        placement: PlacedArea {
            shape: AreaShape::Line,
            feet: 30,
            label: String::new(),
            x,
            y,
            tx: x + 200.,
            ty: y,
            more: None,
            follow: None,
        },
        request: 7,
    };
    let action = Box::new(action);
    allowed(&f.t, &f.player, Dnd5eMsg::Battle { action });
    assert_eq!((f.pool("breath"), f.left("action")), before);
}

/// Друид круга земли: ячейки на коротком отдыхе и одно заклинание круга даром.
#[test]
fn natural_recovery_has_two_uses() {
    let f = hero("druid", 6, |s| {
        s.subclass = "land".into();
        pick(s, "circle-land", &["arid"]);
        s.slots_used[0] = 2;
        s.slots_used[2] = 1;
    });
    foe(&f.t, &f.scene, "near", 6, 5);
    let slots = |f: &Fight| f.sheet().sheet.slots_used;
    let rest = Dnd5eMsg::Progress {
        action: rustforge_dnd5e::actions::ProgressAction::Rest {
            kind_of_rest: rustforge_protocol::progress::RestKind::Short,
            heroes: vec![rustforge_protocol::progress::RestTarget {
                hero: f.sheet().id.clone(),
                dice: 0,
                recovery: Some(vec![0, 0, 1, 0, 0]),
                other_dice: Default::default(),
            }],
        },
    };
    allowed(&f.t, MASTER_ID, rest);
    assert_eq!(slots(&f)[2], 0);
    assert_eq!(f.pool("natural-recovery"), 1, "бесплатное заклинание цело");
}

// --- Умения старших уровней ---

#[test]
fn a_monk_shakes_off_a_condition_at_the_end_of_the_turn() {
    let f = monk(10);
    {
        let mut w = f.t.lock();
        let (s, i) = w.find_token("caster").unwrap();
        let list = &mut w.scenes[s].tokens[i].conditions;
        list.extend(["poisoned".to_owned(), "frightened".to_owned()]);
    }
    f.start();
    f.t.act(MASTER_ID, ClientMsg::NextTurn);
    f.pass();
    let left = ["poisoned", "frightened"].map(|c| f.has("caster", c));
    assert_eq!(left, [true, false], "за ход — одно состояние");
}

#[test]
fn a_druid_casts_in_beast_shape_only_from_the_eighteenth_level() {
    let casts = |level: u8| {
        let f = hero("druid", level, |s| {
            s.spells = vec!["healing-word".into()];
        });
        let mut options = f.sheet().sheet.options.clone();
        let shapes = vec!["wolf".into(), "rat".into(), "cat".into()];
        options.insert("wild-shapes".into(), shapes);
        let msg = Dnd5eMsg::ChooseOptions {
            id: "mage".into(),
            options,
        };
        allowed(&f.t, MASTER_ID, msg);
        f.start();
        f.choose("feat:wild-shape", None, "wild:wolf");
        f.again();
        f.t.act(&f.player, f.action("spell:healing-word", Some("caster")));
        f.sheet().sheet.slots_used[0] > 0
    };
    assert!(!casts(5));
    assert!(casts(18));
}

#[test]
fn power_words_of_a_great_bard_reach_a_second_target() {
    let f = hero("bard", 20, |_| {});
    foe(&f.t, &f.scene, "near", 6, 5);
    foe(&f.t, &f.scene, "next", 7, 5);
    for id in ["near", "next"] {
        f.set_hp(id, 60);
    }
    f.start();
    f.ok("spell:power-word-kill", Some("near"));
    f.reply("next");
    assert_eq!((f.hp("near").current, f.hp("next").current), (0, 0));
}

#[test]
fn devils_sight_pierces_magical_darkness() {
    let sees = |known: bool| {
        let f = hero("warlock", 2, |s| {
            s.species = "human".into();
            if known {
                pick(s, "invocations", &["devils-sight"]);
            }
        });
        foe(&f.t, &f.scene, "near", 7, 5);
        let msg = ClientMsg::SetLighting {
            scene_id: f.scene.clone(),
            lighting: rustforge_protocol::vision::Lighting {
                vision: true,
                darkness: 1.0,
                ..Default::default()
            },
        };
        f.t.act(MASTER_ID, msg);
        {
            let mut w = f.t.lock();
            let (s, i) = w.find_token("near").unwrap();
            w.scenes[s].tokens[i].concentration = Some(darkness_at(7, 5));
        }
        let view = f.t.snapshot(&f.player, None).content;
        view.tokens.iter().any(|t| t.id == "near")
    };
    assert!(!sees(false));
    assert!(sees(true));
}

/// Сосредоточение на «Тьме» с центром в клетке.
fn darkness_at(col: i32, row: i32) -> rustforge_protocol::combat::Concentration {
    let (x, y) = ((col as f32 + 0.5) * 70., (row as f32 + 0.5) * 70.);
    rustforge_protocol::combat::Concentration {
        area: Some(PlacedArea {
            shape: AreaShape::Sphere,
            feet: 15,
            label: String::new(),
            x,
            y,
            tx: x,
            ty: y,
            more: None,
            follow: None,
        }),
        traits: rustforge_protocol::combat::AreaTraits {
            obscures: true,
            truesight_pierces: true,
            ..Default::default()
        },
        spell: "darkness".into(),
        until_round: 100,
        level: 2,
    }
}

#[test]
fn slow_fall_softens_the_landing_for_a_reaction() {
    let fallen = |level: u8, soft: bool| {
        let f = monk(level);
        f.start();
        let rise = ClientMsg::SetElevation {
            id: "caster".into(),
            feet: 30,
            flying: true,
        };
        f.t.act(MASTER_ID, rise);
        f.seed(7);
        f.set_hp("caster", 20);
        let prone = ClientMsg::SetCondition {
            id: "caster".into(),
            condition: "prone".into(),
            on: true,
        };
        f.t.act(MASTER_ID, prone);
        if soft && f.asked().is_some() {
            f.reply("slow");
        }
        f.pass();
        (20 - f.hp("caster").current, f.left("reaction"))
    };
    let (full, _) = fallen(3, false);
    assert!((3..=18).contains(&full), "3к6, а вышло {full}");
    // С 4 уровня 3к6 урона гасят двадцать и больше.
    assert_eq!(fallen(4, true), (0, 0));
}

/// Временные хиты «Дикого облика» — по уровню друида, а не героя.
#[test]
fn wild_shape_counts_druid_levels_only() {
    let f = hero("druid", 5, |s| {
        s.multi = vec![rustforge_dnd5e::sheet::ExtraClass {
            class: "fighter".into(),
            level: 3,
            ..Default::default()
        }];
        pick(s, "wild-shapes", &["wolf", "rat"]);
    });
    let known = vec!["wolf".into(), "rat".into(), "cat".into()];
    let msg = Dnd5eMsg::ChooseOptions {
        id: "mage".into(),
        options: [("wild-shapes".to_owned(), known)].into(),
    };
    allowed(&f.t, &f.player, msg);
    f.start();
    f.choose("feat:wild-shape", None, "wild:wolf");
    assert_eq!(f.sheet().sheet.hp.temp, 2);
}

/// «Дикий спутник» тратит облик, а когда обликов нет — ячейку заклинания.
#[test]
fn a_wild_companion_costs_a_shape_or_a_slot() {
    let f = hero("druid", 2, |s| s.base = [10, 10, 10, 10, 16, 10]);
    let call = |col: i32| {
        let mut msg = f.action("feat:wild-companion", None);
        if let Dnd5eMsg::UseAction { cell, choice, .. } = &mut msg {
            *cell = Some([col, 6]);
            *choice = Some("rat".into());
        }
        msg
    };
    let familiars = || f.t.lock().scenes[0].tokens.len() - 1;
    let slots = || f.sheet().sheet.slots_used[0];
    allowed(&f.t, &f.player, call(5));
    assert_eq!((familiars(), f.pool("wild-shape"), slots()), (1, 1, 0));
    f.edit(|s| {
        s.resources_spent.insert("wild-shape".into(), 2);
    });
    allowed(&f.t, &f.player, call(6));
    assert_eq!(
        (familiars(), slots()),
        (1, 1),
        "новый фамильяр сменил прежнего"
    );
    // Ни облика, ни ячейки — никто не приходит.
    f.edit(|s| s.slots_used = [9; 9]);
    refused(&f.t, &f.player, call(4));
    assert_eq!(familiars(), 1);
}
