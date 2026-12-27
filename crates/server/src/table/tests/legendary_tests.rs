//! «Легендарные действия»: одно после каждого чужого хода, пока мастер не
//! решит — ход не передаётся.

use super::automation_tests::{allowed, foe, mage, plain, put};
use super::*;
use rustforge_dnd5e::actions::{BattleAction, LegendaryInfo};
use rustforge_protocol::Token;
use rustforge_protocol::combat::{CombatPrompt, PlacedArea, StrikeOutcome, TokenHp};
use rustforge_protocol::wiki::AreaShape;

const HP: u16 = 9000;
const LEAP: &str = "Прыжок";

/// Маг игрока «caster» 5:5 и боссы по вызову `boss`.
struct Stage {
    t: Arc<Table>,
    _dir: tempfile::TempDir,
    scene: String,
    player: String,
}

fn stage(spells: &[&str]) -> Stage {
    let (t, dir, scene, player) = mage(spells);
    {
        let mut w = t.lock();
        // Хиты героя считает лист; временных хватит на любой удар.
        let mut hero = w.characters.hero(0);
        plain(&mut hero, "wizard");
        hero.sheet.hp.temp = HP;
        w.characters[0] = hero.to_record().unwrap();
        let (s, i) = w.find_token("caster").unwrap();
        let hp = w.scenes[s].tokens[i].resources.get_mut("hp").unwrap();
        hp.temp = HP;
    }
    Stage {
        t,
        _dir: dir,
        scene,
        player,
    }
}

fn point(col: i32, row: i32) -> PlacedArea {
    let (x, y) = (col as f32 * 70. + 35., row as f32 * 70. + 35.);
    PlacedArea {
        shape: AreaShape::Sphere,
        feet: 5,
        label: String::new(),
        x,
        y,
        tx: x,
        ty: y,
        more: None,
        follow: None,
    }
}

fn battle(action: BattleAction) -> Dnd5eMsg {
    Dnd5eMsg::Battle {
        action: Box::new(action),
    }
}

fn act(token: &str, name: &str) -> BattleAction {
    BattleAction::Legendary {
        token: token.into(),
        name: name.into(),
        target: None,
        attack: None,
        placement: None,
        preview: None,
        cell: None,
    }
}

fn at(token: &str, name: &str, goal: &str) -> Dnd5eMsg {
    let mut a = act(token, name);
    if let BattleAction::Legendary { target, .. } = &mut a {
        *target = Some(goal.into());
    }
    battle(a)
}

fn over(token: &str, name: &str, area: PlacedArea) -> Dnd5eMsg {
    let mut a = act(token, name);
    if let BattleAction::Legendary { placement, .. } = &mut a {
        *placement = Some(area);
    }
    battle(a)
}

fn to(token: &str, name: &str, place: [i32; 2]) -> Dnd5eMsg {
    let mut a = act(token, name);
    if let BattleAction::Legendary { cell, .. } = &mut a {
        *cell = Some(place);
    }
    battle(a)
}

impl Stage {
    fn boss(&self, id: &str, stat: &str, col: i32, row: i32) {
        let mut d = draft(id, None, false);
        d.stat = Some(stat.into());
        (d.col, d.row) = (col, row);
        let hp = TokenHp {
            current: HP,
            max: HP,
            temp: 0,
        };
        d.resources.insert("hp".into(), hp);
        put(&self.t, &self.scene, id, d);
    }

    /// Начать бой в заданном порядке; ходит первый.
    fn start(&self, order: &[&str]) {
        self.t.act(
            MASTER_ID,
            ClientMsg::StartCombat {
                scene_id: self.scene.clone(),
                group: false,
                surprised: Vec::new(),
            },
        );
        for (i, id) in order.iter().enumerate() {
            let msg = ClientMsg::SetInitiative {
                token: (*id).into(),
                value: 50 - i as i32,
            };
            allowed(&self.t, MASTER_ID, msg);
        }
        self.t.lock().combat.as_mut().unwrap().turn = 0;
        assert_eq!(self.current(), order[0]);
    }

    fn current(&self) -> String {
        let w = self.t.lock();
        w.combat.as_ref().unwrap().current().unwrap().to_owned()
    }

    fn next(&self) {
        allowed(&self.t, MASTER_ID, ClientMsg::NextTurn);
    }

