//! Заклинания раздела «Заклинания точнее»: формы, запас хитов, кары, сферы и
//! снятие магии (SRD 5.2.1).

use super::automation_tests::{allowed, foe, mage, put};
use super::*;
use rustforge_dnd5e::actions::{AttackChoice, BattleAction, SheetRoll};
use rustforge_dnd5e::srd::{Ability, Skill};
use rustforge_protocol::combat::{HpChange, StrikeOutcome, TimedEffect, TokenHp};

type Cast = (Arc<Table>, tempfile::TempDir, String, String);

fn cast(t: &Table, player: &str, spell: &str, targets: &[&str], variant: Option<&str>, circle: u8) {
    allowed(t, player, targets_msg(spell, targets, variant, circle));
}

fn targets_msg(spell: &str, targets: &[&str], variant: Option<&str>, circle: u8) -> Dnd5eMsg {
    Dnd5eMsg::CastTargets {
        center: None,
        hero: "mage".into(),
        spell: spell.into(),
        targets: targets.iter().map(|x| (*x).into()).collect(),
        circle: (circle > 0).then_some(circle),
        variant: variant.map(Into::into),
    }
}

fn effects(t: &Table, id: &str) -> Vec<String> {
    let w = t.lock();
    let token = w.token(id).unwrap();
    token.effects.iter().map(|e| e.condition.clone()).collect()
}

fn has(t: &Table, id: &str, condition: &str) -> bool {
    effects(t, id).iter().any(|e| e == condition)
}

fn hp(t: &Table, id: &str) -> TokenHp {
    t.lock().token(id).unwrap().resources["hp"]
}

fn hurt(t: &Table, id: &str, n: u16) {
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: id.into(),
            change: HpChange::Damage(n),
        },
    );
}

/// Союзник игрока без листа героя: 200 хитов рядом с магом.
fn ally(t: &Table, scene: &str, player: &str, id: &str) {
    let mut token = draft(id, Some(player), false);
    (token.col, token.row) = (6, 6);
    let hp = TokenHp {
        current: 100,
        max: 100,
        temp: 0,
    };
    token.resources.insert("hp".into(), hp);
    put(t, scene, id, token);
}

fn put_effect(t: &Table, id: &str, condition: &str, source: Option<&str>) {
    let mut w = t.lock();
    let (si, ti) = w.find_token(id).unwrap();
    w.scenes[si].tokens[ti].effects.push(TimedEffect {
        condition: condition.into(),
        until_round: 99,
        source: source.map(Into::into),
        drops_temp_hp: false,
        spell: None,
        circle: 0,
    });
}

fn formula(t: &Table, player: &str, roll: SheetRoll) -> String {
    allowed(
        t,
        player,
        Dnd5eMsg::SheetRoll {
            id: "mage".into(),
            roll,
            audience: Audience::Public,
        },
    );
    let w = t.lock();
    let last = w.chat.iter().rev().find_map(|e| match &e.body {
        ChatBody::Roll { roll, .. } => Some(roll.formula.clone()),
        _ => None,
    });
    last.unwrap()
}

fn last_strike(t: &Table) -> Option<StrikeOutcome> {
    let w = t.lock();
    w.chat.iter().rev().find_map(|e| match &e.body {
        ChatBody::Strike { outcome } => Some((**outcome).clone()),
        _ => None,
    })
}

fn texts(t: &Table) -> String {
    let w = t.lock();
    let lines: Vec<String> = w
        .chat
        .iter()
        .filter_map(|e| match &e.body {
            ChatBody::Text { text } => Some(text.clone()),
            ChatBody::Roll { label, .. } => label.clone(),
            _ => None,
        })
        .collect();
    lines.join("\n")
}

/// Бой, в котором ходит маг.
fn fight(t: &Table, scene: &str) {
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.into(),
            group: false,
            surprised: Vec::new(),
        },
    );
    super::automation_tests::give_turn(t, "caster");
}

/// Дать магу лист с известной заклинательной характеристикой.
fn armed(c: &Cast, items: &[&str]) {
    let mut w = c.0.lock();
    let mut hero = w.characters.hero(0);
    super::automation_tests::plain(&mut hero, "wizard");
    hero.sheet.level = 5;
    hero.sheet.base = [10, 10, 10, 10, 10, 18];
    hero.sheet.bonus = [0; 6];
    hero.sheet.inventory = items
        .iter()
        .map(|id| super::turn_tests::item(id, true))
        .collect();
    let casting = hero.derived.spellcasting.clone();
    hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
    hero.derived.spellcasting = casting;
    hero.derived.actions = rustforge_dnd5e::casting::hero_actions(&hero.sheet, &hero.derived);
    w.characters[0] = hero.to_record().unwrap();
}

