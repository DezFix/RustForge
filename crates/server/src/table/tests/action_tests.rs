//! Действия боя 2024: истощение по уровням, захват и толчок, внезапность,
//! «Помощь», «Засада» и «Подготовка».

use super::automation_tests::{allowed, foe, give_turn, put};
use super::turn_tests::{Fight, armed, hero};
use super::*;
use rustforge_dnd5e::actions::BattleAction;

fn token(f: &Fight, id: &str) -> rustforge_protocol::Token {
    f.t.lock().token(id).unwrap().clone()
}

fn mark(f: &Fight, id: &str, condition: &str) {
    f.t.act(
        MASTER_ID,
        ClientMsg::SetCondition {
            id: id.into(),
            condition: condition.into(),
            on: true,
        },
    );
}

fn battle(action: BattleAction) -> Dnd5eMsg {
    Dnd5eMsg::Battle {
        action: Box::new(action),
    }
}

fn no(f: &Fight, who: &str, msg: impl Into<ClientMsg>) -> String {
    let mut rx = f.t.subscribe();
    f.t.act(who, msg);
    seen(&mut rx, who)
        .iter()
        .find_map(|m| match m {
            ServerMsg::Denied { reason } => Some(reason.clone()),
            _ => None,
        })
        .expect("сервер должен отказать")
}

