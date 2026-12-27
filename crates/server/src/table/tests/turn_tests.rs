//! «Бой без дыр»: сопротивления умений, атаки одного действия, вторая рука,
//! «Рывок» и укрытие по карте.

use super::automation_tests::{allowed, foe, give_turn, mage, put};
use super::*;
use rustforge_dnd5e::actions::{AttackChoice, BattleAction};
use rustforge_protocol::combat::{StrikeOutcome, TokenHp};

/// Герой «caster» нужного класса и уровня с заданной сумкой, 30 000 хитов
/// на токене, чтобы бой не кончился раньше проверки.
pub(super) fn hero(
    class: &str,
    level: u8,
    edit: impl Fn(&mut rustforge_dnd5e::sheet::Sheet),
) -> Fight {
    let (t, dir, scene, player) = mage(&[]);
    {
        let mut w = t.lock();
        let mut hero = w.characters.hero(0);
        let s = &mut hero.sheet;
        s.class = class.into();
        s.subclass.clear();
        s.species = "human".into();
        s.lineage.clear();
        s.feats.clear();
        // «Посвящённый в магию» из предыстории принёс бы «Щит» и вопросы о реакции.
        s.background_feat.spells.clear();
        s.spells.clear();
        // Заговоры, навыки и выбор внутри умений у случайного героя — от его
        // прежнего класса: проверка листа отбросила бы их при росте уровня.
        s.cantrips.clear();
        s.skills.clear();
        s.expertise.clear();
        s.masteries.clear();
        s.options.clear();
        s.inventory.clear();
        s.level = level;
        s.hp_rolls = vec![12; usize::from(level - 1)];
        s.hp.current = None;
        s.resources_spent.clear();
        edit(s);
        hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
        w.characters[0] = hero.to_record().unwrap();
    }
    Fight {
        t,
        _dir: dir,
        scene,
        player,
    }
}

pub(super) struct Fight {
    pub(super) t: Arc<Table>,
    _dir: tempfile::TempDir,
    pub(super) scene: String,
    pub(super) player: String,
}

impl Fight {
    /// Начать бой; ходит герой.
    pub(super) fn start(&self) {
        self.t.act(
            MASTER_ID,
            ClientMsg::StartCombat {
                scene_id: self.scene.clone(),
                group: false,
                surprised: Vec::new(),
            },
        );
        give_turn(&self.t, "caster");
    }

    pub(super) fn action(&self, action: &str, target: Option<&str>) -> Dnd5eMsg {
        Dnd5eMsg::UseAction {
            hero: "mage".into(),
            action: action.into(),
            target: target.map(Into::into),
            placement: None,
            cell: None,
            choice: None,
        }
    }

    pub(super) fn ok(&self, action: &str, target: Option<&str>) {
        allowed(&self.t, &self.player, self.action(action, target));
    }

    pub(super) fn refused(&self, action: &str, target: Option<&str>) {
        let mut rx = self.t.subscribe();
        self.t.act(&self.player, self.action(action, target));
        assert!(denied(&seen(&mut rx, &self.player)), "{action} разрешено");
    }

    /// Ресурс хода героя: сколько осталось.
    pub(super) fn left(&self, id: &str) -> u16 {
        let w = self.t.lock();
        w.combat
            .as_ref()
            .unwrap()
            .resources("caster")
            .iter()
            .find(|r| r.id == id)
            .map_or(0, |r| r.left)
    }

    fn heal(&self) {
        let mut w = self.t.lock();
        let (s, i) = w.find_token("caster").unwrap();
        w.scenes[s].tokens[i].resources.insert(
            "hp".into(),
            TokenHp {
                current: 250,
                max: 250,
                temp: 0,
            },
        );
        let mut hero = w.characters.hero(0);
        hero.sheet.hp.current = None;
        hero.derived = rustforge_dnd5e::hero::derive(&hero.sheet);
        w.characters[0] = hero.to_record().unwrap();
    }

