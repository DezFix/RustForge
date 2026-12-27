use super::*;
use rustforge_dnd5e::{
    casting::{ActionAim, hero_actions},
    hero, rules,
};
use rustforge_protocol::combat::PlacedArea;

/// Every spell crosses the same WASM boundary as a character sheet action.
/// Reset combat, characters and tokens between spells, keeping the chat log.
#[test]
#[ignore = "full SRD integration run"]
fn cast_entire_spell_catalog() {
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Маг", "", "x").unwrap().player.id;
    new_hero(&t, &player, "mage", CharacterStart::Random);
    new_hero(&t, MASTER_ID, "patient", CharacterStart::Random);
    for (id, col) in [("mage", 1), ("patient", 2)] {
        let mut token = draft(id, Some(&player), false);
        token.character = Some(id.into());
        token.col = col;
        create(&t, &scene, token);
    }
    let mut mage = t.lock().characters.hero(0);
    let mut patient = t.lock().characters.hero(1);
    let tokens = t.lock().scenes[0].tokens.clone();
    let caster = tokens
        .iter()
        .find(|t| t.character.as_deref() == Some("mage"))
        .unwrap()
        .id
        .clone();
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    let mut combat = t.lock().combat.clone().unwrap();
    combat.turn = combat.order.iter().position(|e| e.token == caster).unwrap();
    let target = tokens
        .iter()
        .find(|t| t.character.as_deref() == Some("patient"))
        .unwrap()
        .id
        .clone();
    mage.sheet.class = "wizard".into();
    mage.sheet.level = 20;
    mage.sheet.hp_rolls = vec![4; 19];
    mage.sheet.species = "human".into();
    mage.sheet.base = [14; 6];
    mage.sheet.background_feat.spells.clear();
    mage.sheet.feats.clear();
    patient.sheet.class = "fighter".into();
    patient.sheet.level = 20;
    patient.sheet.hp_rolls = vec![6; 19];
    patient.sheet.species = "human".into();
    patient.sheet.base = [14; 6];
    let mut failures = Vec::new();
    let mut count = 0;
    let mut rx = t.subscribe();
    for sp in &rules::srd().spells {
        mage.sheet.spells.clear();
        mage.sheet.cantrips.clear();
        if sp.level == 0 {
            mage.sheet.cantrips.push(sp.id.clone());
        } else {
            mage.sheet.spells.push(sp.id.clone());
        }
        mage.derived = hero::derive(&mage.sheet);
        let action = hero_actions(&mage.sheet, &mage.derived)
            .into_iter()
            .find(|a| a.id == format!("spell:{}", sp.id))
            .unwrap();
        let summon = rustforge_dnd5e::summons::rule(&sp.id).is_some();
        let last = if !summon && sp.level > 0 { 9 } else { sp.level };
        for circle in (sp.level..=last).chain((sp.ritual && !summon).then_some(0)) {
            let ritual = circle == 0 && sp.level > 0;
            count += 1;
            let in_combat = !ritual && !sp.time.starts_with(|c: char| c.is_ascii_digit());
            let initial = if sp.id == "spare-the-dying" { 0 } else { 50 };
            patient.sheet.hp.current = Some(initial);
            patient.derived = hero::derive(&patient.sheet);
            // Exercise the failed save branch deterministically, including areas.
            for save in &mut patient.derived.saves {
                save.bonus = -30;
            }
            assert!(patient.derived.hp_max > 100);
            {
                let mut w = t.lock();
                w.combat = in_combat.then(|| combat.clone());
                w.characters[0] = mage.to_record().unwrap();
                w.characters[1] = patient.to_record().unwrap();
                w.scenes[0].tokens.clone_from(&tokens);
                for token in &mut w.scenes[0].tokens {
                    let h = if token.id == target { &patient } else { &mage };
                    token.resources.insert(
                        "hp".into(),
                        rustforge_protocol::combat::TokenHp {
                            current: h.derived.hp,
                            max: h.derived.hp_max,
                            temp: 0,
                        },
                    );
                }
            }
            let choice = if sp.id == "polymorph" {
                Some(format!("{circle}|wolf"))
            } else if ritual {
                Some("ritual".into())
            } else if circle > 0 && !summon {
                assert!(
                    action
                        .choices
                        .iter()
                        .any(|entry| entry.id == circle.to_string()),
                    "{}",
                    sp.id
                );
                Some(circle.to_string())
            } else {
                action.choices.first().map(|c| c.id.clone())
            };
            let placement = action.area.as_ref().map(|area| PlacedArea {
                shape: area.shape,
                feet: area.feet,
                label: String::new(),
                x: 175.,
                y: 105.,
                tx: 245.,
                ty: 105.,
                more: None,
                follow: None,
            });
            let cast_group = |targets| Dnd5eMsg::CastTargets {
                center: Some([2, 1]),
                hero: "mage".into(),
                spell: sp.id.clone(),
                targets,
                circle: (circle > 0).then_some(circle),
                variant: None,
            };
            let limit = rustforge_dnd5e::casting::group_limit(&sp.id, circle, 20)
                .filter(|_| sp.id != "polymorph");
            if let Some(max) = limit {
                let mut bad = vec![target.clone(); usize::from(max)];
                *bad.last_mut().unwrap() = "unknown".into();
                t.act(&player, cast_group(bad));
                assert!(denied(&seen(&mut rx, &player)), "{}", sp.id);
                let w = t.lock();
                assert_eq!(w.characters.hero(0).sheet.slots_used, [0; 9]);
                assert_eq!(w.characters.hero(1).derived.hp, initial);
                if let Some(now) = w.combat.as_ref() {
                    assert_eq!(now.budgets[&caster], combat.budgets[&caster]);
                }
            }
            if sp.id == "knock" {
                use rustforge_protocol::vision::{Door, Wall};
                let mut w = t.lock();
                w.scenes[0].walls = vec![Wall {
                    system: Default::default(),
                    id: "knock".into(),
                    x1: 245.,
                    x2: 245.,
                    y1: 70.,
                    y2: 140.,
                    blocks: Default::default(),
                    door: Some(Door {
                        locked: true,
                        open: false,
                        secret: false,
                    }),
                }];
            }
            let msg = if let Some(max) = limit {
                let mut ids = vec![target.clone()];
                if matches!(
                    sp.id.as_str(),
                    "magic-missile" | "scorching-ray" | "eldritch-blast"
                ) {
                    ids.resize(usize::from(max), target.clone());
                    if max > 1 {
                        ids[0] = caster.clone();
                    }
                } else if matches!(sp.id.as_str(), "bless" | "mass-healing-word") {
                    ids.push(caster.clone());
                }
                cast_group(ids)
            } else {
                Dnd5eMsg::UseAction {
                    hero: "mage".into(),
                    action: action.id.clone(),
                    target: Some(if sp.id == "knock" {
                        "door:knock".into()
                    } else {
                        target.clone()
                    }),
                    placement,
                    cell: Some(if sp.id == "find-familiar" {
                        [1, 2]
                    } else if sp.id == "find-steed" {
                        [4, 2]
                    } else {
                        [1, 5]
                    }),
                    choice,
                }
            };
            // «Кары» творятся сразу после попадания по этой цели.
            if matches!(
                sp.id.as_str(),
                "ensnaring-strike" | "searing-smite" | "shining-smite"
            ) {
                let mut w = t.lock();
                let hit = w.chat.iter().find(|e| {
                    matches!(&e.body, ChatBody::Strike { outcome }
                        if outcome.hit && outcome.source == caster && outcome.target == target)
                });
                let hit = hit.expect("было попадание").clone();
                w.chat.push_back(hit);
            }
            t.act(&player, msg);
            let msgs = seen(&mut rx, &player);
            if let Some(reason) = msgs.iter().find_map(|m| {
                if let ServerMsg::Denied { reason } = m {
                    Some(reason)
                } else {
                    None
                }
            }) {
                failures.push(format!("{} ({circle}): {reason}", sp.id));
                continue;
            }
            let w = t.lock();
            let after = w.characters.hero(0);
            let other = w.characters.hero(1);
            if in_combat {
                let token = w.scenes[0].tokens.iter().find(|t| t.id == caster).unwrap();
                let needs_concentration = sp.concentration
                    && !matches!(
                        (sp.id.as_str(), circle),
                        ("bestow-curse", 5..) | ("major-image", 4..)
                    );
                // Заклинатель в своей же области получает урон и может потерять
                // концентрацию по правилам.
                let self_hit = after.derived.hp < mage.derived.hp;
                if token.concentration.is_some() != needs_concentration
                    && !(needs_concentration && self_hit)
                {
                    failures.push(format!("{}: concentration", sp.id));
                }
                let cost = if sp.time.starts_with("Реакция") {
                    "reaction"
                } else if sp.time.starts_with("Бонусное") {
                    "bonus"
                } else {
                    "action"
                };
                if !w.combat.as_ref().unwrap().budgets[&caster]
                    .iter()
                    .any(|r| r.id == cost && r.left == 0)
                {
                    failures.push(format!("{}: {cost}", sp.id));
                }
                if matches!(sp.id.as_str(), "shield" | "divine-favor") {
                    assert!(token.effects.iter().any(|e| e.condition == sp.id));
                }
            }
            let mut expected = [0u8; 9];
            if sp.level > 0 && !ritual && !(summon && sp.ritual) {
                expected[usize::from(circle - 1)] = 1;
            }
            if after.sheet.slots_used != expected {
                failures.push(format!("{}: slots {:?}", sp.id, after.sheet.slots_used));
            }
            match sp.id.as_str() {
                "misty-step" => assert!(
                    w.scenes[0]
                        .tokens
                        .iter()
                        .any(|t| t.id == caster && (t.col, t.row) == (1, 5))
                ),
                "spare-the-dying" => assert_eq!(other.sheet.hp.life_status(), Some("Стабилен")),
                "power-word-kill" => assert_eq!(other.sheet.hp.life_status(), Some("Мёртв")),
                "power-word-heal" => assert_eq!(other.derived.hp, other.derived.hp_max),
                "knock" => {
                    let door = w.scenes[0].walls[0].door.as_ref().unwrap();
                    assert!(!door.locked && !door.open);
                    drop(w);
                    t.lock().scenes[0].walls.clear();
                }
                "divine-favor" => {
                    use rustforge_dnd5e::actions::{AttackChoice, BattleAction};
                    // A fixed base separates the radiant dice from weapon damage.
                    let mut armed = w.characters.hero(0);
                    armed.derived.attacks[0].name = "Меч".into();
                    armed.derived.attacks[0].ranged = false;
                    armed.derived.attacks[0].note.clear();
                    armed.derived.attacks[0].to_hit = 90;
                    armed.derived.attacks[0].damage = "3".into();
                    drop(w);
                    let mut landed = false;
                    for _ in 0..12 {
                        {
                            let mut w = t.lock();
                            w.characters[0] = armed.to_record().unwrap();
                            w.combat = Some(combat.clone());
                        }
                        t.act(
                            &player,
                            Dnd5eMsg::Battle {
                                action: Box::new(BattleAction::Attack {
                                    source: caster.clone(),
                                    target: target.clone(),
                                    attack: AttackChoice::Weapon(0),
                                }),
                            },
                        );
                        let messages = seen(&mut rx, &player);
                        assert!(!denied(&messages), "{messages:?}");
                        let w = t.lock();
                        let strike = w
                            .chat
                            .iter()
                            .rev()
                            .find_map(|e| match &e.body {
                                ChatBody::Strike { outcome } if outcome.source == caster => {
                                    Some(outcome)
                                }
                                _ => None,
                            })
                            .unwrap();
                        if strike.hit {
                            let expected = if strike.critical { 5..=11 } else { 4..=7 };
                            assert!(expected.contains(&strike.damage.unwrap()), "{strike:?}");
                            landed = true;
                            break;
                        }
                    }
                    assert!(landed);
                }
                "false-life" => {
                    assert!((6..=12).contains(&(after.sheet.hp.temp - 5 * u16::from(circle - 1))))
                }
                "magic-missile" => {
                    let n = u16::from(circle) + 1;
                    assert!((2..=5).contains(&(mage.derived.hp - after.derived.hp)));
                    assert!(
                        (initial.saturating_sub(5 * n)..=initial - 2 * n)
                            .contains(&other.derived.hp)
                    );
                }
                "bless" => assert!(
                    w.scenes[0]
                        .tokens
                        .iter()
                        .all(|t| t.effects.iter().any(|e| e.condition == "bless"))
                ),
                "bane" | "haste" | "shield-of-faith" | "barkskin" | "longstrider" | "heroism" => {
                    assert!(
                        w.scenes[0]
                            .tokens
                            .iter()
                            .any(|t| t.id == target
                                && t.effects.iter().any(|e| e.condition == sp.id))
                    )
                }
                "hold-person" | "hold-monster" => assert!(w.scenes[0].tokens.iter().any(|t| t.id
                    == target
                    && t.effects.iter().any(|e| e.condition == "paralyzed"))),
                "invisibility" | "greater-invisibility" => assert!(w.scenes[0].tokens.iter().any(
                    |t| t.id == target && t.effects.iter().any(|e| e.condition == "invisible")
                )),
                "minor-illusion" | "silent-image" | "major-image" => {
                    let source = w.token(&caster).unwrap();
                    let effect = source
                        .effects
                        .iter()
                        .find(|e| e.condition.starts_with("image:"))
                        .unwrap();
                    assert_eq!(
                        effect.until_round == u32::MAX,
                        sp.id == "major-image" && circle >= 4
                    );
                    let card = w.chat.back().unwrap().clone();
                    let key = effect.condition.clone();
                    let study = card
                        .buttons
                        .iter()
                        .find(|b| b.id.starts_with("study:"))
                        .unwrap()
                        .id
                        .clone();
                    let dispel = card
                        .buttons
                        .iter()
                        .find(|b| b.id.starts_with("dispel:"))
                        .unwrap()
                        .id
                        .clone();
                    drop(w);
                    let movement = |x| Dnd5eMsg::Battle {
                        action: Box::new(rustforge_dnd5e::actions::BattleAction::MoveImage {
                            source: caster.clone(),
                            key: key.clone(),
                            x,
                            y: 10.0,
                        }),
                    };
                    // An additional Magic action requires another turn.
                    t.act(&player, movement(10.0));
                    assert!(denied(&seen(&mut rx, &player)));
                    t.lock().combat = Some(combat.clone());
                    t.act(&player, movement(-10.0));
                    assert!(denied(&seen(&mut rx, &player)));
                    t.act(&player, movement(10.0));
                    assert_eq!(denied(&seen(&mut rx, &player)), sp.id == "minor-illusion");
                    if sp.id != "minor-illusion" {
                        let world = t.lock();
                        let images: std::collections::BTreeMap<String, PlacedArea> =
                            world.token(&caster).unwrap().system.get("images").unwrap();
                        assert_eq!(images[&key].x, 10.0);
                        assert_eq!(world.characters.hero(0).sheet.slots_used, expected);
                        assert!(
                            world.combat.as_ref().unwrap().budgets[&caster]
                                .iter()
                                .any(|r| r.id == "action" && r.left == 0)
                        );
                    }
                    t.act(
                        &player,
                        ClientMsg::ChatButton {
                            entry: card.id,
                            button: dispel.clone(),
                            tokens: vec![],
                        },
                    );
                    assert!(denied(&seen(&mut rx, &player)));
                    t.act(
                        MASTER_ID,
                        ClientMsg::ChatButton {
                            entry: card.id,
                            button: study,
                            tokens: vec![target.clone()],
                        },
                    );
                    assert!(matches!(
                        t.lock().chat.back().unwrap().body,
                        rustforge_protocol::ChatBody::Roll { .. }
                    ));
                    let hidden = t.snapshot(&player, None).chat.pop().unwrap();
                    assert!(matches!(
                        hidden.body,
                        rustforge_protocol::ChatBody::SecretRoll { label: None }
                    ));
                    assert!(hidden.buttons.is_empty());
                    t.act(
                        MASTER_ID,
                        ClientMsg::ChatButton {
                            entry: card.id,
                            button: dispel,
                            tokens: vec![],
                        },
                    );
                    assert!(
                        !t.lock()
                            .token(&caster)
                            .unwrap()
                            .effects
                            .iter()
                            .any(|e| e.condition.starts_with("image:"))
                    );
                }
                "polymorph" => {
                    let changed = w.token(&target).unwrap();
                    assert!(
                        changed
                            .effects
                            .iter()
                            .any(|e| e.condition == "polymorph:wolf")
                    );
                    let hp = hero::forms::beast("wolf").unwrap().hp;
                    assert_eq!(changed.resources["hp"].temp, hp);
                    drop(w);
                    t.act(
                        MASTER_ID,
                        ClientMsg::ChangeHp {
                            id: target.clone(),
                            change: rustforge_protocol::combat::HpChange::Damage(hp + 1),
                        },
                    );
                    let w = t.lock();
                    let reverted = w.token(&target).unwrap();
                    assert_eq!(reverted.resources["hp"].current, initial - 1);
                    assert_eq!(reverted.resources["hp"].temp, 0);
                    assert!(
                        reverted
                            .effects
                            .iter()
                            .all(|e| !e.condition.starts_with("polymorph:"))
                    );
                    assert!(w.token(&caster).unwrap().concentration.is_none());
                }
                "web" | "spike-growth" | "fog-cloud" | "darkness" | "silence" | "cloudkill"
                | "spirit-guardians" | "sleet-storm" | "stinking-cloud" => {
                    let area = w
                        .token(&caster)
                        .unwrap()
                        .concentration
                        .as_ref()
                        .unwrap()
                        .area
                        .as_ref()
                        .unwrap();
                    assert_eq!(area.label, sp.name);
                    assert_eq!(other.derived.hp, initial);
                    if sp.id == "fog-cloud" {
                        assert_eq!(area.feet, u16::from(circle) * 20);
                    }
                }
                "hex" | "hunters-mark" | "stoneskin" | "protection-from-poison" | "darkvision" => {
                    assert!(
                        w.token(&target)
                            .unwrap()
                            .effects
                            .iter()
                            .any(|e| e.condition == sp.id)
                    );
                    assert_eq!(other.derived.hp, initial);
                }
                _ if rustforge_dnd5e::casting::heals(sp) => {
                    assert!(other.derived.hp > initial, "{}", sp.id)
                }
                _ if summon => assert!(w.scenes[0].tokens.len() > tokens.len(), "{}", sp.id),
                _ if (action.aim == ActionAim::Area || action.aim == ActionAim::Token)
                    && !sp.attack
                    && sp.damage.is_some()
                    && other.derived.hp >= initial =>
                {
                    failures.push(format!("{} ({circle}): no damage", sp.id));
                }
                _ => (),
            }
        }
    }
    println!("{count} casts, {} spells", rules::srd().spells.len());
    assert_eq!(rules::srd().spells.len(), 339);
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn magic_survives_encounters_and_reload() {
    let (t, dir) = table();
    let scene = active(&t);
    let player = t.join("Маг", "", "x").unwrap().player.id;
    new_hero(&t, &player, "mage", CharacterStart::Random);
    let mut token = draft("Маг", Some(&player), false);
    token.character = Some("mage".into());
    create(&t, &scene, token);
    let mut mage = t.lock().characters.hero(0);
    mage.sheet.class = "wizard".into();
    mage.sheet.level = 20;
    mage.sheet.hp_rolls = vec![4; 19];
    mage.sheet.spells = vec!["invisibility".into(), "speak-with-dead".into()];
    mage.derived = hero::derive(&mage.sheet);
    t.lock().characters[0] = mage.to_record().unwrap();
    let caster = t.lock().scenes[0].tokens[0].id.clone();
    let mut rx = t.subscribe();
    let cast = |id: &str, level: &str| {
        t.act(
            &player,
            Dnd5eMsg::UseAction {
                hero: "mage".into(),
                action: format!("spell:{id}"),
                target: Some(caster.clone()),
                placement: None,
                cell: None,
                choice: Some(level.into()),
            },
        );
    };
    cast("speak-with-dead", "3");
    cast("invisibility", "2");
    let msgs = seen(&mut rx, &player);
    assert!(!denied(&msgs), "{msgs:?}");
    let time = |t: &Table| {
        t.lock().scenes[0].tokens[0]
            .concentration
            .as_ref()
            .map(|c| c.until_round)
    };
    assert_eq!(time(&t), Some(601));
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    t.act(MASTER_ID, ClientMsg::NextTurn);
    assert_eq!(t.lock().combat.as_ref().unwrap().round, 2);
    t.act(MASTER_ID, ClientMsg::EndCombat);
    assert_eq!(time(&t), Some(600));
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(time(&t), Some(600));
    let card = t
        .lock()
        .chat
        .iter()
        .find(|e| e.buttons.iter().any(|b| b.id == "spell-question:5"))
        .unwrap()
        .id;
    let count = || ClientMsg::ChatButton {
        entry: card,
        button: "spell-question:5".into(),
        tokens: vec![],
    };
    t.act(&player, count());
    t.act(MASTER_ID, count());
    t.act(MASTER_ID, count());
    assert!(
        t.lock()
            .chat
            .iter()
            .any(|e| e.id == card && e.buttons.iter().any(|b| b.id == "spell-question:4"))
    );
    let advance = |actor: &str, minutes: u32| {
        let mut calendar = t.snapshot(MASTER_ID, None).content.calendar;
        calendar.minute += minutes;
        t.act(
            actor,
            ClientMsg::Travel {
                action: Box::new(rustforge_protocol::travel::TravelAction::SetCalendar {
                    scene: scene.clone(),
                    calendar,
                }),
            },
        );
    };
    advance(&player, 10);
    assert_eq!(time(&t), Some(600));
    advance(MASTER_ID, 59);
    assert_eq!(time(&t), Some(10));
    advance(MASTER_ID, 1);
    assert_eq!(time(&t), None);
    assert!(t.lock().scenes[0].tokens[0].effects.is_empty());
}

#[test]
fn shield_is_decided_by_defender_before_damage() {
    use rustforge_dnd5e::actions::{AttackChoice, BattleAction};
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Защитник", "", "x").unwrap().player.id;
    let other = t.join("Зритель", "", "x").unwrap().player.id;
    new_hero(&t, &player, "mage", CharacterStart::Random);
    let mut mage = t.lock().characters.hero(0);
    mage.sheet.class = "wizard".into();
    mage.sheet.level = 5;
    mage.sheet.hp_rolls = vec![4; 4];
    mage.sheet.spells = vec!["shield".into()];
    mage.sheet.background_feat.spells.clear();
    mage.sheet.feats.clear();
    mage.sheet.species = "human".into();
    mage.derived = hero::derive(&mage.sheet);
    let before = mage.derived.hp;
    t.lock().characters[0] = mage.to_record().unwrap();
    let mut target = draft("Защитник", Some(&player), false);
    target.character = Some("mage".into());
    target.col = 2;
    let mut attacker = draft("Бандит", None, false);
    attacker.stat = Some("bandit".into());
    for (id, token) in [("attacker", attacker), ("target", target)] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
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
    let mut rx = t.subscribe();
    let mut pending = None;
    for _ in 0..60 {
        t.act(
            MASTER_ID,
            Dnd5eMsg::Battle {
                action: Box::new(BattleAction::Attack {
                    source: "attacker".into(),
                    target: "target".into(),
                    attack: AttackChoice::Monster("Скимитар".into()),
                }),
            },
        );
        let w = t.lock();
        if let Some(e) = w
            .chat
            .iter()
            .find(|e| e.buttons.iter().any(|b| b.id.starts_with("react-shield:")))
        {
            pending = Some(e.clone());
            break;
        }
    }
    let card = pending.expect("Ожидается реакция Щит");
    assert_eq!(t.lock().characters.hero(0).derived.hp, before);
    let shield = || ClientMsg::ChatButton {
        entry: card.id,
        button: card.buttons[0].id.clone(),
        tokens: vec![],
    };
    t.act(&other, shield());
    assert!(denied(&seen(&mut rx, &other)));
    t.act(MASTER_ID, ClientMsg::NextTurn);
    assert!(denied(&seen(&mut rx, MASTER_ID)));
    t.act(&player, shield());
    let w = t.lock();
    assert_eq!(w.characters.hero(0).sheet.slots_used[0], 1);
    assert!(
        w.token("target")
            .unwrap()
            .effects
            .iter()
            .any(|e| e.condition == "shield")
    );
    assert!(
        w.combat
            .as_ref()
            .unwrap()
            .resources("target")
            .iter()
            .any(|r| r.id == "reaction" && r.left == 0)
    );
    let hp = w.characters.hero(0).derived.hp;
    assert!(
        w.chat
            .iter()
            .find(|e| e.id == card.id)
            .unwrap()
            .buttons
            .is_empty()
    );
    drop(w);
    t.act(&player, shield());
    assert_eq!(t.lock().characters.hero(0).derived.hp, hp);
}

#[test]
fn mage_hand_moves_loot_and_respects_locks_and_range() {
    use rustforge_dnd5e::economy::Chest;
    use rustforge_protocol::vision::{Door, WallDraft};
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Маг", "", "hand").unwrap().player.id;
    new_hero(&t, &player, "mage", CharacterStart::Random);
    let mut mage = t.lock().characters.hero(0);
    mage.sheet.class = "wizard".into();
    mage.sheet.cantrips = vec!["mage-hand".into()];
    mage.derived = hero::derive(&mage.sheet);
    t.lock().characters[0] = mage.to_record().unwrap();
    let mut token = draft("Маг", Some(&player), false);
    token.character = Some("mage".into());
    create(&t, &scene, token);
    let id = t.lock().scenes[0].tokens[0].id.clone();
    let grid = t.lock().scenes[0].scene.grid.clone();
    let (x, y) = rustforge_system_api::grid::cell_center(&grid, 4, 1, 1);
    let corner = grid.size as f32 / 2.;
    t.act(
        MASTER_ID,
        ClientMsg::CreateWall {
            scene_id: scene.clone(),
            id: Some("door".into()),
            wall: WallDraft {
                x1: x + corner,
                x2: x + corner,
                y1: y - corner,
                y2: y + corner,
                blocks: Default::default(),
                door: Some(Door {
                    locked: false,
                    secret: false,
                    open: false,
                }),
            },
        },
    );
    let econ = |action| {
        t.act(
            MASTER_ID,
            Dnd5eMsg::Economy {
                action: Box::new(action),
            },
        )
    };
    econ(EconomyAction::CreateChest {
        id: Some("box".into()),
        scene: scene.clone(),
        x,
        y,
    });
    let lock = |locked| {
        econ(EconomyAction::SetChest {
            chest: "box".into(),
            name: "Сундук".into(),
            locked,
            hidden: false,
        })
    };
    lock(true);
    econ(EconomyAction::SetLoot {
        chest: "box".into(),
        article: "item/halberd".into(),
        quantity: 1,
    });
    let mut rx = t.subscribe();
    let mut act = |col, cmd: &str, ok| {
        t.act(
            &player,
            Dnd5eMsg::UseAction {
                hero: "mage".into(),
                action: "spell:mage-hand".into(),
                target: None,
                placement: None,
                cell: Some([col, 1]),
                choice: Some(cmd.into()),
            },
        );
        let messages = seen(&mut rx, &player);
        assert_eq!(!denied(&messages), ok, "{cmd} {messages:?}");
    };
    act(9, "{}", false);
    act(5, "{}", false);
    act(4, r#"{"door":"door"}"#, true);
    assert!(t.lock().scenes[0].walls[0].door.as_ref().unwrap().open);
    act(4, r#"{"guide":true,"chest":"box"}"#, false);
    lock(false);
    act(4, r#"{"guide":true,"chest":"box"}"#, true);
    act(
        4,
        r#"{"guide":true,"chest":"box","article":"item/halberd"}"#,
        true,
    );
    act(2, r#"{"guide":true,"drop":true}"#, true);
    let bag = || {
        t.lock().scenes[0]
            .objects
            .iter()
            .find(|o| o.id != "box")
            .unwrap()
            .clone()
    };
    assert_eq!(
        bag().system.get::<Chest>("chest").unwrap().loot[0].quantity,
        1
    );
    assert_eq!(bag().x + bag().w / 2., x - 2. * grid.size as f32);
    act(7, "{}", true);
    t.act(
        &player,
        ClientMsg::MoveToken {
            id: id.clone(),
            col: 0,
            row: 1,
        },
    );
    assert_eq!(t.lock().token(&id).unwrap().col, 0);
    assert!(
        !t.lock()
            .token(&id)
            .unwrap()
            .effects
            .iter()
            .any(|e| e.condition == "mage-hand")
    );
    act(2, r#"{"guide":true}"#, false);
}

#[test]
fn sleeper_is_shaken_awake_by_a_neighbours_action() {
    use rustforge_protocol::combat::{Concentration, TimedEffect};
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Будильник", "", "x").unwrap().player.id;
    new_hero(&t, &player, "hero", CharacterStart::Random);
    let mut friend = draft("Друг", Some(&player), false);
    friend.character = Some("hero".into());
    friend.col = 0;
    let mut sleeper = draft("Соня", None, false);
    sleeper.col = 3;
    let mut caster = draft("Колдун", None, false);
    caster.col = 8;
    for (id, token) in [("friend", friend), ("sleeper", sleeper), ("caster", caster)] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
            },
        );
    }
    let asleep = TimedEffect {
        condition: "unconscious".into(),
        until_round: 10,
        source: Some("caster".into()),
        drops_temp_hp: false,
        spell: None,
        circle: 0,
    };
    {
        let mut w = t.lock();
        let (si, ci) = w.find_token("caster").unwrap();
        w.scenes[si].tokens[ci].concentration = Some(Concentration {
            area: None,
            traits: Default::default(),
            spell: rules::spell("sleep").unwrap().name.clone(),
            until_round: 10,
            level: 1,
        });
        let (si, ti) = w.find_token("sleeper").unwrap();
        w.scenes[si].tokens[ti].effects.push(asleep.clone());
    }
    let wake = |target: &str| Dnd5eMsg::UseAction {
        hero: "hero".into(),
        action: "wake:".into(),
        target: Some(target.into()),
        placement: None,
        cell: None,
        choice: None,
    };
    let mut rx = t.subscribe();
    // Далеко — нельзя; рядом — спящий просыпается.
    t.act(&player, wake("sleeper"));
    assert!(
        denied(&seen(&mut rx, &player)),
        "растолкать можно только рядом"
    );
    {
        let mut w = t.lock();
        let (si, ti) = w.find_token("friend").unwrap();
        w.scenes[si].tokens[ti].col = 2;
    }
    t.act(&player, wake("caster"));
    assert!(denied(&seen(&mut rx, &player)), "не спит — будить некого");
    t.act(&player, wake("sleeper"));
    let msgs = seen(&mut rx, &player);
    assert!(!denied(&msgs), "{msgs:?}");
    assert!(!t.lock().token("sleeper").unwrap().effects.contains(&asleep));
    // В бою это действие: второе за ход нельзя.
    t.lock()
        .scenes
        .iter_mut()
        .flat_map(|s| s.tokens.iter_mut())
        .find(|x| x.id == "sleeper")
        .unwrap()
        .effects
        .push(asleep.clone());
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene,
            group: false,
            surprised: Vec::new(),
        },
    );
    seen(&mut rx, MASTER_ID);
    t.act(MASTER_ID, wake("sleeper"));
    assert!(!denied(&seen(&mut rx, MASTER_ID)));
    t.lock()
        .scenes
        .iter_mut()
        .flat_map(|s| s.tokens.iter_mut())
        .find(|x| x.id == "sleeper")
        .unwrap()
        .effects
        .push(asleep);
    t.act(MASTER_ID, wake("sleeper"));
    assert!(
        denied(&seen(&mut rx, MASTER_ID)),
        "второго действия за ход нет"
    );
}

/// Зоны действуют при входе, в начале и в конце хода — не чаще раза за ход.
#[test]
fn spell_zones_act_on_entry_and_turns() {
    use rustforge_protocol::combat::{Concentration, PlacedArea, TokenHp};
    use rustforge_protocol::wiki::AreaShape;
    let (t, _dir) = table();
    let scene = active(&t);
    let player = t.join("Друид", "", "x").unwrap().player.id;
    new_hero(&t, &player, "mage", CharacterStart::Random);
    {
        let mut w = t.lock();
        let mut mage = w.characters.hero(0);
        mage.sheet.class = "wizard".into();
        mage.sheet.level = 9;
        mage.derived = hero::derive(&mage.sheet);
        w.characters[0] = mage.to_record().unwrap();
    }
    let mut caster = draft("Маг", Some(&player), false);
    caster.character = Some("mage".into());
    caster.col = 0;
    let mut goblin = draft("Гоблин", None, false);
    goblin.col = 6;
    goblin.resources.insert(
        "hp".into(),
        TokenHp {
            current: 300,
            max: 300,
            temp: 0,
        },
    );
    let mut ally = draft("Союзник", None, false);
    ally.col = 0;
    ally.row = 4;
    ally.resources = goblin.resources.clone();
    for (id, token) in [("caster", caster), ("goblin", goblin), ("ally", ally)] {
        t.act(
            MASTER_ID,
            ClientMsg::CreateToken {
                scene_id: scene.clone(),
                id: Some(id.into()),
                token,
            },
        );
    }
    let at = |w: &rustforge_system_api::World, col: i32, row: i32| {
        let g = &w.scenes[0].scene.grid;
        let s = g.size as f32;
        (
            g.offset_x + s * (col as f32 + 0.5),
            g.offset_y + s * (row as f32 + 0.5),
        )
    };
    let focus = |w: &mut rustforge_system_api::World, id: &str, shape, feet, p: (f32, f32)| {
        let (si, ci) = w.find_token("caster").unwrap();
        w.scenes[si].tokens[ci].concentration = Some(Concentration {
            area: Some(PlacedArea {
                shape,
                feet,
                label: rules::spell(id).unwrap().name.clone(),
                x: p.0,
                y: p.1,
                tx: p.0 + 1.0,
                ty: p.1,
                more: None,
                follow: None,
            }),
            traits: Default::default(),
            spell: rules::spell(id).unwrap().name.clone(),
            until_round: 100,
            level: 2,
        });
    };
    let hp = |t: &Table, id: &str| t.lock().token(id).unwrap().resources["hp"].current;
    t.act(
        MASTER_ID,
        ClientMsg::StartCombat {
            scene_id: scene.clone(),
            group: false,
            surprised: Vec::new(),
        },
    );
    {
        let mut w = t.lock();
        let p = at(&w, 3, 1);
        focus(&mut w, "moonbeam", AreaShape::Cylinder, 5, p);
        let combat = w.combat.as_mut().unwrap();
        combat.turn = combat
            .order
            .iter()
            .position(|e| e.token == "goblin")
            .unwrap();
    }
    // Вход в «Лунный луч» — спасбросок и урон излучением (минимум половина).
    t.act(
        MASTER_ID,
        ClientMsg::MoveToken {
            id: "goblin".into(),
            col: 3,
            row: 1,
        },
    );
    let entered = hp(&t, "goblin");
    assert!(entered < 300, "вход в луч наносит урон");
    // Конец того же хода в луче: спасбросок уже был в этом ходу.
    t.act(MASTER_ID, ClientMsg::NextTurn);
    assert_eq!(hp(&t, "goblin"), entered, "не чаще раза за ход");
    assert!(
        t.lock()
            .token("goblin")
            .unwrap()
            .effects
            .iter()
            .all(|e| e.condition != "zone-mark"),
        "отметки хода снимаются при смене хода"
    );
    // «Облако убийства»: урон в начале хода существа в облаке.
    {
        let mut w = t.lock();
        let p = at(&w, 3, 1);
        focus(&mut w, "cloudkill", AreaShape::Sphere, 20, p);
        let combat = w.combat.as_mut().unwrap();
        let goblin = combat
            .order
            .iter()
            .position(|e| e.token == "goblin")
            .unwrap();
        combat.turn = (goblin + combat.order.len() - 1) % combat.order.len();
        if combat.current() == Some("caster") {
            // Облако дрейфует в начале хода мага — ходит кто-то другой.
            let n = combat.order.len();
            combat.order.swap(combat.turn, (combat.turn + 2) % n);
        }
    }
    let before = hp(&t, "goblin");
    t.act(MASTER_ID, ClientMsg::NextTurn);
    assert_eq!(t.lock().combat.as_ref().unwrap().current(), Some("goblin"));
    assert!(
        hp(&t, "goblin") < before,
        "начало хода в облаке — урон ядом"
    );
    // «Духовные стражи»: эманация идёт за магом и щадит героев.
    {
        let mut w = t.lock();
        let p = at(&w, 0, 1);
        focus(&mut w, "spirit-guardians", AreaShape::Sphere, 15, p);
        // Гоблин в 20 фт: шаг мага на 5 фт вводит его в эманацию.
        let (si, gi) = w.find_token("goblin").unwrap();
        let goblin = &mut w.scenes[si].tokens[gi];
        goblin.col = 4;
        goblin.effects.clear();
        let combat = w.combat.as_mut().unwrap();
        combat.turn = combat
            .order
            .iter()
            .position(|e| e.token == "caster")
            .unwrap();
    }
    let before = hp(&t, "goblin");
    let ally_before = hp(&t, "ally");
    t.act(
        MASTER_ID,
        ClientMsg::MoveToken {
            id: "caster".into(),
            col: 1,
            row: 1,
        },
    );
    let w = t.lock();
    let area = w
        .token("caster")
        .unwrap()
        .concentration
        .as_ref()
        .unwrap()
        .area
        .clone()
        .unwrap();
    assert_eq!((area.x, area.y), at(&w, 1, 1), "эманация движется с магом");
    drop(w);
    assert!(hp(&t, "goblin") < before, "эманация накрыла гоблина");
    assert_eq!(hp(&t, "ally"), ally_before, "союзник вне эманации");
}
