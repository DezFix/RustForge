//! Автоматика боя: «Волна грома», «Приказ», способности призванных существ,
//! отметки на токене.

use super::*;
use rustforge_dnd5e::actions::{AttackChoice, BattleAction};
use rustforge_dnd5e::sheet::SpellStats;
use rustforge_dnd5e::srd::Ability;
use rustforge_protocol::combat::{PlacedArea, TokenHp};
use rustforge_protocol::wiki::AreaShape;

pub(super) const HP: u16 = 200;

/// Маг игрока в клетке 5:5; СЛ 40 — спасброски по нему всегда провальны.
pub(super) fn mage(spells: &[&str]) -> (Arc<Table>, tempfile::TempDir, String, String) {
    let (t, dir) = table();
    let scene = active(&t);
    let player = t.join("Аня", "", "x").unwrap().player.id;
    new_hero(&t, &player, "mage", CharacterStart::Random);
    t.act(&player, Dnd5eMsg::FinishCharacter { id: "mage".into() });
    {
        let mut w = t.lock();
        let mut hero = w.characters.hero(0);
        // Случайный голиаф после попадания спрашивает о даре великанов, и бой
        // ждёт ответа.
        hero.sheet.species = "human".into();
        hero.sheet.lineage.clear();
        hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
        hero.sheet.spells.extend(spells.iter().map(|s| (*s).into()));
        hero.derived.spellcasting = Some(SpellStats {
            ability: Ability::Cha,
            dc: 40,
            attack: 40,
            slots: [4, 3, 3, 3, 3, 3, 0, 0, 0],
            pact_level: 0,
            pact: 0,
            cantrips_max: 0,
            prepared_max: 9,
            max_level: 6,
        });
        hero.derived.actions = rustforge_dnd5e::casting::hero_actions(&hero.sheet, &hero.derived);
        w.characters[0] = hero.to_record().unwrap();
    }
    let mut token = draft("Маг", Some(&player), false);
    token.character = Some("mage".into());
    (token.col, token.row) = (5, 5);
    put(&t, &scene, "caster", token);
    (t, dir, scene, player)
}

/// Герой без своих реакций: случайный бывает знатоком «Щита» или
/// «Адского возмездия» (колдун, тифлинг), а от паладина остаётся кара после
/// попадания, и бой ждёт его ответа.
pub(super) fn plain(hero: &mut rustforge_dnd5e::sheet::Character, class: &str) {
    let sheet = &mut hero.sheet;
    sheet.class = class.into();
    sheet.subclass.clear();
    sheet.species = "human".into();
    sheet.lineage.clear();
    let own = |s: &String| s != "shield" && s != "hellish-rebuke" && !s.ends_with("-smite");
    sheet.spells.retain(own);
    // «Щит» приходит и от черты «Посвящённый в магию».
    for feat in sheet.feats.iter_mut().chain([&mut sheet.background_feat]) {
        feat.spells.retain(own);
    }
    let casting = hero.derived.spellcasting.clone();
    hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
    hero.derived.spellcasting = casting;
    hero.derived.actions = rustforge_dnd5e::casting::hero_actions(&hero.sheet, &hero.derived);
}

pub(super) fn put(t: &Table, scene: &str, id: &str, token: TokenDraft) {
    t.act(
        MASTER_ID,
        ClientMsg::CreateToken {
            scene_id: scene.into(),
            id: Some(id.into()),
            token,
        },
    );
}

pub(super) fn foe(t: &Table, scene: &str, id: &str, col: i32, row: i32) {
    let mut token = draft(id, None, false);
    (token.col, token.row) = (col, row);
    token.resources.insert(
        "hp".into(),
        TokenHp {
            current: HP,
            max: HP,
            temp: 0,
        },
    );
    put(t, scene, id, token);
}

fn hurt(t: &Table, id: &str) -> u16 {
    HP - t.lock().token(id).unwrap().resource("hp").unwrap().current
}

fn cell(t: &Table, id: &str) -> (i32, i32) {
    let w = t.lock();
    let token = w.token(id).unwrap();
    (token.col, token.row)
}