    pub(super) fn strikes(&self) -> Vec<StrikeOutcome> {
        let w = self.t.lock();
        w.chat
            .iter()
            .filter_map(|e| match &e.body {
                ChatBody::Strike { outcome } => Some((**outcome).clone()),
                _ => None,
            })
            .collect()
    }

    /// Наибольший урон обычных попаданий разбойника (скимитар, 1к6 + 1).
    fn worst_scimitar(&self) -> u16 {
        for _ in 0..60 {
            self.heal();
            self.t.act(
                MASTER_ID,
                Dnd5eMsg::Battle {
                    action: Box::new(BattleAction::Attack {
                        source: "bandit".into(),
                        target: "caster".into(),
                        attack: AttackChoice::Monster("Скимитар".into()),
                    }),
                },
            );
        }
        let hits: Vec<u16> = self
            .strikes()
            .iter()
            .filter(|s| s.source == "bandit" && s.hit && !s.critical)
            .filter_map(|s| s.damage)
            .collect();
        assert!(hits.len() > 5, "мало попаданий: {hits:?}");
        hits.into_iter().max().unwrap()
    }
}

fn bandit(f: &Fight) {
    let mut token = draft("bandit", None, false);
    token.stat = Some("bandit".into());
    (token.col, token.row) = (6, 5);
    token.resources.insert(
        "hp".into(),
        TokenHp {
            current: 11,
            max: 11,
            temp: 0,
        },
    );
    put(&f.t, &f.scene, "bandit", token);
}

/// Без ярости варвар получает полный урон: слова «сопротивление» в описании
/// умения мало.
#[test]
fn a_calm_barbarian_takes_full_damage() {
    let f = hero("barbarian", 5, |_| {});
    bandit(&f);
    f.start();
    assert!(f.worst_scimitar() > 3);
}

#[test]
fn rage_halves_weapon_damage() {
    let f = hero("barbarian", 5, |_| {});
    bandit(&f);
    f.start();
    f.ok("rage:", None);
    assert_eq!(f.left("bonus"), 0);
    assert!(f.worst_scimitar() <= 3);
}

/// Ярость кончается с концом следующего хода, если варвар не атаковал, а
/// атака её продлевает.
#[test]
fn rage_lasts_while_the_barbarian_attacks() {
    let f = hero("barbarian", 1, |_| {});
    bandit(&f);
    f.start();
    let raging = |f: &Fight| {
        f.t.lock()
            .token("caster")
            .unwrap()
            .effects
            .iter()
            .any(|e| e.condition == "rage")
    };
    let round = |f: &Fight| {
        f.t.act(MASTER_ID, ClientMsg::NextTurn);
        give_turn(&f.t, "caster");
    };
    f.ok("rage:", None);
    round(&f);
    assert!(raging(&f));
    f.ok("weapon:0", Some("bandit"));
    round(&f);
    assert!(raging(&f), "атака продлила ярость");
    round(&f);
    assert!(!raging(&f), "ход без атаки её закончил");
    // Второе и последнее применение; третьего на 1 уровне нет.
    f.ok("rage:", None);
    // Повтор в ярости продлевает её без нового применения.
    round(&f);
    f.ok("rage:", None);
    round(&f);
    assert!(raging(&f), "бонусное действие продлило ярость");
    round(&f);
    f.refused("rage:", None);
}

/// Врождённое сопротивление дварфа действует всегда и только против яда.
#[test]
fn innate_resistance_comes_from_data() {
    use rustforge_dnd5e::hero::resists;
    let sheet = |species: &str, lineage: &str, class: &str| {
        let f = hero(class, 18, |s| {
            s.species = species.into();
            s.lineage = lineage.into();
        });
        let w = f.t.lock();
        resists(&w.characters.hero(0).sheet)
    };
    assert_eq!(sheet("dwarf", "", "fighter"), ["яд"]);
    assert!(sheet("human", "", "barbarian").is_empty());
    // «Превосходная защита» монаха включается за очки и не касается силового.
    assert!(sheet("human", "", "monk").is_empty());
    let red = rustforge_dnd5e::rules::species("dragonborn")
        .unwrap()
        .lineages
        .iter()
        .find(|l| l.name.starts_with("Красный"))
        .unwrap();
    assert_eq!(sheet("dragonborn", &red.id, "fighter"), ["огонь"]);
}