/// Последние тексты летописи, свежие первыми.
fn texts(f: &Fight) -> Vec<String> {
    f.t.lock()
        .chat
        .iter()
        .rev()
        .filter_map(|e| match &e.body {
            ChatBody::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

// Истощение ---------------------------------------------------------------

fn tire(f: &Fight, id: &str, level: u8) {
    allowed(
        &f.t,
        MASTER_ID,
        battle(BattleAction::Exhaustion {
            token: id.into(),
            level,
        }),
    );
}

fn speed(f: &Fight, id: &str) -> u16 {
    let w = f.t.lock();
    w.system.speed(&w, w.token(id).unwrap())
}

fn initiative(f: &Fight, id: &str) -> String {
    let w = f.t.lock();
    w.system.initiative_formula(&w, w.token(id).unwrap())
}

/// Каждый уровень — −2 к броскам к20 и −5 футов скорости.
#[test]
fn exhaustion_levels_stack() {
    let f = hero("fighter", 5, |_| {});
    foe(&f.t, &f.scene, "near", 6, 5);
    tire(&f, "near", 3);
    assert!(token(&f, "near").conditions.contains(&"exhaustion".into()));
    assert_eq!(speed(&f, "near"), 15);
    assert_eq!(initiative(&f, "near"), "1d20+0-6");
    tire(&f, "near", 0);
    assert!(token(&f, "near").conditions.is_empty());
    assert_eq!(speed(&f, "near"), 30);
}

/// Отметка из старого мира и щелчок в палитре — первый уровень; снятая и
/// поставленная заново прежний уровень не помнит.
#[test]
fn a_plain_mark_is_the_first_level() {
    let f = hero("fighter", 5, |_| {});
    foe(&f.t, &f.scene, "near", 6, 5);
    mark(&f, "near", "exhaustion");
    assert_eq!(speed(&f, "near"), 25);
    tire(&f, "near", 4);
    assert_eq!(speed(&f, "near"), 10);
    f.t.act(
        MASTER_ID,
        ClientMsg::SetCondition {
            id: "near".into(),
            condition: "exhaustion".into(),
            on: false,
        },
    );
    mark(&f, "near", "exhaustion");
    assert_eq!(speed(&f, "near"), 25);
}

/// Посреди хода новый уровень сразу отнимает движение.
#[test]
fn exhaustion_cuts_the_movement_left() {
    let f = hero("fighter", 5, |_| {});
    foe(&f.t, &f.scene, "near", 6, 5);
    f.start();
    let before = f.left("movement");
    tire(&f, "caster", 2);
    assert_eq!(f.left("movement"), before - 10);
}

#[test]
fn a_long_rest_removes_one_level() {
    use rustforge_dnd5e::actions::ProgressAction;
    use rustforge_protocol::progress::{RestKind, RestTarget};
    let f = hero("fighter", 5, |_| {});
    let rest = |f: &Fight| {
        allowed(
            &f.t,
            MASTER_ID,
            Dnd5eMsg::Progress {
                action: ProgressAction::Rest {
                    kind_of_rest: RestKind::Long,
                    heroes: vec![RestTarget {
                        hero: "mage".into(),
                        dice: 0,
                        recovery: None,
                        other_dice: Default::default(),
                    }],
                },
            },
        );
    };
    tire(&f, "caster", 2);
    rest(&f);
    assert!(texts(&f)[0].contains("Истощение: 2 → 1"), "{:?}", texts(&f));
    assert_eq!(speed(&f, "caster"), 25);
    let f = hero("fighter", 5, |_| {});
    tire(&f, "caster", 1);
    rest(&f);
    assert!(texts(&f)[0].contains("Истощение снято"), "{:?}", texts(&f));
    assert!(token(&f, "caster").conditions.is_empty());
}

#[test]
fn the_sixth_level_kills() {
    let f = hero("fighter", 5, |_| {});
    foe(&f.t, &f.scene, "near", 6, 5);
    tire(&f, "near", 6);
    let t = token(&f, "near");
    assert_eq!(t.resource("hp").unwrap().current, 0);
    assert_eq!(t.health.as_deref(), Some("Мёртв"));
    tire(&f, "caster", 6);
    assert_eq!(
        f.t.lock().characters.hero(0).sheet.hp.death_failures,
        3,
        "герой мёртв, а не при смерти"
    );
}

#[test]
fn only_the_master_sets_exhaustion() {
    let f = hero("fighter", 5, |_| {});
    let msg = |level| {
        battle(BattleAction::Exhaustion {
            token: "caster".into(),
            level,
        })
    };
    no(&f, &f.player, msg(1));
    no(&f, MASTER_ID, msg(7));
}

// Захват и толчок --------------------------------------------------------

/// Силач: СЛ захвата 8 + 10 + 3 = 21, обычное существо её не берёт.
fn strongman(weapons: &[&str]) -> Fight {
    let f = hero("fighter", 5, |s| {
        s.base = [30, 10, 10, 10, 10, 10];
        s.bonus = [0; 6];
        s.inventory = weapons
            .iter()
            .map(|w| super::turn_tests::item(w, true))
            .collect();
    });
    foe(&f.t, &f.scene, "near", 6, 5);
    f
}

/// Безоружный удар с вариантом: захват, толчок, сбить с ног.
fn unarmed(f: &Fight, target: &str, what: &str) -> Dnd5eMsg {
    chosen(f, &f.find("weapon", "Безоружный удар"), Some(target), what)
}

fn chosen(f: &Fight, action: &str, target: Option<&str>, what: &str) -> Dnd5eMsg {
    let mut msg = f.action(action, target);
    if let Dnd5eMsg::UseAction { choice, .. } = &mut msg {
        *choice = Some(what.into());
    }
    msg
}

fn is(f: &Fight, id: &str, condition: &str) -> bool {
    let t = token(f, id);
    t.conditions.iter().any(|c| c == condition)
        || t.effects.iter().any(|e| e.condition == condition)
}

fn place(f: &Fight, id: &str, col: i32, row: i32) {
    allowed(
        &f.t,
        MASTER_ID,
        ClientMsg::MoveToken {
            id: id.into(),
            col,
            row,
        },
    );
}

/// Бой заново: чужой ход не мешает переставить токен, ресурсы свежие.
fn afresh(f: &Fight, near: i32) {
    f.t.act(MASTER_ID, ClientMsg::EndCombat);
    place(f, "near", near, 5);
    f.start();
}

/// Захват занимает одну атаку из двух, а не всё действие.
#[test]
fn a_grapple_takes_one_attack() {
    let f = strongman(&["longsword"]);
    f.start();
    allowed(&f.t, &f.player, unarmed(&f, "near", "grapple"));
    assert!(is(&f, "near", "grappled"));
    assert_eq!(speed(&f, "near"), 0);
    assert!(texts(&f)[0].contains("против СЛ 21"), "{:?}", texts(&f));
    assert_eq!((f.left("action"), f.left("multiattack")), (0, 1));
    f.ok(&f.find("weapon", "Длинный меч"), Some("near"));
    assert_eq!(f.left("multiattack"), 0);
}

#[test]
fn a_shove_pushes_or_trips() {
    let f = strongman(&[]);
    f.start();
    allowed(&f.t, &f.player, unarmed(&f, "near", "push"));
    assert_eq!(token(&f, "near").col, 7);
    f.refused(&f.find("weapon", "Безоружный удар"), Some("near"));
    afresh(&f, 6);
    allowed(&f.t, &f.player, unarmed(&f, "near", "prone"));
    assert!(is(&f, "near", "prone"));
}

/// Размер цели — не больше чем на один крупнее.
#[test]
fn a_giant_is_too_big_to_grab() {
    let f = strongman(&[]);
    let mut big = draft("big", None, false);
    (big.col, big.row, big.size) = (5, 6, 3);
    put(&f.t, &f.scene, "big", big);
    let mut large = draft("large", None, false);
    (large.col, large.row, large.size) = (3, 4, 2);
    put(&f.t, &f.scene, "large", large);
    let why = no(&f, &f.player, unarmed(&f, "big", "grapple"));
    assert!(why.contains("размер"), "{why}");
    no(&f, &f.player, unarmed(&f, "big", "push"));
    allowed(&f.t, &f.player, unarmed(&f, "large", "grapple"));
    assert!(is(&f, "large", "grappled"));
}

/// Меч и щит заняли обе руки; двуручное оружие можно держать одной, но бить
/// им, держа врага, нельзя.
#[test]
fn a_grapple_needs_a_free_hand() {
    let f = strongman(&["longsword", "shield"]);
    let why = no(&f, &f.player, unarmed(&f, "near", "grapple"));
    assert!(why.contains("рук"), "{why}");
    allowed(&f.t, &f.player, unarmed(&f, "near", "prone"));
    let f = strongman(&["greataxe"]);
    allowed(&f.t, &f.player, unarmed(&f, "near", "grapple"));
    let why = no(
        &f,
        &f.player,
        f.action(&f.find("weapon", "екира"), Some("near")),
    );
    assert!(why.contains("рук"), "{why}");
}

/// Захват кончается, когда держащий его отпускает, теряет сознание или
/// оказывается дальше досягаемости.
#[test]
fn a_grapple_ends() {
    let f = strongman(&[]);
    let grab = |f: &Fight| {
        f.t.act(
            MASTER_ID,
            ClientMsg::SetCondition {
                id: "caster".into(),
                condition: "stunned".into(),
                on: false,
            },
        );
        afresh(f, 6);
        allowed(&f.t, &f.player, unarmed(f, "near", "grapple"));
        assert!(is(f, "near", "grappled"));
    };
    grab(&f);
    f.ok("release:", Some("near"));
    assert!(!is(&f, "near", "grappled"));
    f.refused("release:", Some("near"));
    grab(&f);
    mark(&f, "caster", "stunned");
    assert!(!is(&f, "near", "grappled"), "держащий ошеломлён");
    grab(&f);
    f.t.act(MASTER_ID, ClientMsg::EndCombat);
    assert!(is(&f, "near", "grappled"), "конец боя не разжимает рук");
    place(&f, "caster", 2, 5);
    assert!(!is(&f, "near", "grappled"), "держащий ушёл");
}

/// Высвободиться — действием: лучшее из Атлетики и Акробатики против СЛ.
#[test]
fn escaping_a_grapple_is_a_check() {
    let f = hero("fighter", 5, |_| {});
    let mut d = draft("bandit", None, false);
    d.stat = Some("bandit".into());
    (d.col, d.row) = (6, 5);
    put(&f.t, &f.scene, "bandit", d);
    f.start();
    let mut held = false;
    for _ in 0..60 {
        allowed(
            &f.t,
            MASTER_ID,
            battle(BattleAction::Attack {
                source: "bandit".into(),
                target: "caster".into(),
                attack: rustforge_dnd5e::actions::AttackChoice::Unarmed("grapple".into()),
            }),
        );
        held = is(&f, "caster", "grappled");
        if held {
            break;
        }
    }
    assert!(held, "СЛ 10 за шестьдесят попыток не сработала");
    let (mut free, mut tries) = (false, 0);
    while !free && tries < 60 {
        f.again();
        f.ok("escape:", None);
        // При провале воину предложат «Тактический ум».
        f.pass();
        assert_eq!(f.left("action"), 0);
        let text = texts(&f)
            .into_iter()
            .find(|t| t.contains("против СЛ"))
            .unwrap();
        assert!(text.contains("против СЛ 10"), "{text}");
        free = !is(&f, "caster", "grappled");
        assert_eq!(free, text.contains("вырвался"), "{text}");
        tries += 1;
    }
    assert!(free);
    f.again();
    f.refused("escape:", None);
}

/// Толчок и захват заставляют врага сделать спасбросок — ярость продлевается.
#[test]
fn a_shove_keeps_the_rage() {
    let f = hero("barbarian", 1, |_| {});
    foe(&f.t, &f.scene, "near", 6, 5);
    f.start();
    f.ok("rage:", None);
    f.again();
    allowed(&f.t, &f.player, unarmed(&f, "near", "prone"));
    f.again();
    assert!(is(&f, "caster", "rage"));
}

// Внезапность -------------------------------------------------------------

/// Застигнутый врасплох бросает инициативу с помехой, но ход не теряет.
#[test]
fn surprise_is_a_worse_initiative() {
    let f = hero("fighter", 5, |_| {});
    foe(&f.t, &f.scene, "near", 6, 5);
    foe(&f.t, &f.scene, "calm", 7, 5);
    let begin = |f: &Fight| {
        f.t.act(
            MASTER_ID,
            ClientMsg::StartCombat {
                scene_id: f.scene.clone(),
                group: false,
                surprised: vec!["near".into()],
            },
        );
    };
    let rolled = |f: &Fight| {
        let w = f.t.lock();
        let c = w.combat.as_ref().unwrap();
        c.order
            .iter()
            .find(|x| x.token == "near")
            .unwrap()
            .initiative
    };
    let mut sum = 0;
    for _ in 0..200 {
        begin(&f);
        sum += rolled(&f);
    }
    assert!(sum < 200 * 9, "в среднем {}", sum / 200);
    let line = texts(&f)[0].clone();
    assert!(line.contains("near") && line.contains("врасплох"), "{line}");
    assert_eq!(line.matches("врасплох").count(), 1, "{line}");
    assert!(
        token(&f, "near").system.is_empty(),
        "метка на токене не остаётся"
    );
    // Мастер перебросил инициативу — внезапность та же.
    let mut sum = 0;
    for _ in 0..200 {
        f.t.act(MASTER_ID, ClientMsg::RollInitiative);
        sum += rolled(&f);
    }
    assert!(sum < 200 * 9, "после переброса в среднем {}", sum / 200);
}

// Помощь ------------------------------------------------------------------

/// Союзник под рукой игрока: разбойник со своим владельцем.
fn pal(f: &Fight, col: i32, row: i32) {
    let mut d = draft("pal", Some(&f.player), false);
    d.stat = Some("bandit".into());
    (d.col, d.row) = (col, row);
    put(&f.t, &f.scene, "pal", d);
}

fn scimitar(source: &str, target: &str) -> Dnd5eMsg {
    battle(BattleAction::Attack {
        source: source.into(),
        target: target.into(),
        attack: rustforge_dnd5e::actions::AttackChoice::Monster("Скимитар".into()),
    })
}

fn last_dice(f: &Fight) -> usize {
    match &f.strikes().last().unwrap().roll.terms[0] {
        rustforge_protocol::RollTerm::Dice { dice, .. } => dice.len(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_distracted_foe_gives_one_advantage() {
    let f = armed("fighter", 1, &["longsword"], &[]);
    pal(&f, 6, 4);
    foe(&f.t, &f.scene, "far", 9, 9);
    f.start();
    f.refused("help:distract", Some("far"));
    f.refused("help:distract", Some("pal"));
    f.ok("help:distract", Some("near"));
    assert_eq!(f.left("action"), 0);
    assert!(is(&f, "near", "distracted"));
    allowed(&f.t, MASTER_ID, scimitar("pal", "near"));
    assert_eq!(last_dice(&f), 2, "первая атака союзника — с преимуществом");
    assert!(!is(&f, "near", "distracted"));
    allowed(&f.t, MASTER_ID, scimitar("pal", "near"));
    assert_eq!(last_dice(&f), 1);
    // Не потраченная помощь кончается к следующему ходу помощника.
    f.again();
    f.ok("help:distract", Some("near"));
    f.again();
    assert!(!is(&f, "near", "distracted"));
}

/// Помощь с проверкой — только навыком, которым помощник владеет.
#[test]
fn help_with_a_check_is_spent_by_it() {
    use rustforge_dnd5e::srd::Skill;
    // Предыстория у героя случайная, а «Мудрец» сам знает Магию.
    let f = hero("fighter", 1, |s| {
        s.background = "soldier".into();
        s.skills = vec![Skill::Athletics];
    });
    pal(&f, 6, 4);
    f.start();
    let offered: Vec<String> = {
        let actions = f.t.lock().characters.hero(0).derived.actions.clone();
        let row = actions.iter().find(|a| a.id == "help:check").unwrap();
        row.choices.iter().map(|c| c.id.clone()).collect()
    };
    assert!(offered.contains(&"athletics".into()), "{offered:?}");
    assert!(!offered.contains(&"arcana".into()), "{offered:?}");
    no(
        &f,
        &f.player,
        chosen(&f, "help:check", Some("pal"), "arcana"),
    );
    allowed(
        &f.t,
        &f.player,
        chosen(&f, "help:check", Some("pal"), "athletics"),
    );
    assert!(is(&f, "pal", "aided:athletics"));
    // Разбойник помогает герою: бросок с листа — с преимуществом и один.
    allowed(
        &f.t,
        MASTER_ID,
        battle(BattleAction::Help {
            token: "pal".into(),
            target: "caster".into(),
            skill: Some(Skill::Athletics),
        }),
    );
    let roll = |f: &Fight| {
        allowed(
            &f.t,
            &f.player,
            Dnd5eMsg::SheetRoll {
                id: "mage".into(),
                roll: rustforge_dnd5e::actions::SheetRoll::Skill {
                    skill: Skill::Athletics,
                },
                audience: rustforge_protocol::Audience::Public,
            },
        );
        let w = f.t.lock();
        w.chat
            .iter()
            .rev()
            .find_map(|e| match &e.body {
                ChatBody::Roll { roll, .. } => Some(roll.formula.clone()),
                _ => None,
            })
            .unwrap()
    };
    assert!(roll(&f).starts_with("2d20kh1"));
    assert!(!is(&f, "caster", "aided:athletics"));
    assert!(roll(&f).starts_with("1d20"));
}

// Засада ------------------------------------------------------------------

fn wall(f: &Fight, x: f32) {
    f.t.lock().scenes[0].walls = vec![rustforge_protocol::vision::Wall {
        system: Default::default(),
        id: "wall".into(),
        x1: x,
        x2: x,
        y1: 0.,
        y2: 1400.,
        blocks: Default::default(),
        door: None,
    }];
}

/// Плут, у которого Скрытность всегда не ниже 17.
fn sneak() -> Fight {
    use rustforge_dnd5e::srd::Skill;
    let f = hero("rogue", 5, |s| {
        s.base = [10, 30, 10, 10, 10, 10];
        s.bonus = [0; 6];
        s.skills = vec![Skill::Stealth];
        s.expertise = vec![Skill::Stealth];
        let mut arrows = super::turn_tests::item("arrows", false);
        arrows.qty = 99;
        s.inventory = vec![super::turn_tests::item("shortbow", true), arrows];
    });
    foe(&f.t, &f.scene, "near", 8, 5);
    f
}

#[test]
fn hiding_needs_a_place_out_of_sight() {
    let f = sneak();
    f.start();
    let why = no(&f, &f.player, f.action("std:hide", None));
    assert!(why.contains("вас видит near"), "{why}");
    assert_eq!(f.left("bonus"), 1, "отказ ничего не стоит");
    // Стена между ними (клетка — 70 пикселей).
    wall(&f, 490.);
    f.ok("std:hide", None);
    assert_eq!(
        (f.left("bonus"), f.left("action")),
        (0, 1),
        "Хитрое действие"
    );
    let me = token(&f, "caster");
    assert!(is(&f, "caster", "invisible"));
    let score: u8 = me.system.get("stealth").unwrap();
    assert!(score >= 17);
    assert_eq!(
        f.t.lock()
            .characters
            .hero(0)
            .sheet
            .resources_spent
            .get("stealth"),
        Some(&score),
        "число видит владелец в листе"
    );
}

/// Атака из засады — с преимуществом, и она выдаёт стрелка.
#[test]
fn an_attack_from_hiding_gives_you_away() {
    let f = sneak();
    f.start();
    wall(&f, 490.);
    f.ok("std:hide", None);
    f.t.lock().scenes[0].walls.clear();
    f.ok(&f.find("weapon", "ороткий лук"), Some("near"));
    f.pass();
    assert_eq!(last_dice(&f), 2);
    assert!(!is(&f, "caster", "invisible"));
    assert!(token(&f, "caster").system.get::<u8>("stealth").is_none());
}

/// Заклинание со словами выдаёт, без слов — нет.
#[test]
fn spoken_spells_give_you_away() {
    let f = sneak();
    {
        let mut w = f.t.lock();
        let mut hero = w.characters.hero(0);
        hero.sheet.spells = vec!["cure-wounds".into()];
        hero.derived.spellcasting = Some(rustforge_dnd5e::sheet::SpellStats {
            ability: rustforge_dnd5e::srd::Ability::Cha,
            dc: 15,
            attack: 7,
            slots: [4, 0, 0, 0, 0, 0, 0, 0, 0],
            pact_level: 0,
            pact: 0,
            cantrips_max: 0,
            prepared_max: 9,
            max_level: 1,
        });
        hero.derived.actions = rustforge_dnd5e::casting::hero_actions(&hero.sheet, &hero.derived);
        w.characters[0] = hero.to_record().unwrap();
    }
    f.start();
    wall(&f, 490.);
    f.ok("std:hide", None);
    f.ok("spell:cure-wounds", Some("caster"));
    assert!(!is(&f, "caster", "invisible"));
}

/// Спрятавшееся существо пропадает у игроков, его число — только у мастера;
/// «Поиск» находит, когда бросок не ниже.
#[test]
fn a_hidden_creature_is_found_by_searching() {
    let f = hero("rogue", 5, |s| s.base = [10, 10, 10, 10, 30, 10]);
    let mut d = draft("goblin", None, false);
    d.stat = Some("goblin-warrior".into());
    (d.col, d.row) = (8, 5);
    put(&f.t, &f.scene, "goblin", d);
    f.start();
    for _ in 0..60 {
        if is(&f, "goblin", "invisible") {
            break;
        }
        allowed(
            &f.t,
            MASTER_ID,
            battle(BattleAction::Standard {
                token: "goblin".into(),
                what: "hide".into(),
            }),
        );
    }
    assert!(!f.t.lock().player_sees("goblin"));
    {
        let w = f.t.lock();
        let open = w
            .chat
            .iter()
            .filter(|e| e.audience == rustforge_protocol::Audience::Public)
            .filter_map(|e| match &e.body {
                ChatBody::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .any(|t| t.contains("Скрытность"));
        assert!(!open, "число засады игрокам не показывают");
    }
    let mut masked = token(&f, "goblin");
    f.t.lock().system.mask_token(&mut masked);
    assert!(masked.system.get::<u8>("stealth").is_none());
    for _ in 0..40 {
        f.again();
        f.ok("std:search", None);
        if !is(&f, "goblin", "invisible") {
            break;
        }
    }
    assert!(!is(&f, "goblin", "invisible"));
    assert!(
        texts(&f).iter().any(|t| t.contains("находит: goblin")),
        "{:?}",
        texts(&f)[0]
    );
}

// Подготовка --------------------------------------------------------------

use rustforge_dnd5e::actions::{AttackChoice, ReadyWhat, ReadyWhen};

fn ready(what: ReadyWhat, when: ReadyWhen) -> Dnd5eMsg {
    ready_by("caster", what, when)
}

fn ready_by(token: &str, what: ReadyWhat, when: ReadyWhen) -> Dnd5eMsg {
    battle(BattleAction::Ready {
        token: token.into(),
        what,
        when,
    })
}

fn sword() -> ReadyWhat {
    ReadyWhat::Attack {
        attack: AttackChoice::Weapon(0),
    }
}

fn fire(target: Option<&str>) -> Dnd5eMsg {
    battle(BattleAction::Fire {
        token: "caster".into(),
        target: target.map(Into::into),
    })
}

fn asked(f: &Fight, who: &str) -> Option<rustforge_protocol::combat::CombatPrompt> {
    f.t.snapshot(who, None).prompt
}

fn reply(f: &Fight, who: &str, option: &str) {
    let id = asked(f, who).expect("должен быть вопрос").id;
    allowed(
        &f.t,
        who,
        ClientMsg::AnswerPrompt {
            id,
            option: option.into(),
        },
    );
}

fn planned(f: &Fight, id: &str) -> bool {
    token(f, id).system.0.contains_key("ready")
}

fn walk(f: &Fight, who: &str, id: &str, col: i32, row: i32) {
    allowed(
        &f.t,
        who,
        ClientMsg::MoveToken {
            id: id.into(),
            col,
            row,
        },
    );
}

/// Враг подошёл — он замирает у края досягаемости, герой решает.
#[test]
fn a_readied_attack_waits_for_the_foe() {
    let f = armed("fighter", 5, &["longsword"], &[]);
    place(&f, "near", 10, 5);
    f.start();
    allowed(&f.t, &f.player, ready(sword(), ReadyWhen::Reach));
    assert_eq!(f.left("action"), 0);
    assert!(planned(&f, "caster"));
    no(&f, &f.player, fire(Some("near")));
    give_turn(&f.t, "near");
    walk(&f, MASTER_ID, "near", 5, 6);
    assert_eq!(
        token(&f, "near").col,
        6,
        "остановился, войдя в досягаемость"
    );
    let ask = asked(&f, &f.player).unwrap();
    assert!(ask.options[0].label.contains("Длинный меч"), "{ask:?}");
    reply(&f, &f.player, "ready");
    assert_eq!(f.strikes().len(), 1);
    assert_eq!(f.left("reaction"), 0);
    assert!(!planned(&f, "caster"));
    let t = token(&f, "near");
    assert_eq!((t.col, t.row), (5, 6), "и пошёл дальше");
}

/// Пропущенный повод план не сжигает, а свой следующий ход — сжигает.
#[test]
fn a_readied_action_lasts_until_the_next_turn() {
    let f = armed("fighter", 5, &["longsword"], &[]);
    place(&f, "near", 10, 5);
    f.start();
    allowed(&f.t, &f.player, ready(sword(), ReadyWhen::Reach));
    give_turn(&f.t, "near");
    walk(&f, MASTER_ID, "near", 6, 5);
    reply(&f, &f.player, "pass");
    assert!(planned(&f, "caster"));
    assert_eq!(f.left("reaction"), 1);
    give_turn(&f.t, "caster");
    assert!(!planned(&f, "caster"));
}

#[test]
fn ready_notices_a_foe_coming_out() {
    let f = armed("fighter", 5, &["shortbow"], &[]);
    place(&f, "near", 9, 5);
    wall(&f, 490.);
    f.t.lock().scenes[0].walls[0].y2 = 630.;
    f.start();
    allowed(&f.t, &f.player, ready(sword(), ReadyWhen::Appear));
    give_turn(&f.t, "near");
    walk(&f, MASTER_ID, "near", 6, 9);
    assert!(asked(&f, &f.player).is_some());
    reply(&f, &f.player, "ready");
    assert_eq!(f.strikes().len(), 1);
}

#[test]
fn ready_notices_an_attack_on_an_ally_and_a_spell() {
    let f = armed("fighter", 5, &["shortbow"], &[]);
    place(&f, "near", 8, 5);
    pal(&f, 9, 5);
    let mut d = draft("bandit", None, false);
    d.stat = Some("bandit".into());
    (d.col, d.row) = (9, 4);
    put(&f.t, &f.scene, "bandit", d);
    f.start();
    allowed(&f.t, &f.player, ready(sword(), ReadyWhen::Ally));
    give_turn(&f.t, "bandit");
    allowed(&f.t, MASTER_ID, scimitar("bandit", "pal"));
    assert_eq!(asked(&f, &f.player).unwrap().who, "bandit");
    reply(&f, &f.player, "ready");
    assert_eq!(f.strikes().last().unwrap().target, "bandit");
    f.again();
    allowed(&f.t, &f.player, ready(sword(), ReadyWhen::Cast));
    give_turn(&f.t, "bandit");
    allowed(
        &f.t,
        MASTER_ID,
        battle(BattleAction::Declare {
            source: "bandit".into(),
            spell: "magic-missile".into(),
        }),
    );
    reply(&f, &f.player, "ready");
    assert_eq!(f.strikes().last().unwrap().source, "caster");
}

/// План врага игроки не видят.
#[test]
fn a_foes_plan_is_secret() {
    let f = armed("fighter", 5, &["longsword"], &[]);
    let mut d = draft("bandit", None, false);
    d.stat = Some("bandit".into());
    (d.col, d.row) = (10, 5);
    put(&f.t, &f.scene, "bandit", d);
    f.start();
    let what = ReadyWhat::Attack {
        attack: AttackChoice::Monster("Скимитар".into()),
    };
    no(
        &f,
        &f.player,
        ready_by("bandit", what.clone(), ReadyWhen::Reach),
    );
    let before = texts(&f).len();
    allowed(&f.t, MASTER_ID, ready_by("bandit", what, ReadyWhen::Reach));
    assert_eq!(texts(&f).len(), before + 1);
    assert_eq!(
        f.t.lock().chat.back().unwrap().audience,
        rustforge_protocol::Audience::Master
    );
    let w = f.t.lock();
    let mut foe = w.token("bandit").unwrap().clone();
    w.system.mask_token(&mut foe);
    assert!(!foe.system.0.contains_key("ready"));
    drop(w);
    allowed(&f.t, &f.player, ready(sword(), ReadyWhen::Reach));
    let w = f.t.lock();
    let mut own = w.token("caster").unwrap().clone();
    w.system.mask_token(&mut own);
    assert!(own.system.0.contains_key("ready"));
}

fn mage_fight() -> Fight {
    let f = hero("wizard", 5, |s| {
        s.spells = vec!["guiding-bolt".into(), "fireball".into()]
    });
    {
        let mut w = f.t.lock();
        let mut hero = w.characters.hero(0);
        hero.derived.spellcasting = Some(rustforge_dnd5e::sheet::SpellStats {
            ability: rustforge_dnd5e::srd::Ability::Int,
            dc: 40,
            attack: 40,
            slots: [4, 3, 2, 0, 0, 0, 0, 0, 0],
            pact_level: 0,
            pact: 0,
            cantrips_max: 0,
            prepared_max: 9,
            max_level: 3,
        });
        hero.derived.actions = rustforge_dnd5e::casting::hero_actions(&hero.sheet, &hero.derived);
        w.characters[0] = hero.to_record().unwrap();
    }
    foe(&f.t, &f.scene, "near", 10, 5);
    f
}

fn slots_spent(f: &Fight) -> Vec<u8> {
    f.t.lock().characters.hero(0).sheet.slots_used.to_vec()
}

/// Подготовленное заклинание тратит ячейку сразу и держится концентрацией.
#[test]
fn a_readied_spell_is_held_by_concentration() {
    let f = mage_fight();
    f.start();
    let clean = slots_spent(&f);
    let bolt = ReadyWhat::Spell {
        spell: "guiding-bolt".into(),
        circle: Some(1),
    };
    let when = ReadyWhen::Other {
        text: "дверь откроется".into(),
    };
    allowed(&f.t, &f.player, ready(bolt.clone(), when.clone()));
    let spent = slots_spent(&f);
    assert_ne!(spent, clean);
    assert!(token(&f, "caster").concentration.is_some());
    give_turn(&f.t, "near");
    allowed(&f.t, &f.player, fire(Some("near")));
    assert_eq!(f.strikes().len(), 1);
    assert_eq!(slots_spent(&f), spent, "второй раз ячейка не тратится");
    assert!(token(&f, "caster").concentration.is_none());
    assert_eq!(f.left("reaction"), 0);
    // Концентрация прервана — заклинание пропало.
    f.again();
    allowed(&f.t, &f.player, ready(bolt, when));
    allowed(
        &f.t,
        &f.player,
        battle(BattleAction::EndConcentration {
            token: "caster".into(),
        }),
    );
    give_turn(&f.t, "near");
    no(&f, &f.player, fire(Some("near")));
    assert_eq!(f.strikes().len(), 1);
}

/// Область ставится на того, кто дал повод.
#[test]
fn a_readied_area_lands_on_the_foe() {
    let f = mage_fight();
    f.start();
    let ball = ReadyWhat::Spell {
        spell: "fireball".into(),
        circle: Some(3),
    };
    allowed(&f.t, &f.player, ready(ball, ReadyWhen::Reach));
    let hp = |f: &Fight| token(f, "near").resource("hp").unwrap().current;
    let before = hp(&f);
    give_turn(&f.t, "near");
    allowed(&f.t, MASTER_ID, ClientMsg::EndCombat);
    assert!(!planned(&f, "caster"), "конец боя снимает план");
    assert!(token(&f, "caster").concentration.is_none());
    f.start();
    let ball = ReadyWhat::Spell {
        spell: "fireball".into(),
        circle: Some(3),
    };
    let when = ReadyWhen::Other {
        text: "покажется враг".into(),
    };
    allowed(&f.t, &f.player, ready(ball, when));
    give_turn(&f.t, "near");
    allowed(&f.t, &f.player, fire(Some("near")));
    assert!(hp(&f) < before);
}

/// Движение реакцией: чужой ход ждёт, пока герой не закончит.
#[test]
fn a_readied_move_is_made_off_turn() {
    let f = armed("fighter", 5, &["longsword"], &[]);
    place(&f, "near", 10, 5);
    f.start();
    walk(&f, &f.player, "caster", 4, 5);
    let when = ReadyWhen::Other {
        text: "враг подойдёт".into(),
    };
    allowed(&f.t, &f.player, ready(ReadyWhat::Move, when));
    give_turn(&f.t, "near");
    allowed(&f.t, &f.player, fire(None));
    assert_eq!(f.left("movement"), 30, "движение до своей скорости");
    let step = |id: &str, col| ClientMsg::MoveToken {
        id: id.into(),
        col,
        row: 5,
    };
    no(&f, MASTER_ID, step("near", 9));
    walk(&f, &f.player, "caster", 1, 5);
    assert_eq!(token(&f, "caster").col, 1);
    allowed(
        &f.t,
        &f.player,
        battle(BattleAction::EndMove {
            token: "caster".into(),
        }),
    );
    no(&f, &f.player, step("caster", 2));
    walk(&f, MASTER_ID, "near", 9, 5);
}

/// Заклинание с выбором варианта не готовят: повод случится, а спросить некого.
#[test]
fn a_spell_with_a_choice_cannot_be_readied() {
    let f = hero("bard", 5, |s| s.spells = vec!["blindness-deafness".into()]);
    foe(&f.t, &f.scene, "near", 6, 5);
    f.start();
    let why = no(
        &f,
        &f.player,
        battle(BattleAction::Ready {
            token: "caster".into(),
            what: ReadyWhat::Spell {
                spell: "blindness-deafness".into(),
                circle: Some(2),
            },
            when: ReadyWhen::Reach,
        }),
    );
    assert!(why.contains("не подготовить"), "{why}");
}

// Причины отказа -----------------------------------------------------------

fn limits(
    f: &Fight,
    who: &str,
    target: Option<&str>,
) -> std::collections::BTreeMap<String, String> {
    let mut rx = f.t.subscribe();
    f.t.act(
        who,
        Dnd5eMsg::Limits {
            token: "caster".into(),
            target: target.map(Into::into),
        },
    );
    seen(&mut rx, who)
        .iter()
        .find_map(|m| match event(m) {
            Some(Dnd5eEvent::Limits { reasons, .. }) => Some(reasons),
            _ => None,
        })
        .expect("сервер отвечает причинами")
}

/// Кнопки гаснут заранее и с той же причиной, что и отказ сервера.
#[test]
fn buttons_know_why_they_are_off() {
    let f = sneak();
    f.start();
    let seen_by = limits(&f, &f.player, None);
    assert!(seen_by["hide"].contains("вас видит near"), "{seen_by:?}");
    wall(&f, 490.);
    assert!(!limits(&f, &f.player, None).contains_key("hide"));
    // Мастер решает сам: ему засаду не запрещают.
    f.t.lock().scenes[0].walls.clear();
    assert!(!limits(&f, MASTER_ID, None).contains_key("hide"));

    let f = armed("fighter", 5, &["longsword", "shield"], &[]);
    assert!(limits(&f, &f.player, Some("near"))["grapple"].contains("Нет свободной руки"));
    assert!(!limits(&f, &f.player, Some("near")).contains_key("push"));
    assert!(!limits(&f, &f.player, None).contains_key("grapple"));
}

/// Чужой токен своих причин не выдаёт.
#[test]
fn limits_are_for_the_owner() {
    let f = sneak();
    let other = f.t.join("Петя", "", "x").unwrap().player.id;
    let why = no(
        &f,
        &other,
        Dnd5eMsg::Limits {
            token: "caster".into(),
            target: None,
        },
    );
    assert!(why.contains("не ваш токен"), "{why}");
}

/// Лечение снимает уровень со всех токенов героя, как и усталость его
/// добавляет.
#[test]
fn a_cure_eases_every_token_of_the_hero() {
    let (t, _dir, scene, player) = super::automation_tests::mage(&["greater-restoration"]);
    let campaign_id = t.snapshot(MASTER_ID, None).content.scene.campaign_id;
    let cellar = ClientMsg::CreateScene {
        campaign_id,
        id: Some("cellar".into()),
        name: "Подвал".into(),
    };
    allowed(&t, MASTER_ID, cellar);
    let mut copy = draft("Копия", Some(&player), false);
    copy.character = Some("mage".into());
    put(&t, "cellar", "copy", copy);
    assert_ne!(scene, "cellar");
    let tired = BattleAction::Exhaustion {
        token: "caster".into(),
        level: 2,
    };
    allowed(&t, MASTER_ID, battle(tired));
    let levels = |t: &Table| {
        let w = t.lock();
        ["caster", "copy"].map(|id| w.system.speed(&w, w.token(id).unwrap()))
    };
    let before = levels(&t);
    assert_eq!(before[0], before[1]);
    let cast = Dnd5eMsg::CastTargets {
        center: None,
        hero: "mage".into(),
        spell: "greater-restoration".into(),
        targets: vec!["caster".into()],
        circle: None,
        variant: None,
    };
    allowed(&t, &player, cast);
    assert_eq!(levels(&t), before.map(|x| x + 5));
}