#[test]
fn enhance_ability_gives_advantage_on_chosen_checks_only() {
    let (t, _d, scene, player) = mage(&["enhance-ability"]);
    let _ = scene;
    cast(&t, &player, "enhance-ability", &["caster"], Some("str"), 2);
    assert!(has(&t, "caster", "enhance-ability:str"));
    let strong = SheetRoll::Skill {
        skill: Skill::Athletics,
    };
    let wise = SheetRoll::Ability {
        ability: Ability::Wis,
    };
    assert!(formula(&t, &player, strong).starts_with("2d20kh1"));
    assert!(formula(&t, &player, wise).starts_with("1d20"));
}

#[test]
fn an_unknown_form_is_refused_and_costs_nothing() {
    let (t, _d, _scene, player) = mage(&["enhance-ability"]);
    let mut rx = t.subscribe();
    let msg = targets_msg("enhance-ability", &["caster"], Some("con"), 2);
    t.act(&player, msg);
    assert!(denied(&seen(&mut rx, &player)));
    assert_eq!(t.lock().characters.hero(0).sheet.slots_used, [0; 9]);
}

#[test]
fn aid_raises_the_maximum_and_does_not_stack() {
    let c = mage(&["aid"]);
    // Настоящий волшебник 5 уровня: после первой ячейки лист пересчитан.
    armed(&c, &[]);
    let (t, _d, scene, player) = c;
    foe(&t, &scene, "friend", 6, 5);
    let max = t.lock().characters.hero(0).derived.hp_max;
    cast(&t, &player, "aid", &["caster", "friend"], None, 2);
    assert_eq!(hp(&t, "caster").max, max + 5);
    assert_eq!(hp(&t, "friend").max, 205);
    assert_eq!(hp(&t, "friend").current, 205);
    // Ячейка 3 круга даёт +10, а не ещё +10 сверху.
    cast(&t, &player, "aid", &["caster", "friend"], None, 3);
    assert_eq!(hp(&t, "caster").max, max + 10);
    assert_eq!(hp(&t, "friend").max, 210);
}

#[test]
fn enlarge_asks_a_foe_for_a_save_but_not_a_friend() {
    let (t, _d, scene, player) = mage(&["enlarge-reduce"]);
    ally(&t, &scene, &player, "friend");
    cast(&t, &player, "enlarge-reduce", &["friend"], Some("grow"), 2);
    assert!(has(&t, "friend", "enlarge-reduce:grow"));
    assert!(!texts(&t).contains("против СЛ"), "{}", texts(&t));
    foe(&t, &scene, "foe", 6, 5);
    cast(&t, &player, "enlarge-reduce", &["foe"], Some("shrink"), 2);
    // СЛ 40 провальна всегда.
    assert!(has(&t, "foe", "enlarge-reduce:shrink"));
    assert!(texts(&t).contains("против СЛ"), "{}", texts(&t));
}

#[test]
fn mage_armor_needs_no_armor_and_counts_the_shield() {
    let c = mage(&["mage-armor"]);
    // Попал ли волк, если КЗ мага — `ac`: проверяется каждый бросок.
    let bites = |c: &Cast, ac: i32| {
        for _ in 0..60 {
            {
                let mut w = c.0.lock();
                let mut hero = w.characters.hero(0);
                hero.sheet.hp = Default::default();
                hero.derived.hp = hero.derived.hp_max;
                w.characters[0] = hero.to_record().unwrap();
                let (s, i) = w.find_token("caster").unwrap();
                let t = &mut w.scenes[s].tokens[i];
                t.conditions.clear();
                t.effects.retain(|e| e.condition == "mage-armor");
            }
            allowed(
                &c.0,
                MASTER_ID,
                Dnd5eMsg::Battle {
                    action: Box::new(BattleAction::Attack {
                        source: "wolf".into(),
                        target: "caster".into(),
                        attack: AttackChoice::Monster("Укус".into()),
                    }),
                },
            );
            let s = last_strike(&c.0).unwrap();
            // Волк бьёт с +4: 24 — натуральная 20, 5 — натуральная 1.
            if (6..24).contains(&s.roll.total) {
                assert_eq!(s.hit, s.roll.total >= ac, "КЗ {ac}: {s:?}");
            }
        }
    };
    let mut wolf = draft("wolf", None, false);
    wolf.stat = Some("wolf".into());
    (wolf.col, wolf.row) = (6, 5);
    put(&c.0, &c.2, "wolf", wolf);
    armed(&c, &["shield"]);
    put_effect(&c.0, "caster", "mage-armor", None);
    // 13 + Ловкость 0 + щит.
    bites(&c, 15);
    armed(&c, &["plate-armor"]);
    // Латы вытесняют «Доспехи мага».
    bites(&c, 18);
}