pub(super) fn item(id: &str, equipped: bool) -> rustforge_dnd5e::sheet::InventoryItem {
    serde_json::from_value(serde_json::json!({
        "id": format!("i-{id}"),
        "item": id,
        "name": rustforge_dnd5e::rules::item(id).unwrap().name,
        "qty": 1,
        "equipped": equipped,
    }))
    .unwrap()
}

/// Воин с оружием в руках: Сила и Ловкость 16.
pub(super) fn armed(class: &str, level: u8, weapons: &[&str], mastery: &[&str]) -> Fight {
    let f = hero(class, level, |s| {
        s.base = [16, 16, 10, 10, 10, 10];
        s.bonus = [0; 6];
        s.inventory = weapons.iter().map(|w| item(w, true)).collect();
        for ammo in ["arrows", "bolts"] {
            let mut stack = item(ammo, false);
            stack.qty = 99;
            s.inventory.push(stack);
        }
        s.masteries = mastery.iter().map(|m| (*m).into()).collect();
    });
    foe(&f.t, &f.scene, "near", 6, 5);
    f
}

impl Fight {
    /// Действие из списка героя: вид («offhand») и часть названия.
    pub(super) fn find(&self, kind: &str, name: &str) -> String {
        let actions = self.t.lock().characters.hero(0).derived.actions.clone();
        actions
            .iter()
            .find(|a| a.id.starts_with(&format!("{kind}:")) && a.name.contains(name))
            .unwrap_or_else(|| panic!("нет действия {kind} {name}: {actions:?}"))
            .id
            .clone()
    }

    pub(super) fn again(&self) {
        self.t.act(MASTER_ID, ClientMsg::NextTurn);
        give_turn(&self.t, "caster");
    }
}

/// Сколько атак оружием сервер разрешает за ход.
fn attacks(class: &str, level: u8) -> usize {
    let f = armed(class, level, &["longsword"], &[]);
    f.start();
    let weapon = f.find("weapon", "Длинный меч");
    for n in 0..6 {
        let before = f.strikes().len();
        f.t.act(&f.player, f.action(&weapon, Some("near")));
        // Паладину после попадания предлагают кару: он отказывается.
        f.pass();
        if f.strikes().len() == before {
            assert_eq!(f.left("action"), 0);
            return n;
        }
    }
    panic!("атаки не кончаются");
}

#[test]
fn extra_attack_follows_class_and_level() {
    assert_eq!(attacks("fighter", 4), 1);
    assert_eq!(attacks("fighter", 5), 2);
    assert_eq!(attacks("fighter", 11), 3);
    assert_eq!(attacks("fighter", 20), 4);
    assert_eq!(attacks("paladin", 5), 2);
    assert_eq!(attacks("rogue", 20), 1);
}

/// Под «Замедлением» — одна атака, сколько бы их ни было у героя.
#[test]
fn slow_leaves_one_attack() {
    let f = armed("fighter", 11, &["longsword"], &[]);
    f.start();
    {
        let mut w = f.t.lock();
        let (s, i) = w.find_token("caster").unwrap();
        w.scenes[s].tokens[i].conditions.push("slow".into());
    }
    let weapon = f.find("weapon", "Длинный меч");
    f.ok(&weapon, Some("near"));
    f.refused(&weapon, Some("near"));
}

/// Оружие с перезарядкой стреляет раз за действие.
#[test]
fn loading_weapon_shoots_once_per_action() {
    let f = armed("fighter", 5, &["light-crossbow", "dagger"], &[]);
    f.start();
    let bow = f.find("weapon", "арбалет");
    f.ok(&bow, Some("near"));
    f.refused(&bow, Some("near"));
    f.ok(&f.find("weapon", "Кинжал"), Some("near"));
}

