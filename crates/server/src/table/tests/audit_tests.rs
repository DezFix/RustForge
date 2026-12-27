//! Аудит правил 2024 и проверка кода: сроки эффектов, состояния, броски
//! к20, атаки и заклинания существ.

use super::automation_tests::{allowed, foe, give_turn, mage, put};
use super::*;
use rustforge_dnd5e::actions::{AttackChoice, BattleAction};
use rustforge_protocol::combat::{HpChange, StrikeOutcome, TimedEffect, TokenHp};

/// Существо бестиария с 200 хитами.
fn creature(t: &Table, scene: &str, id: &str, stat: &str, col: i32, row: i32) {
    let mut token = draft(id, None, false);
    token.stat = Some(stat.into());
    (token.col, token.row) = (col, row);
    token.resources.insert(
        "hp".into(),
        TokenHp {
            current: 200,
            max: 200,
            temp: 0,
        },
    );
    put(t, scene, id, token);
}

/// Бой с заданным порядком; ходит первый.
fn fight(t: &Table, scene: &str, order: &[&str]) {
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.into(),
            group: false,
            surprised: Vec::new(),
        },
    );
    let mut w = t.lock();
    let combat = w.combat.as_mut().unwrap();
    combat
        .order
        .sort_by_key(|x| order.iter().position(|id| *id == x.token));
    combat.turn = 0;
    assert_eq!(combat.order.len(), order.len());
}

fn next(t: &Table) {
    allowed(t, MASTER_ID, ClientMsg::NextTurn);
}

fn mark(t: &Table, id: &str, condition: &str, source: Option<&str>, until_round: u32) {
    let mut w = t.lock();
    let (si, ti) = w.find_token(id).unwrap();
    w.scenes[si].tokens[ti].effects.push(TimedEffect {
        condition: condition.into(),
        source: source.map(Into::into),
        until_round,
        drops_temp_hp: false,
        // Как их ставит оружие: метка — не заклинание.
        spell: match condition {
            "mastery-vex" => Some("turn:source-end".into()),
            c if c.starts_with("mastery") => Some("mastery".into()),
            _ => None,
        },
        circle: 0,
    });
}

fn state(t: &Table, id: &str, condition: &str) {
    let mut w = t.lock();
    let (si, ti) = w.find_token(id).unwrap();
    w.scenes[si].tokens[ti].conditions.push(condition.into());
}

fn has(t: &Table, id: &str, condition: &str) -> bool {
    let w = t.lock();
    let token = w.token(id).unwrap();
    token.conditions.iter().any(|c| c == condition)
        || token.effects.iter().any(|e| e.condition == condition)
}

fn hp(t: &Table, id: &str) -> TokenHp {
    t.lock().token(id).unwrap().resources["hp"]
}

fn battle(action: BattleAction) -> Dnd5eMsg {
    Dnd5eMsg::Battle {
        action: Box::new(action),
    }
}

fn standard(token: &str, what: &str) -> Dnd5eMsg {
    battle(BattleAction::Standard {
        token: token.into(),
        what: what.into(),
    })
}

fn attack(source: &str, target: &str, name: &str) -> Dnd5eMsg {
    battle(BattleAction::Attack {
        source: source.into(),
        target: target.into(),
        attack: AttackChoice::Monster(name.into()),
    })
}

fn last_strike(t: &Table) -> StrikeOutcome {
    let w = t.lock();
    w.chat
        .iter()
        .rev()
        .find_map(|e| match &e.body {
            ChatBody::Strike { outcome } => Some((**outcome).clone()),
            _ => None,
        })
        .expect("была атака")
}

fn strike(t: &Table, source: &str, target: &str, name: &str) -> String {
    allowed(t, MASTER_ID, attack(source, target, name));
    last_strike(t).roll.formula
}

fn last_text(t: &Table) -> String {
    let w = t.lock();
    w.chat
        .iter()
        .rev()
        .find_map(|e| match &e.body {
            ChatBody::Text { text } => Some(text.clone()),
            _ => None,
        })
        .expect("есть запись")
}

fn on_targets(spell: &str, targets: &[&str], circle: Option<u8>) -> Dnd5eMsg {
    Dnd5eMsg::CastTargets {
        center: None,
        hero: "mage".into(),
        spell: spell.into(),
        targets: targets.iter().map(|x| (*x).into()).collect(),
        circle,
        variant: None,
    }
}