    /// Ходы идут, карточки пропускаются.
    fn until(&self, id: &str) {
        for _ in 0..20 {
            if self.asked().is_some() {
                self.answer("pass");
            } else if self.current() == id {
                return;
            } else {
                self.next();
            }
        }
        panic!("ход не дошёл до {id}");
    }

    fn prompt(&self, who: &str) -> Option<CombatPrompt> {
        self.t.snapshot(who, None).prompt
    }

    /// Кого из боссов сейчас спрашивают о легендарном действии.
    fn asked(&self) -> Option<String> {
        self.prompt(MASTER_ID)
            .filter(|p| p.kind.as_deref() == Some("legendary"))
            .map(|p| p.token)
    }

    fn answer(&self, option: &str) {
        let p = self.prompt(MASTER_ID).expect("карточка открыта");
        let msg = ClientMsg::AnswerPrompt {
            id: p.id,
            option: option.into(),
        };
        allowed(&self.t, MASTER_ID, msg);
    }

    fn ok(&self, msg: impl Into<ClientMsg>) {
        allowed(&self.t, MASTER_ID, msg);
    }

    fn no(&self, who: &str, msg: impl Into<ClientMsg>) -> String {
        let mut rx = self.t.subscribe();
        self.t.act(who, msg);
        seen(&mut rx, who)
            .iter()
            .find_map(|m| match m {
                ServerMsg::Denied { reason } => Some(reason.clone()),
                _ => None,
            })
            .expect("сервер должен отказать")
    }

    fn info(&self, who: &str, id: &str) -> Option<LegendaryInfo> {
        let mut rx = self.t.subscribe();
        self.t.act(who, Dnd5eMsg::TokenDefense { token: id.into() });
        seen(&mut rx, who).iter().find_map(|m| match m {
            ServerMsg::System(v) => {
                let v = v.get("defense")?.get("legendary")?;
                serde_json::from_value(v.clone()).ok()
            }
            _ => None,
        })
    }

    fn left(&self, id: &str) -> u8 {
        self.info(MASTER_ID, id).expect("легендарное существо").left
    }

    fn token(&self, id: &str) -> Token {
        self.t.lock().token(id).unwrap().clone()
    }

    fn cell(&self, id: &str) -> [i32; 2] {
        let t = self.token(id);
        [t.col, t.row]
    }

    fn lost(&self, id: &str) -> u16 {
        let hp = self.token(id).resource("hp").unwrap();
        HP - if id == "caster" { hp.temp } else { hp.current }
    }

    fn walk(&self, id: &str, col: i32, row: i32) -> ClientMsg {
        ClientMsg::MoveToken {
            id: id.into(),
            col,
            row,
        }
    }

    fn strikes(&self) -> Vec<StrikeOutcome> {
        let w = self.t.lock();
        w.chat
            .iter()
            .filter_map(|e| match &e.body {
                ChatBody::Strike { outcome } => Some((**outcome).clone()),
                _ => None,
            })
            .collect()
    }

    fn log(&self, word: &str) -> Option<(Audience, String)> {
        let w = self.t.lock();
        w.chat.iter().rev().find_map(|e| match &e.body {
            ChatBody::Text { text } if text.contains(word) => {
                Some((e.audience.clone(), text.clone()))
            }
            _ => None,
        })
    }
}

/// Карточка держит бой: ход не передаётся, пока мастер не решит. Игрок её
/// не видит и в промежутке не действует.
#[test]
fn the_card_holds_the_turn() {
    let s = stage(&["fire-bolt"]);
    s.boss("boss", "adult-red-dragon", 10, 5);
    foe(&s.t, &s.scene, "last", 15, 15);
    s.start(&["caster", "last", "boss"]);
    allowed(&s.t, &s.player, ClientMsg::NextTurn);
    assert_eq!(s.current(), "caster", "ход держит карточка");
    let p = s.prompt(MASTER_ID).unwrap();
    assert_eq!(p.kind.as_deref(), Some("legendary"));
    assert_eq!((p.token.as_str(), p.seconds), ("boss", None));
    assert!(p.text.contains("Маг"), "{}", p.text);
    assert!(s.prompt(&s.player).is_none());
    for who in [MASTER_ID, &s.player] {
        s.no(who, ClientMsg::NextTurn);
        s.no(who, s.walk("caster", 6, 5));
    }
    s.answer("pass");
    assert_eq!((s.current().as_str(), s.left("boss")), ("last", 3));
    assert!(s.prompt(MASTER_ID).is_none());
    // После хода «last» — снова: одно действие за каждый чужой ход.
    s.next();
    assert_eq!(s.asked().as_deref(), Some("boss"));
    s.answer("pass");
    assert_eq!(s.current(), "boss");
    // После своего хода босс не вмешивается.
    s.next();
    assert_eq!(s.current(), "caster");
    assert!(s.asked().is_none());
}