#[test]
fn light_weapon_gives_an_offhand_attack_for_the_bonus_action() {
    let f = armed("fighter", 1, &["shortsword", "dagger"], &[]);
    f.start();
    let dagger = f.find("offhand", "Кинжал");
    f.refused(&dagger, Some("near"));
    f.ok(&f.find("weapon", "Короткий меч"), Some("near"));
    // Нужно другое оружие, а не то же самое.
    f.refused(&f.find("offhand", "Короткий меч"), Some("near"));
    assert_eq!(f.left("bonus"), 1);
    f.ok(&dagger, Some("near"));
    assert_eq!(f.left("bonus"), 0);
    f.refused(&dagger, Some("near"));
    let sheet = f.t.lock().characters.hero(0);
    let a = sheet.derived.attacks.iter().find(|a| a.name == "Кинжал");
    assert_eq!(a.unwrap().damage, "1d4+3");
    assert_eq!(a.unwrap().offhand.as_deref(), Some("1d4"));
}

#[test]
fn nick_saves_the_bonus_action_once_per_turn() {
    let f = armed("fighter", 1, &["shortsword", "dagger"], &["dagger"]);
    f.start();
    let dagger = f.find("offhand", "Кинжал");
    f.ok(&f.find("weapon", "Короткий меч"), Some("near"));
    f.ok(&dagger, Some("near"));
    assert_eq!(f.left("bonus"), 1);
    f.refused(&dagger, Some("near"));
    f.again();
    f.refused(&dagger, Some("near"));
}

#[test]
fn two_weapon_style_adds_the_modifier() {
    let f = hero("fighter", 1, |s| {
        s.base = [16, 16, 10, 10, 10, 10];
        s.bonus = [0; 6];
        s.inventory = vec![item("shortsword", true), item("dagger", true)];
        s.feats = vec![rustforge_dnd5e::sheet::FeatPick {
            feat: "two-weapon-fighting".into(),
            ..Default::default()
        }];
    });
    let sheet = f.t.lock().characters.hero(0);
    let a = sheet.derived.attacks.iter().find(|a| a.name == "Кинжал");
    assert_eq!(a.unwrap().offhand.as_deref(), Some("1d4+3"));
}

/// Без второго лёгкого оружия в руках второй атаки нет.
#[test]
fn one_light_weapon_has_no_offhand_attack() {
    for hands in [&["shortsword"][..], &["shortsword", "longsword"]] {
        let f = armed("fighter", 1, hands, &[]);
        let sheet = f.t.lock().characters.hero(0);
        assert!(
            !sheet
                .derived
                .actions
                .iter()
                .any(|a| a.id.starts_with("offhand:"))
        );
    }
}

#[test]
fn cleave_strikes_a_second_creature_beside_the_first() {
    let f = armed("barbarian", 1, &["greataxe"], &["greataxe"]);
    foe(&f.t, &f.scene, "beside", 6, 6);
    foe(&f.t, &f.scene, "far", 4, 5);
    f.start();
    let (axe, cleave) = (f.find("weapon", "Секира"), f.find("cleave", "Секира"));
    f.refused(&cleave, Some("beside"));
    while {
        f.ok(&axe, Some("near"));
        !f.strikes().last().unwrap().hit
    } {
        assert_eq!(f.left("cleave"), 0);
        f.again();
    }
    assert_eq!(f.left("cleave"), 1);
    f.refused(&cleave, Some("near"));
    f.refused(&cleave, Some("far"));
    f.ok(&cleave, Some("beside"));
    f.refused(&cleave, Some("beside"));
}

#[test]
fn rogue_dashes_with_the_bonus_action_first() {
    let f = armed("rogue", 2, &["dagger"], &[]);
    f.start();
    f.ok("dash:", None);
    assert_eq!((f.left("action"), f.left("bonus")), (1, 0));
    f.ok("dash:", None);
    assert_eq!(f.left("action"), 0);
    let f = armed("fighter", 2, &["dagger"], &[]);
    f.start();
    f.ok("dash:", None);
    assert_eq!((f.left("action"), f.left("bonus")), (0, 1));
}