// Сроки эффектов ----------------------------------------------------------

#[test]
fn dodge_lasts_until_the_start_of_own_next_turn() {
    let (t, _dir, scene, player) = mage(&[]);
    foe(&t, &scene, "foe", 9, 5);
    fight(&t, &scene, &["foe", "caster"]);
    next(&t);
    allowed(&t, &player, standard("caster", "dodge"));
    next(&t);
    assert_eq!(t.lock().combat.as_ref().unwrap().round, 2);
    assert!(has(&t, "caster", "dodging"), "враг ходит раньше уклониста");
    next(&t);
    assert!(!has(&t, "caster", "dodging"));
}

/// «Ослабление» и «Замедление» — до начала следующего хода атакующего.
#[test]
fn one_round_marks_end_on_the_turn_of_their_source() {
    let (t, _dir, scene, _player) = mage(&[]);
    foe(&t, &scene, "foe", 9, 5);
    fight(&t, &scene, &["foe", "caster"]);
    next(&t);
    mark(&t, "foe", "mastery-sap", Some("caster"), 2);
    next(&t);
    assert!(has(&t, "foe", "mastery-sap"), "ход цели ещё с помехой");
    next(&t);
    assert!(!has(&t, "foe", "mastery-sap"));
}

/// «Изматывание» — до конца следующего хода атакующего, кто бы ни ходил первым.
#[test]
fn vex_helps_the_next_turn_of_the_attacker() {
    for order in [["foe", "caster"], ["caster", "foe"]] {
        let (t, _dir, scene, _player) = mage(&[]);
        foe(&t, &scene, "foe", 9, 5);
        fight(&t, &scene, &order);
        if order[0] == "foe" {
            next(&t);
        }
        mark(&t, "foe", "mastery-vex", Some("caster"), 2);
        next(&t);
        assert!(has(&t, "foe", "mastery-vex"), "{order:?}: ход цели");
        next(&t);
        assert!(has(&t, "foe", "mastery-vex"), "{order:?}: ход атакующего");
        next(&t);
        assert!(!has(&t, "foe", "mastery-vex"), "{order:?}: ход прошёл");
    }
}

/// «До конца своего следующего хода»: наложенное в ход цели переживает этот
/// ход и кончается со следующим.
#[test]
fn until_the_end_of_own_next_turn() {
    let (t, _dir, scene, _player) = mage(&[]);
    foe(&t, &scene, "foe", 9, 5);
    fight(&t, &scene, &["foe", "caster"]);
    let put = |until_round: u32| {
        let mut w = t.lock();
        let (si, ti) = w.find_token("foe").unwrap();
        w.scenes[si].tokens[ti].effects = vec![TimedEffect {
            condition: "poisoned".into(),
            source: Some("caster".into()),
            until_round,
            drops_temp_hp: false,
            spell: Some("turn:own-end".into()),
            circle: 0,
        }];
    };
    // Ход цели, раунд 1: держится весь раунд 2 до конца её хода.
    put(4);
    next(&t);
    assert!(has(&t, "foe", "poisoned"), "наложено в этот же ход");
    next(&t);
    assert!(has(&t, "foe", "poisoned"), "следующий ход идёт");
    next(&t);
    assert!(!has(&t, "foe", "poisoned"), "следующий ход прошёл");
    // Наложено в чужой ход раунда 2: следующий ход цели — в раунде 3.
    put(4);
    next(&t);
    assert!(has(&t, "foe", "poisoned"));
    next(&t);
    assert!(!has(&t, "foe", "poisoned"));
}

/// Источник пал или вышел из боя: эффект кончается с раундом, а не висит вечно.
#[test]
fn a_mark_does_not_outlive_a_fallen_source() {
    let (t, _dir, scene, _player) = mage(&[]);
    foe(&t, &scene, "foe", 9, 5);
    foe(&t, &scene, "ally", 1, 1);
    fight(&t, &scene, &["foe", "ally", "caster"]);
    mark(&t, "foe", "mastery-sap", Some("ally"), 2);
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: "ally".into(),
            change: HpChange::Damage(200),
        },
    );
    give_turn(&t, "caster");
    next(&t);
    assert!(!has(&t, "foe", "mastery-sap"));
}