/// Один щелчок по середине клетки: направление совпадает с точкой.
fn click(shape: AreaShape, col: i32, row: i32) -> PlacedArea {
    let (x, y) = (col as f32 * 70. + 35., row as f32 * 70. + 35.);
    PlacedArea {
        shape,
        feet: 15,
        label: String::new(),
        x,
        y,
        tx: x,
        ty: y,
        more: None,
        follow: None,
    }
}

pub(super) fn cast(spell: &str, choice: Option<&str>) -> Dnd5eMsg {
    Dnd5eMsg::UseAction {
        hero: "mage".into(),
        action: format!("spell:{spell}"),
        target: None,
        placement: None,
        cell: None,
        choice: choice.map(Into::into),
    }
}

pub(super) fn allowed(t: &Table, who: &str, msg: impl Into<ClientMsg>) {
    let mut rx = t.subscribe();
    t.act(who, msg);
    let msgs = seen(&mut rx, who);
    assert!(!denied(&msgs), "{msgs:?}");
}

/// Сделать токен текущим участником боя; карточки легендарных действий
/// пропускаются.
pub(super) fn give_turn(t: &Table, id: &str) {
    for _ in 0..40 {
        let asked = t.snapshot(MASTER_ID, None).prompt;
        if let Some(p) = asked.filter(|p| p.kind.as_deref() == Some("legendary")) {
            let (id, option) = (p.id, "pass".into());
            t.act(MASTER_ID, ClientMsg::AnswerPrompt { id, option });
            continue;
        }
        if t.lock().combat.as_ref().unwrap().current() == Some(id) {
            return;
        }
        t.act(MASTER_ID, ClientMsg::NextTurn);
    }
    // Что держит ход: без этого случайное падение не разобрать.
    let mut rx = t.subscribe();
    t.act(MASTER_ID, ClientMsg::NextTurn);
    let why = seen(&mut rx, MASTER_ID);
    let snap = t.snapshot(MASTER_ID, None);
    panic!(
        "ход не дошёл до {id}: карточка {:?}, бой {:?}, ответ {why:?}",
        snap.prompt, snap.combat
    );
}

#[test]
fn thunderwave_takes_one_click_and_works_by_a_wall() {
    use rustforge_protocol::vision::Wall;
    let (t, _dir, scene, player) = mage(&["thunderwave"]);
    foe(&t, &scene, "near", 6, 5);
    foe(&t, &scene, "side", 6, 6);
    foe(&t, &scene, "behind", 4, 5);
    // Стена за врагами: середина куба оказывается по ту сторону.
    t.lock().scenes[0].walls = vec![Wall {
        system: Default::default(),
        id: "wall".into(),
        x1: 490.,
        x2: 490.,
        y1: 0.,
        y2: 700.,
        blocks: Default::default(),
        door: None,
    }];
    let mut msg = cast("thunderwave", Some("1"));
    if let Dnd5eMsg::UseAction { placement, .. } = &mut msg {
        *placement = Some(click(AreaShape::Cube, 8, 5));
    }
    allowed(&t, &player, msg);
    assert!(hurt(&t, "near") >= 2);
    assert!(hurt(&t, "side") >= 2);
    assert_eq!(hurt(&t, "behind"), 0);
}

#[test]
fn thunderwave_pushes_ten_feet_away() {
    let (t, _dir, scene, player) = mage(&["thunderwave"]);
    foe(&t, &scene, "near", 5, 4);
    let mut msg = cast("thunderwave", Some("1"));
    if let Dnd5eMsg::UseAction { placement, .. } = &mut msg {
        *placement = Some(click(AreaShape::Cube, 5, 3));
    }
    allowed(&t, &player, msg);
    assert_eq!(cell(&t, "near"), (5, 2));
}

fn command(word: &str) -> Dnd5eMsg {
    Dnd5eMsg::CastTargets {
        center: None,
        hero: "mage".into(),
        spell: "command".into(),
        targets: vec!["foe".into()],
        circle: Some(1),
        variant: Some(format!("command:{word}")),
    }
}