#[test]
fn true_strike_uses_the_spell_ability_and_adds_radiance() {
    let c = mage(&[]);
    {
        let mut w = c.0.lock();
        let mut hero = w.characters.hero(0);
        hero.sheet.cantrips = vec!["true-strike".into()];
        w.characters[0] = hero.to_record().unwrap();
    }
    armed(&c, &["dagger"]);
    foe(&c.0, &c.2, "foe", 6, 5);
    fight(&c.0, &c.2);
    let action = |variant: &str| Dnd5eMsg::UseAction {
        hero: "mage".into(),
        action: "spell:true-strike".into(),
        target: Some("foe".into()),
        placement: None,
        cell: None,
        choice: Some(format!("0|{variant}")),
    };
    allowed(&c.0, &c.3, action("0:radiant"));
    let strike = last_strike(&c.0).unwrap();
    // Кинжалом мага 5 уровня: Харизма +4, владение +3.
    assert!(
        strike.roll.formula.ends_with("+7"),
        "{}",
        strike.roll.formula
    );
    let w = c.0.lock();
    let left = w.combat.as_ref().unwrap().budgets["caster"]
        .iter()
        .find(|r| r.id == "action")
        .unwrap()
        .left;
    assert_eq!(left, 0, "«Меткий удар» — действие «Магия»");
}

#[test]
fn shillelagh_turns_a_staff_into_a_force_weapon() {
    let c = mage(&["shillelagh"]);
    {
        let mut w = c.0.lock();
        let mut hero = w.characters.hero(0);
        hero.sheet.cantrips = vec!["shillelagh".into()];
        w.characters[0] = hero.to_record().unwrap();
    }
    armed(&c, &["quarterstaff"]);
    foe(&c.0, &c.2, "foe", 6, 5);
    fight(&c.0, &c.2);
    let mut seen_hit = false;
    for _ in 0..40 {
        c.0.act(MASTER_ID, ClientMsg::NextTurn);
        super::automation_tests::give_turn(&c.0, "caster");
        // Действует минуту: через 10 раундов — снова бонусным действием.
        if !has(&c.0, "caster", "shillelagh:force") {
            cast(&c.0, &c.3, "shillelagh", &["caster"], Some("force"), 0);
        }
        allowed(
            &c.0,
            &c.3,
            Dnd5eMsg::Battle {
                action: Box::new(BattleAction::Attack {
                    source: "caster".into(),
                    target: "foe".into(),
                    attack: AttackChoice::Weapon(0),
                }),
            },
        );
        let s = last_strike(&c.0).unwrap();
        assert!(s.roll.formula.ends_with("+7"), "{}", s.roll.formula);
        if s.hit && !s.critical {
            // 1к10 + 4.
            assert!((5..=14).contains(&s.damage.unwrap()), "{s:?}");
            seen_hit = true;
        }
    }
    assert!(seen_hit);
}

#[test]
fn dispel_magic_ends_weak_spells_at_once() {
    let (t, _d, scene, player) = mage(&["dispel-magic", "bless"]);
    foe(&t, &scene, "foe", 6, 5);
    put_effect(&t, "foe", "bless", None);
    put_effect(&t, "foe", "prone", None);
    cast(&t, &player, "dispel-magic", &["foe"], None, 3);
    assert!(!has(&t, "foe", "bless"));
    assert!(has(&t, "foe", "prone"), "состояние без заклинания остаётся");
}

#[test]
fn dispelling_the_last_target_frees_the_concentration() {
    let (t, _d, scene, player) = mage(&["dispel-magic", "bless"]);
    foe(&t, &scene, "one", 6, 5);
    foe(&t, &scene, "two", 6, 6);
    cast(&t, &player, "bless", &["one", "two"], None, 1);
    let holds = || t.lock().token("caster").unwrap().concentration.is_some();
    assert!(holds());
    cast(&t, &player, "dispel-magic", &["one"], None, 3);
    assert!(has(&t, "two", "bless"));
    assert!(holds(), "ещё держится на второй цели");
    cast(&t, &player, "dispel-magic", &["two"], None, 3);
    assert!(!has(&t, "two", "bless"));
    assert!(!holds());
}