/// Метки мастерства — не заклинание: сбитая концентрация их не снимает.
#[test]
fn losing_concentration_keeps_weapon_marks() {
    use rustforge_dnd5e::rules;
    use rustforge_protocol::combat::Concentration;
    let (t, _dir, scene, player) = mage(&[]);
    foe(&t, &scene, "foe", 9, 5);
    fight(&t, &scene, &["caster", "foe"]);
    mark(&t, "foe", "mastery-sap", Some("caster"), 2);
    {
        let mut w = t.lock();
        let (si, ti) = w.find_token("caster").unwrap();
        w.scenes[si].tokens[ti].concentration = Some(Concentration {
            area: None,
            traits: Default::default(),
            spell: rules::spell("bless").unwrap().name.clone(),
            until_round: 10,
            level: 1,
        });
    }
    allowed(
        &t,
        &player,
        battle(BattleAction::EndConcentration {
            token: "caster".into(),
        }),
    );
    assert!(t.lock().token("caster").unwrap().concentration.is_none());
    assert!(has(&t, "foe", "mastery-sap"));
}

// Проверки характеристик --------------------------------------------------

#[test]
fn creature_checks_use_skills_of_its_stat_block() {
    let (t, _dir, scene, _player) = mage(&[]);
    // Скрытность гоблина-воина +6.
    creature(&t, &scene, "goblin", "goblin-warrior", 1, 1);
    for _ in 0..40 {
        allowed(&t, MASTER_ID, standard("goblin", "hide"));
        let text = last_text(&t);
        let total: i32 = text
            .split(": ")
            .nth(1)
            .and_then(|x| x.split_whitespace().next())
            .and_then(|x| x.parse().ok())
            .unwrap_or_else(|| panic!("{text}"));
        assert!((7..=26).contains(&total), "{text}");
    }
}

/// «Благословение» — к атакам и спасброскам; отравление и испуг — помеха.
#[test]
fn bless_does_not_help_checks_and_poison_hinders_them() {
    let (t, _dir, scene, _player) = mage(&[]);
    creature(&t, &scene, "goblin", "goblin-warrior", 1, 1);
    mark(&t, "goblin", "bless", None, 100);
    for _ in 0..80 {
        allowed(&t, MASTER_ID, standard("goblin", "hide"));
        let text = last_text(&t);
        let total: i32 = text
            .split(": ")
            .nth(1)
            .and_then(|x| x.split_whitespace().next())
            .and_then(|x| x.parse().ok())
            .unwrap_or_else(|| panic!("{text}"));
        assert!(total <= 26, "{text}");
        assert!(!text.contains("помех"), "{text}");
    }
    state(&t, "goblin", "poisoned");
    allowed(&t, MASTER_ID, standard("goblin", "hide"));
    assert!(last_text(&t).contains("с помехой"), "{}", last_text(&t));
}

// Инициатива --------------------------------------------------------------

fn initiative(t: &Table, id: &str) -> String {
    let w = t.lock();
    let token = w.token(id).unwrap().clone();
    w.system.initiative_formula(&w, &token)
}

#[test]
fn initiative_counts_conditions() {
    let (t, _dir, scene, _player) = mage(&[]);
    for (condition, dice) in [
        ("", "1d20"),
        ("incapacitated", "2d20kl1"),
        ("stunned", "2d20kl1"),
        ("poisoned", "2d20kl1"),
        ("invisible", "2d20kh1"),
    ] {
        let id = format!("foe-{condition}");
        foe(&t, &scene, &id, 1, 1);
        if !condition.is_empty() {
            state(&t, &id, condition);
        }
        assert_eq!(
            initiative(&t, &id),
            format!("{dice}{}", if condition.is_empty() { "+0" } else { "+0+0" }),
            "{condition}"
        );
    }
    foe(&t, &scene, "tired", 2, 2);
    state(&t, "tired", "exhaustion");
    assert_eq!(initiative(&t, "tired"), "1d20+0-2");
}

#[test]
fn creature_initiative_comes_from_the_stat_block() {
    let (t, _dir, scene, _player) = mage(&[]);
    for (stat, bonus) in [("lich", 17), ("aboleth", 7), ("balor", 14), ("wolf", 2)] {
        creature(&t, &scene, stat, stat, 1, 1);
        assert_eq!(initiative(&t, stat), format!("1d20+{bonus}"), "{stat}");
    }
}

// Состояния ---------------------------------------------------------------