/// Атака по возможности — реакция: дополнительных атак она не открывает.
#[test]
fn opportunity_attack_is_a_single_attack() {
    let f = armed("fighter", 5, &["longsword"], &[]);
    bandit(&f);
    {
        let mut w = f.t.lock();
        let (s, i) = w.find_token("bandit").unwrap();
        (w.scenes[s].tokens[i].col, w.scenes[s].tokens[i].row) = (4, 5);
    }
    f.start();
    give_turn(&f.t, "bandit");
    f.t.act(
        MASTER_ID,
        ClientMsg::MoveToken {
            id: "bandit".into(),
            col: 1,
            row: 5,
        },
    );
    let p = f.t.snapshot(&f.player, None).prompt.expect("вопрос герою");
    allowed(
        &f.t,
        &f.player,
        ClientMsg::AnswerPrompt {
            id: p.id.clone(),
            option: p.options[0].id.clone(),
        },
    );
    assert_eq!(f.left("reaction"), 0);
    assert_eq!(f.left("multiattack"), 0);
}

// --- укрытие по карте -----------------------------------------------------

fn wall(id: &str, y1: f32, y2: f32) -> rustforge_protocol::vision::Wall {
    rustforge_protocol::vision::Wall {
        system: Default::default(),
        id: id.into(),
        x1: 400.,
        x2: 400.,
        y1,
        y2,
        blocks: Default::default(),
        door: None,
    }
}

/// Разбойник стреляет по цели с КЗ 10, пока сумма не попадёт в `range`.
fn shot(f: &Fight, range: std::ops::Range<i32>) -> StrikeOutcome {
    for _ in 0..400 {
        // Все живы: погибший не заслоняет.
        for token in &mut f.t.lock().scenes[0].tokens {
            if let Some(hp) = token.resources.get_mut("hp") {
                hp.current = hp.max;
            }
        }
        f.t.act(
            MASTER_ID,
            Dnd5eMsg::Battle {
                action: Box::new(BattleAction::Attack {
                    source: "bandit".into(),
                    target: "mark".into(),
                    attack: AttackChoice::Monster("Лёгкий арбалет".into()),
                }),
            },
        );
        let all = f.strikes();
        let last = all.last().expect("выстрел");
        assert_eq!(last.target, "mark");
        if range.contains(&last.roll.total) {
            return last.clone();
        }
    }
    panic!("нет броска {range:?}");
}

fn range_fight() -> Fight {
    let f = hero("fighter", 1, |_| {});
    // Герой в стороне от линии выстрела.
    let mut token = draft("bandit", None, false);
    token.stat = Some("bandit".into());
    (token.col, token.row) = (2, 8);
    put(&f.t, &f.scene, "bandit", token);
    foe(&f.t, &f.scene, "mark", 7, 8);
    f
}

#[test]
fn open_ground_gives_no_cover() {
    let f = range_fight();
    assert!(shot(&f, 10..12).hit);
}

/// Стена закрывает нижние углы цели: половина, +2 к КЗ.
#[test]
fn a_wall_corner_gives_half_cover() {
    let f = range_fight();
    f.t.lock().scenes[0].walls = vec![wall("low", 600., 800.)];
    let s = shot(&f, 10..12);
    assert!(!s.hit);
    assert!(s.reason.unwrap().contains("укрыти"));
    assert!(shot(&f, 12..15).hit);
}

/// Бойница: видна середина цели, но ни один угол — три четверти, +5.
#[test]
fn an_arrow_slit_gives_three_quarters_cover() {
    let f = range_fight();
    f.t.lock().scenes[0].walls = vec![wall("top", 0., 590.), wall("low", 600., 800.)];
    assert!(!shot(&f, 12..15).hit);
    assert!(shot(&f, 15..20).hit);
}

#[test]
fn a_creature_in_between_gives_half_cover() {
    let f = range_fight();
    foe(&f.t, &f.scene, "between", 5, 8);
    assert!(!shot(&f, 10..12).hit);
    assert!(shot(&f, 12..15).hit);
}