/// Атака: сервер бросает сам, тратит действие и передаёт ход.
#[test]
fn a_strike_spends_one_and_passes_the_turn() {
    let s = stage(&[]);
    s.boss("boss", "adult-blue-dragon", 7, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    // Не достаёт — карточка и запас на месте.
    s.no(MASTER_ID, at("boss", "Удар хвостом", "last"));
    assert_eq!(s.asked().as_deref(), Some("boss"));
    assert_eq!(s.left("boss"), 3);
    s.no(&s.player, at("boss", "Удар хвостом", "caster"));
    s.ok(at("boss", "Удар хвостом", "caster"));
    assert_eq!((s.current().as_str(), s.left("boss")), ("last", 2));
    let hits = s.strikes();
    assert_eq!(hits.len(), 1);
    let why = hits[0].reason.clone().unwrap_or_default();
    assert!(why.contains("Легендарное действие"), "{why}");
    assert!(!why.contains("Вне хода"), "{why}");
    // Без карточки действие не совершить.
    s.no(MASTER_ID, at("boss", "Удар хвостом", "caster"));
}

/// Запас полон в начале своего хода; запись — только мастеру.
#[test]
fn uses_return_at_the_start_of_its_own_turn() {
    let s = stage(&[]);
    s.boss("boss", "adult-blue-dragon", 7, 5);
    s.start(&["caster", "boss"]);
    for _ in 0..2 {
        s.until("caster");
        s.next();
        s.ok(at("boss", "Удар хвостом", "caster"));
        assert_eq!(s.current(), "boss");
        assert_eq!(s.left("boss"), 3);
    }
    let (who, text) = s.log("восстановлены").expect("запись о запасе");
    assert_eq!(who, Audience::Master, "{text}");
}

/// Три действия — и больше не спрашивают.
#[test]
fn an_empty_pool_is_not_asked() {
    let s = stage(&[]);
    s.boss("boss", "adult-blue-dragon", 7, 5);
    for (i, id) in ["a", "b", "c"].iter().enumerate() {
        foe(&s.t, &s.scene, id, 20, 3 + i as i32);
    }
    s.start(&["caster", "a", "b", "c", "boss"]);
    for left in [2, 1, 0] {
        s.next();
        s.ok(at("boss", "Удар хвостом", "caster"));
        assert_eq!(s.left("boss"), left);
    }
    assert_eq!(s.current(), "c");
    s.next();
    assert_eq!(s.current(), "boss");
}

/// «Не может совершить снова до начала своего следующего хода».
#[test]
fn some_actions_work_once_until_its_turn() {
    let s = stage(&[]);
    s.boss("boss", "adult-white-dragon", 12, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    let burst = || over("boss", "Ледяной взрыв", point(5, 5));
    // До первого проваленного спасброска.
    for _ in 0..60 {
        s.until("caster");
        s.next();
        s.ok(burst());
        if s.lost("caster") > 0 {
            break;
        }
    }
    assert!((2..=12).contains(&s.lost("caster")), "{}", s.lost("caster"));
    let slow = s.token("caster");
    assert!(slow.effects.iter().any(|e| e.condition == "speed-zero"));
    let (who, text) = s.log("Ледяной взрыв").unwrap();
    assert_eq!(who, Audience::Public);
    assert!(text.contains("Легендарное действие"), "{text}");
    s.next();
    assert_eq!(s.asked().as_deref(), Some("boss"));
    let info = s.info(MASTER_ID, "boss").unwrap();
    let refusal = |name: &str| {
        let a = info.actions.iter().find(|a| a.name == name).unwrap();
        a.refusal.clone()
    };
    assert!(
        refusal("Ледяной взрыв")
            .unwrap()
            .contains("следующего хода")
    );
    assert_eq!(refusal(LEAP), None);
    s.no(MASTER_ID, burst());
    s.until("caster");
    s.next();
    s.ok(burst());
}

/// Прыжок: половина скорости вне хода, затем атака; атака кончает действие.
#[test]
fn a_leap_moves_and_then_strikes() {
    let s = stage(&[]);
    s.boss("boss", "adult-red-dragon", 11, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    s.ok(battle(act("boss", LEAP)));
    assert_eq!(s.current(), "caster", "ход ждёт конца прыжка");
    assert_eq!(s.left("boss"), 2);
    let view = s.t.lock().combat_view(true).unwrap();
    assert_eq!(view.loose.as_deref(), Some("boss"));
    s.no(MASTER_ID, ClientMsg::NextTurn);
    s.no(MASTER_ID, s.walk("caster", 5, 6));
    s.no(&s.player, s.walk("caster", 5, 6));
    // Половина от 40 фт — четыре клетки.
    s.no(MASTER_ID, s.walk("boss", 6, 5));
    s.ok(s.walk("boss", 7, 5));
    assert_eq!(s.current(), "caster", "атака ещё впереди");
    s.ok(battle(BattleAction::LegendaryStrike {
        token: "boss".into(),
        target: "caster".into(),
        attack: "Разрыв".into(),
    }));
    assert_eq!(s.strikes().len(), 1);
    assert_eq!((s.current().as_str(), s.left("boss")), ("last", 2));
    let (who, text) = s.log(LEAP).unwrap();
    assert_eq!(who, Audience::Public, "{text}");
}

/// От атаки после прыжка можно отказаться: «Закончить».
#[test]
fn a_leap_may_end_without_a_strike() {
    let s = stage(&[]);
    s.boss("boss", "adult-red-dragon", 11, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    s.ok(battle(act("boss", LEAP)));
    s.ok(battle(BattleAction::EndMove {
        token: "boss".into(),
    }));
    assert_eq!((s.current().as_str(), s.left("boss")), ("last", 2));
    assert!(s.strikes().is_empty());
}

/// Прыжок мимо героя провоцирует атаку, и после ответа переход и атака
/// продолжаются.
#[test]
fn a_leap_provokes_and_goes_on() {
    let s = stage(&[]);
    {
        let mut w = s.t.lock();
        let mut hero = w.characters.hero(0);
        hero.sheet.inventory.clear();
        hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
        w.characters[0] = hero.to_record().unwrap();
    }
    s.boss("boss", "adult-red-dragon", 6, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    s.ok(battle(act("boss", LEAP)));
    s.ok(s.walk("boss", 9, 5));
    let p = s.prompt(&s.player).expect("уход провоцирует");
    assert_eq!(p.token, "caster");
    let msg = ClientMsg::AnswerPrompt {
        id: p.id,
        option: "pass".into(),
    };
    allowed(&s.t, &s.player, msg);
    assert_eq!(s.cell("boss"), [9, 5]);
    assert_eq!(s.current(), "caster");
    let view = s.t.lock().combat_view(true).unwrap();
    assert_eq!(view.loose.as_deref(), Some("boss"));
}

/// Заклинание сервер объявляет: герой может ответить «Контрзаклинанием».
#[test]
fn a_spell_is_declared_and_may_be_countered() {
    let s = stage(&["counterspell"]);
    s.boss("boss", "adult-red-dragon", 10, 5);
    s.boss("other", "adult-red-dragon", 10, 12);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss", "other"]);
    s.next();
    s.ok(battle(act("boss", "Огненные лучи")));
    let (who, text) = s.log("Огненные лучи").unwrap();
    assert_eq!(who, Audience::Public);
    assert!(text.contains("Палящий луч"), "{text}");
    // Сначала отвечает герой, потом решают за второго дракона.
    let p = s.prompt(&s.player).expect("можно сорвать");
    assert_eq!(p.token, "caster");
    let msg = ClientMsg::AnswerPrompt {
        id: p.id,
        option: "pass".into(),
    };
    allowed(&s.t, &s.player, msg);
    assert_eq!(s.asked().as_deref(), Some("other"));
    s.answer("pass");
    assert_eq!((s.current().as_str(), s.left("boss")), ("last", 2));
}

/// Без сознания и «не спрашивать» — карточки нет.
#[test]
fn a_helpless_or_muted_boss_is_not_asked() {
    let s = stage(&[]);
    s.boss("boss", "adult-red-dragon", 10, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    let state = |on: bool| ClientMsg::SetCondition {
        id: "boss".into(),
        condition: "incapacitated".into(),
        on,
    };
    s.ok(state(true));
    let info = s.info(MASTER_ID, "boss").unwrap();
    assert!(info.blocked.is_some());
    s.next();
    assert_eq!(s.current(), "last");
    s.ok(state(false));
    s.next();
    assert_eq!(s.asked().as_deref(), Some("boss"));
    s.answer("mute");
    assert_eq!(s.current(), "boss");
    s.next();
    assert_eq!(s.current(), "caster");
    // Со своего хода босса спрашивают снова.
    s.next();
    s.answer("mute");
    s.next();
    assert_eq!(s.current(), "boss", "до своего хода больше не спрашивают");
}

/// В логове: четыре действия и четвёртое сопротивление. Правит мастер.
#[test]
fn the_lair_gives_one_more() {
    let s = stage(&[]);
    s.boss("boss", "adult-red-dragon", 10, 5);
    s.boss("horse", "unicorn", 15, 5);
    s.start(&["caster", "boss", "horse"]);
    let lair = |id: &str, on: bool| {
        battle(BattleAction::Lair {
            token: id.into(),
            on,
        })
    };
    s.no(&s.player, lair("boss", true));
    s.no(MASTER_ID, lair("horse", true));
    assert_eq!(s.info(MASTER_ID, "horse").unwrap().lair, None);
    assert_eq!(s.info(MASTER_ID, "boss").unwrap().lair, Some(false));
    s.ok(lair("boss", true));
    let info = s.info(MASTER_ID, "boss").unwrap();
    assert_eq!((info.left, info.max, info.lair), (4, 4, Some(true)));
    let set = |left: u8| {
        battle(BattleAction::SetUses {
            token: "boss".into(),
            ability: "legendary".into(),
            left,
        })
    };
    s.ok(set(1));
    assert_eq!(s.left("boss"), 1);
    s.no(MASTER_ID, set(5));
    s.no(&s.player, set(4));
    s.ok(lair("boss", false));
    assert_eq!(s.left("boss"), 0);
}

/// Запас, логово и пропуск игроки не узнают.
#[test]
fn players_do_not_know_the_pool() {
    let s = stage(&[]);
    s.boss("boss", "adult-blue-dragon", 7, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.ok(battle(BattleAction::Lair {
        token: "boss".into(),
        on: true,
    }));
    s.next();
    s.ok(at("boss", "Удар хвостом", "caster"));
    assert!(s.info(&s.player, "boss").is_none());
    let mut t = s.token("boss");
    let known =
        |t: &Token| ["legendary", "lair"].map(|k| t.system.0.get(k).is_some_and(|v| !v.is_null()));
    assert_eq!(known(&t), [true, true]);
    s.t.lock().system.mask_token(&mut t);
    assert_eq!(known(&t), [false, false]);
}

/// Конец хода героя сделан до карточки, начало следующего — после.
#[test]
fn the_ending_turn_is_finished_before_the_card() {
    let s = stage(&[]);
    s.boss("boss", "adult-red-dragon", 10, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    allowed(
        &s.t,
        &s.player,
        battle(BattleAction::Disengage {
            token: "caster".into(),
        }),
    );
    let slips = || {
        let t = s.token("caster");
        t.effects.iter().any(|e| e.condition == "disengaged")
    };
    assert!(slips());
    s.next();
    assert_eq!(s.asked().as_deref(), Some("boss"));
    assert!(!slips(), "«Отход» кончился вместе с ходом");
}

/// Боссов двое — карточки по очереди инициативы; сам ходивший молчит.
#[test]
fn several_bosses_are_asked_in_turn() {
    let s = stage(&[]);
    s.boss("two", "adult-red-dragon", 10, 5);
    s.boss("one", "aboleth", 10, 10);
    s.start(&["caster", "one", "two"]);
    s.next();
    assert_eq!(s.asked().as_deref(), Some("one"));
    s.answer("pass");
    assert_eq!(s.asked().as_deref(), Some("two"));
    s.answer("pass");
    assert_eq!(s.current(), "one");
    s.next();
    assert_eq!(s.asked().as_deref(), Some("two"));
    s.answer("pass");
    assert_eq!(s.current(), "two");
}

/// Провал другого босса ждёт «Легендарного сопротивления», потом ход идёт.
#[test]
fn a_legendary_save_may_be_resisted() {
    let s = stage(&[]);
    s.boss("sand", "adult-brass-dragon", 10, 5);
    s.boss("fish", "aboleth", 10, 10);
    s.start(&["caster", "sand", "fish"]);
    s.ok(ClientMsg::SetCondition {
        id: "fish".into(),
        condition: "paralyzed".into(),
        on: true,
    });
    s.next();
    s.ok(at("sand", "Обжигающие пески", "fish"));
    let p = s.prompt(MASTER_ID).unwrap();
    assert_eq!(p.title.as_deref(), Some("Легендарное сопротивление"));
    assert_eq!(s.lost("fish"), 0);
    s.answer("resist");
    assert_eq!(s.lost("fish"), 0, "успех — без урона");
    assert_eq!(s.current(), "sand");
    assert!(s.log("Обжигающие пески").is_some());
}

/// Лич: телепорт и урон без спасброска тем, кто рядом с прежним местом.
#[test]
fn a_lich_teleports_and_hurts_those_left_behind() {
    let s = stage(&[]);
    s.boss("boss", "lich", 6, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    let name = "Смертельная телепортация";
    s.no(MASTER_ID, to("boss", name, [19, 5]));
    s.no(MASTER_ID, to("boss", name, [5, 5]));
    s.ok(to("boss", name, [15, 5]));
    assert_eq!(s.cell("boss"), [15, 5]);
    assert!((2..=20).contains(&s.lost("caster")), "{}", s.lost("caster"));
    assert_eq!((s.lost("boss"), s.current().as_str()), (0, "last"));
}

/// Солар: спасбросок считается от нового места.
#[test]
fn a_solar_burns_around_the_new_place() {
    let s = stage(&[]);
    s.boss("boss", "solar", 15, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    s.ok(to("boss", "Сияющая телепортация", [6, 5]));
    assert_eq!(s.cell("boss"), [6, 5]);
    assert!(s.lost("caster") >= 1);
    assert_eq!(s.current(), "last");
}

/// Сфинкс: телепорт, затем атака когтями.
#[test]
fn a_sphinx_teleports_and_then_strikes() {
    let s = stage(&[]);
    s.boss("boss", "sphinx-of-valor", 11, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    s.ok(to("boss", "Тайное рыскание", [6, 5]));
    assert_eq!(s.cell("boss"), [6, 5]);
    assert_eq!(s.current(), "caster");
    s.no(MASTER_ID, s.walk("boss", 7, 5));
    s.ok(battle(BattleAction::LegendaryStrike {
        token: "boss".into(),
        target: "caster".into(),
        attack: "Коготь".into(),
    }));
    assert_eq!((s.strikes().len(), s.current().as_str()), (1, "last"));
}

/// «Бремя лет» — уровень истощения при провале.
#[test]
fn the_weight_of_years_exhausts() {
    let s = stage(&[]);
    s.boss("boss", "sphinx-of-valor", 11, 5);
    s.start(&["caster", "boss"]);
    for _ in 0..40 {
        s.until("caster");
        s.next();
        s.ok(at("boss", "Бремя лет", "caster"));
        let weary = |t: Token| t.conditions.iter().any(|c| c == "exhaustion");
        if weary(s.token("caster")) {
            return;
        }
    }
    panic!("маг ни разу не провалил спасбросок");
}

/// Единорог: временные хиты и +2 к КЗ до конца его следующего хода.
#[test]
fn a_unicorn_shields_itself_or_another() {
    let s = stage(&[]);
    s.boss("boss", "unicorn", 11, 5);
    foe(&s.t, &s.scene, "last", 12, 6);
    s.start(&["caster", "last", "boss"]);
    s.next();
    s.ok(at("boss", "Мерцающий щит", "last"));
    let t = s.token("last");
    assert!((3..=18).contains(&t.resource("hp").unwrap().temp));
    let warded = |id: &str| {
        let t = s.token(id);
        t.effects.iter().any(|e| e.condition == "legend-ward")
    };
    assert!(warded("last"));
    s.until("boss");
    assert!(warded("last"));
    s.until("caster");
    assert!(!warded("last"));
}

/// Тарраска: движение, в конце — волна: лежат Средние и меньше.
#[test]
fn a_tarrasque_shakes_the_ground() {
    let s = stage(&[]);
    s.boss("boss", "tarrasque", 11, 5);
    foe(&s.t, &s.scene, "last", 12, 7);
    foe(&s.t, &s.scene, "far", 27, 15);
    s.start(&["caster", "last", "far", "boss"]);
    s.next();
    s.ok(battle(act("boss", "Сотрясающее движение")));
    s.ok(s.walk("boss", 9, 5));
    s.ok(battle(BattleAction::EndMove {
        token: "boss".into(),
    }));
    let lies = |id: &str| s.token(id).conditions.iter().any(|c| c == "prone");
    assert!(lies("caster") && lies("last"));
    assert!(!lies("far") && !lies("boss"));
    assert_eq!(s.current(), "last");
}

/// Аболет: только по очарованному или схваченному, и лечится сам.
#[test]
fn an_aboleth_drains_the_charmed() {
    let s = stage(&[]);
    s.boss("boss", "aboleth", 8, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    let hurt = ClientMsg::ChangeHp {
        id: "boss".into(),
        change: rustforge_protocol::combat::HpChange::Damage(500),
    };
    s.ok(hurt);
    s.next();
    let drain = || at("boss", "Психическое истощение", "caster");
    s.no(MASTER_ID, drain());
    s.ok(ClientMsg::SetCondition {
        id: "caster".into(),
        condition: "charmed".into(),
        on: true,
    });
    s.ok(drain());
    assert!((490..500).contains(&s.lost("boss")), "{}", s.lost("boss"));
    assert!(s.lost("caster") >= 1);
    assert_eq!(s.current(), "last");
}

/// Своё действие со спасброском: «Мумия использует ужасающий взгляд».
#[test]
fn a_mummy_uses_its_own_glare() {
    let s = stage(&[]);
    s.boss("boss", "mummy-lord", 8, 5);
    s.start(&["caster", "boss"]);
    s.next();
    s.ok(at("boss", "Взгляд", "caster"));
    let (_, text) = s.log("Взгляд").unwrap();
    assert!(text.contains("СЛ 17"), "{text}");
    assert_eq!(s.current(), "boss");
}

/// Ходивший выведен из боя — ход просто переходит.
#[test]
fn leaving_the_fight_asks_nobody() {
    let s = stage(&[]);
    s.boss("boss", "adult-red-dragon", 10, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.ok(ClientMsg::LeaveCombat {
        token: "caster".into(),
    });
    assert_eq!(s.current(), "last");
    assert!(s.asked().is_none());
}

/// Босса убрали со сцены, пока карточка открыта, — бой не застрял.
#[test]
fn a_removed_boss_does_not_hold_the_fight() {
    let s = stage(&[]);
    s.boss("boss", "adult-red-dragon", 10, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    s.ok(ClientMsg::DeleteToken { id: "boss".into() });
    assert_eq!(s.current(), "last");
    assert!(s.prompt(MASTER_ID).is_none());
}

/// Отмена возвращает и действие, и карточку.
#[test]
fn undo_returns_the_card() {
    let s = stage(&[]);
    s.boss("boss", "adult-blue-dragon", 7, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    s.ok(at("boss", "Удар хвостом", "caster"));
    assert_eq!(s.current(), "last");
    s.ok(ClientMsg::UndoCombat);
    assert_eq!(s.current(), "caster");
    assert_eq!(s.asked().as_deref(), Some("boss"));
    assert_eq!(s.left("boss"), 3);
    s.answer("pass");
    assert_eq!(s.current(), "last");
}

/// Открытая карточка переживает перезапуск мира.
#[test]
fn the_card_survives_a_restart() {
    let s = stage(&[]);
    s.boss("boss", "adult-red-dragon", 10, 5);
    foe(&s.t, &s.scene, "last", 25, 15);
    s.start(&["caster", "last", "boss"]);
    s.next();
    let id = s.prompt(MASTER_ID).unwrap().id;
    let Stage { t, _dir, .. } = s;
    drop(t);
    let store = Store::open(_dir.path()).unwrap();
    let t = Table::open(store, dnd5e()).unwrap();
    let p = t
        .snapshot(MASTER_ID, None)
        .prompt
        .expect("карточка на месте");
    assert_eq!(p.id, id);
    let msg = ClientMsg::AnswerPrompt {
        id,
        option: "pass".into(),
    };
    allowed(&t, MASTER_ID, msg);
    let w = t.lock();
    assert_eq!(w.combat.as_ref().unwrap().current(), Some("last"));
}