#[test]
fn remove_curse_lifts_hex() {
    let (t, _d, scene, player) = mage(&["remove-curse"]);
    ally(&t, &scene, &player, "friend");
    put_effect(&t, "friend", "hex", Some("caster"));
    put_effect(&t, "friend", "bless", None);
    cast(&t, &player, "remove-curse", &["friend"], None, 3);
    assert_eq!(effects(&t, "friend"), ["bless"]);
}

#[test]
fn a_charm_ends_with_damage() {
    let (t, _d, scene, player) = mage(&["suggestion"]);
    foe(&t, &scene, "foe", 6, 5);
    cast(&t, &player, "suggestion", &["foe"], None, 2);
    assert!(has(&t, "foe", "charmed"));
    hurt(&t, "foe", 1);
    assert!(!has(&t, "foe", "charmed"));
}

#[test]
fn damage_gives_a_new_save_against_laughter() {
    let (t, _d, scene, player) = mage(&["hideous-laughter"]);
    foe(&t, &scene, "foe", 6, 5);
    cast(&t, &player, "hideous-laughter", &["foe"], None, 1);
    assert!(has(&t, "foe", "incapacitated") || has(&t, "foe", "prone"));
    hurt(&t, "foe", 1);
    // СЛ 40: спасбросок сделан и провален, смех держится.
    assert!(texts(&t).contains("после урона"), "{}", texts(&t));
    assert!(has(&t, "foe", "incapacitated") || has(&t, "foe", "prone"));
}

#[test]
fn a_smite_needs_a_hit_and_burns_every_turn() {
    let (t, _d, scene, player) = mage(&["searing-smite"]);
    foe(&t, &scene, "foe", 6, 5);
    fight(&t, &scene);
    let mut rx = t.subscribe();
    t.act(&player, targets_msg("searing-smite", &["foe"], None, 1));
    assert!(denied(&seen(&mut rx, &player)), "без попадания кары нет");
    for _ in 0..60 {
        t.act(MASTER_ID, ClientMsg::NextTurn);
        super::automation_tests::give_turn(&t, "caster");
        allowed(
            &t,
            &player,
            Dnd5eMsg::Battle {
                action: Box::new(BattleAction::Attack {
                    source: "caster".into(),
                    target: "foe".into(),
                    attack: AttackChoice::Weapon(0),
                }),
            },
        );
        if last_strike(&t).unwrap().hit {
            break;
        }
    }
    let before = hp(&t, "foe").current;
    cast(&t, &player, "searing-smite", &["foe"], None, 1);
    let burnt = hp(&t, "foe").current;
    assert!(burnt < before);
    t.act(MASTER_ID, ClientMsg::NextTurn);
    assert!(hp(&t, "foe").current < burnt, "урон в начале хода цели");
    assert!(texts(&t).contains("Палящая кара") || texts(&t).contains("кара"));
}

#[test]
fn a_globe_stops_weak_spells_from_outside() {
    let (t, _d, scene, player) = mage(&["hold-monster", "bane"]);
    foe(&t, &scene, "foe", 6, 5);
    put_effect(&t, "foe", "globe-of-invulnerability", Some("foe"));
    cast(&t, &player, "bane", &["foe"], None, 1);
    assert!(!has(&t, "foe", "bane"));
    assert!(texts(&t).contains("неуязвимости"), "{}", texts(&t));
}

#[test]
fn a_resilient_sphere_lets_no_attack_through() {
    let (t, _d, scene, player) = mage(&["resilient-sphere"]);
    foe(&t, &scene, "foe", 6, 5);
    cast(&t, &player, "resilient-sphere", &["foe"], None, 4);
    assert!(has(&t, "foe", "sealed"));
    let mut rx = t.subscribe();
    t.act(
        &player,
        Dnd5eMsg::Battle {
            action: Box::new(BattleAction::Attack {
                source: "caster".into(),
                target: "foe".into(),
                attack: AttackChoice::Weapon(0),
            }),
        },
    );
    assert!(denied(&seen(&mut rx, &player)));
}

#[test]
fn warding_bond_hurts_the_caster_once_even_when_mutual() {
    let (t, _d, scene, player) = mage(&["warding-bond"]);
    ally(&t, &scene, &player, "friend");
    foe(&t, &scene, "other", 7, 7);
    put_effect(&t, "friend", "warding-bond", Some("other"));
    put_effect(&t, "other", "warding-bond", Some("friend"));
    hurt(&t, "friend", 10);
    assert_eq!(hp(&t, "friend").current, 90);
    assert_eq!(hp(&t, "other").current, 190);
}