/// Скрытый токен укрытия не даёт: иначе бросок выдал бы его игрокам.
#[test]
fn a_hidden_creature_gives_no_cover() {
    let f = range_fight();
    foe(&f.t, &f.scene, "between", 5, 8);
    {
        let mut w = f.t.lock();
        let (s, i) = w.find_token("between").unwrap();
        w.scenes[s].tokens[i].hidden = true;
    }
    for _ in 0..400 {
        if f.strikes()
            .iter()
            .any(|s| s.target == "mark" && (10..12).contains(&s.roll.total) && s.hit)
        {
            return;
        }
        shot(&f, 0..100);
    }
    panic!("скрытый токен дал укрытие");
}

/// Отметка мастера важнее расчёта: половина вместо трёх четвертей.
#[test]
fn the_masters_mark_beats_the_map() {
    let f = range_fight();
    let mut w = f.t.lock();
    w.scenes[0].walls = vec![wall("top", 0., 590.), wall("low", 600., 800.)];
    let (s, i) = w.find_token("mark").unwrap();
    w.scenes[s].tokens[i].conditions.push("half-cover".into());
    drop(w);
    assert!(shot(&f, 12..15).hit);
}

/// Область: укрытие считается от её центра и помогает спасброску Ловкости.
#[test]
fn cover_from_the_centre_of_an_area_helps_the_save() {
    use rustforge_protocol::{combat::PlacedArea, wiki::AreaShape};
    let (t, _dir, scene, player) = mage(&["fireball"]);
    foe(&t, &scene, "mark", 7, 8);
    t.lock().scenes[0].walls = vec![wall("top", 0., 590.), wall("low", 600., 800.)];
    // Сам маг стоит вне взрыва.
    for token in &mut t.lock().scenes[0].tokens {
        if token.id == "caster" {
            (token.col, token.row) = (1, 1);
        }
    }
    let fresh = t.lock().characters[0].clone();
    let mut saves = Vec::new();
    for _ in 0..60 {
        {
            let mut w = t.lock();
            w.characters[0] = fresh.clone();
            let (s, i) = w.find_token("mark").unwrap();
            w.scenes[s].tokens[i]
                .resources
                .get_mut("hp")
                .unwrap()
                .current = 300;
        }
        allowed(
            &t,
            &player,
            Dnd5eMsg::UseAction {
                hero: "mage".into(),
                action: "spell:fireball".into(),
                target: None,
                placement: Some(PlacedArea {
                    shape: AreaShape::Sphere,
                    feet: 20,
                    label: String::new(),
                    x: 315.,
                    y: 595.,
                    tx: 315.,
                    ty: 595.,
                    more: None,
                    follow: None,
                }),
                cell: None,
                choice: Some("3".into()),
            },
        );
        let w = t.lock();
        let text = w
            .chat
            .iter()
            .rev()
            .find_map(|e| match &e.body {
                ChatBody::Text { text } if text.contains("против СЛ") => Some(text.clone()),
                _ => None,
            })
            .expect("итог области");
        let before = text.split(" против СЛ").next().unwrap();
        let value = before.rsplit(' ').next().unwrap();
        saves.push(value.parse::<i32>().unwrap_or_else(|_| panic!("{text}")));
    }
    assert!(saves.iter().all(|n| *n >= 6), "{saves:?}");
}

/// Стартовый набор плута: стопка кинжалов не вытесняет из рук короткий меч.
#[test]
fn a_stack_of_daggers_leaves_a_hand_for_the_sword() {
    let f = hero("rogue", 1, |s| {
        s.base = [10, 16, 10, 10, 10, 10];
        let mut daggers = item("dagger", true);
        daggers.qty = 4;
        s.inventory = vec![daggers, item("shortsword", true)];
    });
    foe(&f.t, &f.scene, "near", 6, 5);
    f.start();
    f.ok(&f.find("weapon", "Кинжал"), Some("near"));
    f.ok(&f.find("offhand", "Короткий меч"), Some("near"));
    assert_eq!(f.left("bonus"), 0);
}