/// 2024: «Ошеломлённый» не обнуляет скорость.
#[test]
fn stunned_keeps_its_speed() {
    let (t, _dir, scene, _player) = mage(&[]);
    foe(&t, &scene, "foe", 9, 5);
    let speed = |t: &Table| {
        let w = t.lock();
        w.system.speed(&w, w.token("foe").unwrap())
    };
    state(&t, "foe", "stunned");
    assert_eq!(speed(&t), 30);
    state(&t, "foe", "paralyzed");
    assert_eq!(speed(&t), 0);
}

#[test]
fn grappled_creature_hits_others_with_disadvantage() {
    let (t, _dir, scene, _player) = mage(&[]);
    creature(&t, &scene, "wolf", "wolf", 6, 5);
    foe(&t, &scene, "holder", 7, 5);
    foe(&t, &scene, "other", 6, 6);
    mark(&t, "wolf", "grappled", Some("holder"), 100);
    assert!(strike(&t, "wolf", "holder", "Укус").starts_with("1d20"));
    assert!(strike(&t, "wolf", "other", "Укус").starts_with("2d20kl1"));
}

#[test]
fn condition_immunity_stops_recipe_and_area_spells() {
    let (t, _dir, scene, player) = mage(&["charm-monster", "hypnotic-pattern"]);
    creature(&t, &scene, "golem", "iron-golem", 7, 5);
    foe(&t, &scene, "plain", 6, 6);
    allowed(
        &t,
        &player,
        on_targets("charm-monster", &["golem"], Some(4)),
    );
    assert!(!has(&t, "golem", "charmed"));
    assert!(last_text(&t).contains("иммунитет"), "{}", last_text(&t));
    allowed(
        &t,
        &player,
        on_targets("charm-monster", &["plain"], Some(4)),
    );
    assert!(has(&t, "plain", "charmed"));
}

// Атаки -------------------------------------------------------------------

/// Мишень стороны игроков с запасом хитов: случайный герой упал бы от
/// первого же выстрела, а лежащего бьют по другим правилам.
fn target(t: &Table, scene: &str, player: &str) {
    let mut token = draft("target", Some(player), false);
    (token.col, token.row) = (5, 10);
    token.resources.insert(
        "hp".into(),
        TokenHp {
            current: 900,
            max: 900,
            temp: 0,
        },
    );
    put(t, scene, "target", token);
}

#[test]
fn any_seeing_enemy_nearby_hinders_a_ranged_attack() {
    let (t, _dir, scene, player) = mage(&[]);
    target(&t, &scene, &player);
    creature(&t, &scene, "archer", "scout", 9, 10);
    let shot = |t: &Table| strike(t, "archer", "target", "Длинный лук");
    assert!(shot(&t).starts_with("1d20"));
    // Свой рядом не мешает.
    foe(&t, &scene, "friend", 9, 9);
    assert!(shot(&t).starts_with("1d20"));
    let mut ally = draft("ally", Some(&player), false);
    (ally.col, ally.row) = (9, 11);
    put(&t, &scene, "ally", ally);
    assert!(shot(&t).starts_with("2d20kl1"));
    // Недееспособный или ослеплённый враг не мешает.
    state(&t, "ally", "blinded");
    assert!(shot(&t).starts_with("1d20"));
}

#[test]
fn melee_or_ranged_attack_picks_the_kind_by_distance() {
    let (t, _dir, scene, player) = mage(&[]);
    target(&t, &scene, &player);
    creature(&t, &scene, "ogre", "ogre", 6, 10);
    // Вплотную — рукопашная: помехи нет.
    assert!(strike(&t, "ogre", "target", "Метательное копьё").starts_with("1d20"));
    creature(&t, &scene, "far", "ogre", 11, 10);
    // 30 фт — дистанция броска, помехи нет.
    let far = strike(&t, "far", "target", "Метательное копьё");
    assert!(far.starts_with("1d20"), "{far}");
    creature(&t, &scene, "farther", "ogre", 13, 13);
    assert!(strike(&t, "farther", "target", "Метательное копьё").starts_with("2d20kl1"));
}

/// Вернуть герою действие, не прокручивая ходы.
fn give_action(t: &Table) {
    if t.lock().combat.is_some() {
        give_turn(t, "mummy");
        give_turn(t, "caster");
    }
}