#[test]
fn command_is_obeyed_on_the_next_turn() {
    for (word, at) in [
        ("approach", (6, 5)),
        ("halt", (9, 5)),
        ("grovel", (9, 5)),
        ("drop", (9, 5)),
    ] {
        let (t, _dir, scene, player) = mage(&["command"]);
        foe(&t, &scene, "foe", 9, 5);
        t.act(
            MASTER_ID,
            ClientMsg::StartCombat {
                scene_id: scene.clone(),
                group: false,
                surprised: Vec::new(),
            },
        );
        give_turn(&t, "caster");
        allowed(&t, &player, command(word));
        // До своего хода цель стоит на месте.
        assert_eq!(cell(&t, "foe"), (9, 5), "{word}");
        give_turn(&t, "foe");
        assert_eq!(cell(&t, "foe"), at, "{word}");
        {
            let w = t.lock();
            let foe = w.token("foe").unwrap();
            assert_eq!(
                foe.conditions.iter().any(|c| c == "prone"),
                word == "grovel"
            );
            let left = w.combat.as_ref().unwrap().resources("foe").to_vec();
            assert!(
                left.iter().all(|r| r.id == "reaction" || r.left == 0),
                "{word}: {left:?}"
            );
        }
        // Следующий ход — уже обычный.
        give_turn(&t, "caster");
        assert!(t.lock().token("foe").unwrap().effects.is_empty(), "{word}");
    }
}

#[test]
fn command_to_flee_runs_at_double_speed_and_works_outside_combat() {
    let (t, _dir, scene, player) = mage(&["command"]);
    foe(&t, &scene, "foe", 6, 5);
    allowed(&t, &player, command("flee"));
    let (col, row) = cell(&t, "foe");
    assert_eq!((col - 5).abs().max((row - 5).abs()), 13);
    assert!(t.lock().token("foe").unwrap().effects.is_empty());
}

fn dragon(t: &Table, player: &str, at: [i32; 2]) -> String {
    let before: Vec<String> = t.lock().scenes[0]
        .tokens
        .iter()
        .map(|t| t.id.clone())
        .collect();
    let mut msg = cast("summon-dragon", Some("draconic-spirit|холод"));
    if let Dnd5eMsg::UseAction { cell, .. } = &mut msg {
        *cell = Some(at);
    }
    allowed(t, player, msg);
    let w = t.lock();
    w.scenes[0]
        .tokens
        .iter()
        .find(|t| !before.contains(&t.id))
        .unwrap()
        .id
        .clone()
}

#[test]
fn summoned_dragon_fights_without_manual_counting() {
    let (t, _dir, scene, player) = mage(&["summon-dragon"]);
    foe(&t, &scene, "near", 9, 5);
    foe(&t, &scene, "far", 12, 5);
    foe(&t, &scene, "aside", 7, 9);
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "caster");
    let spirit = dragon(&t, &player, [7, 5]);
    {
        // Дух вступает в бой и ходит сразу после хозяина.
        let w = t.lock();
        let combat = w.combat.as_ref().unwrap();
        assert_eq!(combat.order[combat.turn].token, "caster");
        assert_eq!(combat.order[combat.turn + 1].token, spirit);
        assert!(
            w.token("caster")
                .unwrap()
                .effects
                .iter()
                .any(|e| e.condition == "summon-dragon:холод")
        );
    }
    t.act(&player, ClientMsg::NextTurn);
    let breath = || Dnd5eMsg::Battle {
        action: Box::new(BattleAction::Ability {
            source: spirit.clone(),
            name: "Дыхание".into(),
            placement: click(AreaShape::Cone, 14, 5),
            preview: None,
        }),
    };
    let rend = || Dnd5eMsg::Battle {
        action: Box::new(BattleAction::Attack {
            source: spirit.clone(),
            target: "near".into(),
            attack: AttackChoice::Monster("Разрыв".into()),
        }),
    };
    allowed(&t, &player, breath());
    let burned = hurt(&t, "near");
    assert!((2..=12).contains(&burned), "{burned}");
    assert_eq!(hurt(&t, "far"), burned);
    assert_eq!(hurt(&t, "aside"), 0);

    // Круг 5: дыхание и два «Разрыва» за одно действие, четвёртой атаки нет.
    allowed(&t, &player, rend());
    allowed(&t, &player, rend());
    let mut rx = t.subscribe();
    t.act(&player, rend());
    assert!(denied(&seen(&mut rx, &player)));
    // Промах возможен только при единице; урон — 1d6 + 4 + круг 5.
    let claws = hurt(&t, "near") - burned;
    assert!(claws <= 2 * (12 + 9), "{claws}");
    let strikes: Vec<_> = t
        .lock()
        .chat
        .iter()
        .filter_map(|e| match &e.body {
            ChatBody::Strike { outcome } => Some((outcome.hit, outcome.damage)),
            _ => None,
        })
        .collect();
    assert_eq!(strikes.len(), 2);
    for (hit, damage) in strikes {
        assert_eq!(hit, damage.is_some());
        assert!(damage.is_none_or(|n| n >= 10), "{damage:?}");
    }
}