#[test]
fn levitate_lifts_and_lowers_softly() {
    let (t, _d, scene, player) = mage(&["levitate"]);
    foe(&t, &scene, "foe", 6, 5);
    cast(&t, &player, "levitate", &["foe"], None, 2);
    {
        let w = t.lock();
        let foe = w.token("foe").unwrap();
        assert!(foe.flying);
        assert_eq!(foe.elevation, 20);
    }
    allowed(
        &t,
        &player,
        Dnd5eMsg::Battle {
            action: Box::new(BattleAction::EndConcentration {
                token: "caster".into(),
            }),
        },
    );
    let w = t.lock();
    let foe = w.token("foe").unwrap();
    assert!(!foe.flying);
    assert_eq!(foe.elevation, 0);
    assert_eq!(foe.resources["hp"].current, 200, "опускается без урона");
}

#[test]
fn flesh_turns_to_stone_after_three_failures() {
    let (t, _d, scene, player) = mage(&["flesh-to-stone"]);
    foe(&t, &scene, "foe", 6, 5);
    fight(&t, &scene);
    cast(&t, &player, "flesh-to-stone", &["foe"], None, 6);
    assert!(has(&t, "foe", "restrained"));
    for n in 0..3 {
        assert!(!has(&t, "foe", "petrified"), "рано: {n}");
        t.act(MASTER_ID, ClientMsg::NextTurn);
        t.act(MASTER_ID, ClientMsg::NextTurn);
    }
    assert!(has(&t, "foe", "petrified"), "{}", texts(&t));
}

#[test]
fn confusion_decides_the_turn_by_a_die() {
    let (t, _d, scene, player) = mage(&[]);
    let _ = player;
    foe(&t, &scene, "foe", 6, 5);
    fight(&t, &scene);
    put_effect(&t, "foe", "confused", Some("caster"));
    t.act(MASTER_ID, ClientMsg::NextTurn);
    assert!(texts(&t).contains("1к10"), "{}", texts(&t));
}

#[test]
fn goodberries_land_in_the_bag_and_heal_one() {
    let (t, _d, _scene, player) = mage(&["goodberry"]);
    allowed(
        &t,
        &player,
        Dnd5eMsg::UseAction {
            hero: "mage".into(),
            action: "spell:goodberry".into(),
            target: None,
            placement: None,
            cell: None,
            choice: Some("1".into()),
        },
    );
    let hero = t.lock().characters.hero(0);
    let bag = &hero.sheet.inventory;
    let berries = bag.iter().find(|i| i.name == "Чудо-ягоды").unwrap();
    assert_eq!(berries.qty, 10);
    let action = hero
        .derived
        .actions
        .iter()
        .find(|a| a.id == format!("item:{}", berries.id))
        .unwrap();
    assert_eq!(action.cost, "bonus");
}

#[test]
fn resistance_softens_only_the_chosen_damage() {
    let (t, _d, scene, _player) = mage(&[]);
    foe(&t, &scene, "foe", 6, 5);
    let mut token = draft("wolf", None, false);
    token.stat = Some("wolf".into());
    (token.col, token.row) = (7, 5);
    put(&t, &scene, "wolf", token);
    // Укус волка: 1к6 + 2, колющий; «Сопротивление» снимает ещё 1к4.
    let bites = || {
        let mut damage = Vec::new();
        for _ in 0..60 {
            t.lock().combat = None;
            t.act(
                MASTER_ID,
                ClientMsg::ChangeHp {
                    id: "foe".into(),
                    change: HpChange::Heal(200),
                },
            );
            allowed(
                &t,
                MASTER_ID,
                Dnd5eMsg::Battle {
                    action: Box::new(BattleAction::Attack {
                        source: "wolf".into(),
                        target: "foe".into(),
                        attack: AttackChoice::Monster("Укус".into()),
                    }),
                },
            );
            let s = last_strike(&t).unwrap();
            if s.hit && !s.critical {
                damage.push(s.damage.unwrap());
            }
        }
        damage
    };
    put_effect(&t, "foe", "resistance:огн", None);
    assert!(bites().iter().all(|n| (3..=8).contains(n)));
    put_effect(&t, "foe", "resistance:колющ", None);
    let soft = bites();
    assert!(soft.iter().all(|n| *n <= 7), "{soft:?}");
    assert!(soft.iter().any(|n| *n < 3), "{soft:?}");
}