#[test]
fn vulnerability_doubles_damage() {
    let (t, _dir, scene, player) = mage(&["sacred-flame", "fire-bolt"]);
    creature(&t, &scene, "mummy", "mummy", 8, 5);
    // 40 к попаданию: каждый снаряд попадает, урон огнём чётный.
    for _ in 0..12 {
        let before = hp(&t, "mummy").current;
        give_action(&t);
        allowed(
            &t,
            &player,
            battle(BattleAction::Attack {
                source: "caster".into(),
                target: "mummy".into(),
                attack: AttackChoice::Spell("fire-bolt".into()),
            }),
        );
        let lost = before - hp(&t, "mummy").current;
        assert_eq!(lost % 2, 0, "урон {lost}");
    }
    assert!(hp(&t, "mummy").current < 200);
}

// Рецепты -----------------------------------------------------------------

#[test]
fn recipe_attack_follows_attack_rules() {
    let (t, _dir, scene, player) = mage(&["sorcerous-burst"]);
    foe(&t, &scene, "foe", 9, 5);
    let cast = || on_targets("sorcerous-burst", &["foe"], None);
    allowed(&t, &player, cast());
    assert!(!last_text(&t).contains("преимуществ"), "{}", last_text(&t));
    state(&t, "foe", "restrained");
    allowed(&t, &player, cast());
    assert!(
        last_text(&t).contains("с преимуществом"),
        "{}",
        last_text(&t)
    );
    state(&t, "caster", "poisoned");
    state(&t, "foe", "paralyzed");
    allowed(&t, &player, cast());
    assert!(!last_text(&t).contains("преимуществ"), "{}", last_text(&t));
}

#[test]
fn temporary_hit_points_do_not_stack_or_shrink() {
    let (t, _dir, scene, player) = mage(&["aid"]);
    foe(&t, &scene, "friend", 6, 5);
    let give = |temp: u16| {
        let mut w = t.lock();
        let (si, ti) = w.find_token("friend").unwrap();
        w.scenes[si].tokens[ti]
            .resources
            .get_mut("hp")
            .unwrap()
            .temp = temp;
    };
    give(40);
    allowed(&t, &player, on_targets("aid", &["friend"], Some(2)));
    assert_eq!(hp(&t, "friend").temp, 40);
}

// Отмена ------------------------------------------------------------------

/// «Отменить» возвращает то, что сделало действие, и не трогает токены,
/// которые мастер поставил или убрал после него.
#[test]
fn undo_keeps_tokens_added_after_the_action() {
    let (t, _dir, scene, _player) = mage(&[]);
    foe(&t, &scene, "foe", 9, 5);
    foe(&t, &scene, "gone", 9, 9);
    fight(&t, &scene, &["caster", "foe", "gone"]);
    t.act(
        MASTER_ID,
        ClientMsg::ChangeHp {
            id: "foe".into(),
            change: HpChange::Damage(50),
        },
    );
    foe(&t, &scene, "late", 1, 1);
    t.act(MASTER_ID, ClientMsg::DeleteToken { id: "gone".into() });
    allowed(&t, MASTER_ID, ClientMsg::UndoCombat);
    assert_eq!(hp(&t, "foe").current, 200);
    assert!(t.lock().token("late").is_some(), "новый токен остался");
    assert!(t.lock().token("gone").is_none(), "убранный не вернулся");
}

/// Запись об отмене не называет игрокам существо, которого они не видят.
#[test]
fn undoing_a_hidden_token_is_told_to_the_master_only() {
    let (t, _dir, scene, player) = mage(&[]);
    for (id, name, hidden, row) in [
        ("goblin", "Гоблин", false, 5),
        ("vampire", "Вампир", true, 9),
    ] {
        let mut token = draft(name, None, hidden);
        (token.col, token.row) = (9, row);
        put(&t, &scene, id, token);
    }
    let start = ClientMsg::StartCombat {
        scene_id: scene,
        group: false,
        surprised: Vec::new(),
    };
    allowed(&t, MASTER_ID, start);
    let undone = |id: &str, name: &str| {
        give_turn(&t, id);
        let step = ClientMsg::MoveToken {
            id: id.into(),
            col: 8,
            row: 8,
        };
        allowed(&t, MASTER_ID, step);
        let mut rx = t.subscribe();
        allowed(&t, MASTER_ID, ClientMsg::UndoCombat);
        let heard = serde_json::to_string(&seen(&mut rx, &player)).unwrap();
        (
            last_text(&t).contains(name),
            heard.contains("Мастер отменил"),
        )
    };
    assert_eq!(undone("vampire", "Вампир"), (true, false));
    assert_eq!(undone("goblin", "Гоблин"), (true, true));
}