#[test]
fn creature_save_on_one_target_applies_the_condition() {
    let (t, _dir, scene, _player) = mage(&[]);
    let mut spider = draft("Паук", None, false);
    spider.stat = Some("giant-spider".into());
    (spider.col, spider.row) = (1, 1);
    put(&t, &scene, "spider", spider);
    foe(&t, &scene, "foe", 6, 1);
    let name = "Паутина (перезарядка 5–6)";
    // СЛ 13 и бонус 0: за полсотни попыток провал случится.
    for _ in 0..50 {
        // Паутина одна до перезарядки: мастер возвращает её вручную.
        allowed(
            &t,
            MASTER_ID,
            Dnd5eMsg::Battle {
                action: Box::new(BattleAction::SetUses {
                    token: "spider".into(),
                    ability: name.into(),
                    left: 1,
                }),
            },
        );
        allowed(
            &t,
            MASTER_ID,
            Dnd5eMsg::Battle {
                action: Box::new(BattleAction::Attack {
                    source: "spider".into(),
                    target: "foe".into(),
                    attack: AttackChoice::Monster(name.into()),
                }),
            },
        );
    }
    let w = t.lock();
    let caught = &w.token("foe").unwrap().conditions;
    assert_eq!(caught.as_slice(), ["restrained".to_owned()]);
}

#[test]
fn master_marks_cover_dodging_and_burning() {
    let (t, _dir, scene, _player) = mage(&[]);
    foe(&t, &scene, "foe", 9, 5);
    for id in ["half-cover", "dodging", "burning"] {
        allowed(
            &t,
            MASTER_ID,
            ClientMsg::SetCondition {
                id: "foe".into(),
                condition: id.into(),
                on: true,
            },
        );
    }
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    give_turn(&t, "caster");
    give_turn(&t, "foe");
    assert!((1..=4).contains(&hurt(&t, "foe")));
    let w = t.lock();
    let left = &w.token("foe").unwrap().conditions;
    // «Уклонение» кончилось с началом хода, огонь горит дальше.
    assert_eq!(
        left.as_slice(),
        ["half-cover".to_owned(), "burning".to_owned()]
    );
}

/// Скелет — не зверь, и его статья игрокам закрыта. Призвавшему она нужна:
/// из неё берутся атаки существа.
#[test]
fn player_attacks_with_a_summoned_skeleton() {
    let (t, _dir, scene, player) = mage(&["animate-dead"]);
    let other = t.join("Борис", "", "y").unwrap().player.id;
    foe(&t, &scene, "foe", 8, 5);
    let attacks = |who: &str| {
        let mut rx = t.subscribe();
        t.act(
            who,
            ClientMsg::WikiOpen {
                id: "monster/skeleton".into(),
            },
        );
        seen(&mut rx, who).into_iter().find_map(|m| match m {
            ServerMsg::WikiArticle { article } => article.usage.token.map(|t| t.attacks),
            _ => None,
        })
    };
    assert!(attacks(&player).is_none());
    let mut msg = cast("animate-dead", Some("skeleton"));
    if let Dnd5eMsg::UseAction { cell, .. } = &mut msg {
        *cell = Some([7, 5]);
    }
    allowed(&t, &player, msg);
    let skeleton = t
        .lock()
        .active_scene()
        .tokens
        .iter()
        .find(|t| t.stat.as_deref() == Some("skeleton"))
        .unwrap()
        .id
        .clone();
    let list = attacks(&player).expect("атаки своего скелета видны");
    assert!(attacks(&other).is_none(), "чужому игроку статья закрыта");
    let strike = list.iter().find(|a| a.bonus.is_some()).unwrap();
    allowed(
        &t,
        &player,
        Dnd5eMsg::Battle {
            action: Box::new(BattleAction::Attack {
                source: skeleton,
                target: "foe".into(),
                attack: AttackChoice::Monster(strike.name.clone()),
            }),
        },
    );
    assert!(
        t.lock()
            .chat
            .iter()
            .any(|e| matches!(e.body, ChatBody::Strike { .. }))
    );
}

/// Содержимое открытого сундука уходит только тому, кто стоит рядом.
#[test]
fn open_chest_shows_its_loot_only_up_close() {
    use rustforge_dnd5e::actions::EconomyAction;
    use rustforge_dnd5e::economy::Chest;
    let (t, _dir, scene, player) = mage(&[]);
    let other = t.join("Борис", "", "y").unwrap().player.id;
    let economy = |action| Dnd5eMsg::Economy {
        action: Box::new(action),
    };
    for action in [
        EconomyAction::CreateChest {
            id: Some("box".into()),
            scene: scene.clone(),
            x: 6. * 70. + 35.,
            y: 5. * 70. + 35.,
        },
        EconomyAction::SetLoot {
            chest: "box".into(),
            article: "item/halberd".into(),
            quantity: 1,
        },
        EconomyAction::SetChest {
            chest: "box".into(),
            name: "Сундук".into(),
            locked: false,
            hidden: false,
        },
    ] {
        allowed(&t, MASTER_ID, economy(action));
    }
    let chest = |o: &rustforge_protocol::SceneObject| o.system.get::<Chest>("chest").unwrap();
    // Что пришло игроку последним и что он получит при входе — одно и то же.
    let updated = |rx: &mut broadcast::Receiver<Arc<Outbound>>, who: &str| {
        let last = seen(rx, who).into_iter().rev().find_map(|m| match m {
            ServerMsg::ObjectUpsert { object, .. } => Some(chest(&object)),
            _ => None,
        });
        let joined = chest(&t.snapshot(who, None).content.objects[0]);
        if let Some(last) = last {
            assert_eq!(last, joined);
        }
        (joined.loot.len(), joined.unseen)
    };
    let (mut near, mut far) = (t.subscribe(), t.subscribe());
    let open = EconomyAction::OpenChest {
        chest: "box".into(),
    };
    allowed(&t, &player, economy(open));
    assert_eq!(updated(&mut near, &player), (1, false));
    assert_eq!(updated(&mut far, &other), (0, true));
    let walk = |col| {
        allowed(
            &t,
            MASTER_ID,
            ClientMsg::MoveToken {
                id: "caster".into(),
                col,
                row: 5,
            },
        );
    };
    walk(2);
    let left = seen(&mut near, &player);
    assert!(
        left.iter().any(|m| matches!(
            m, ServerMsg::ObjectUpsert { object, .. } if chest(object).unseen
        )),
        "отошёл — содержимое убрано с экрана"
    );
    assert_eq!(updated(&mut near, &player), (0, true));
    walk(5);
    assert_eq!(updated(&mut near, &player), (1, false));
    assert!(
        seen(&mut far, &other)
            .iter()
            .all(|m| !matches!(m, ServerMsg::ObjectUpsert { .. }))
    );
}
