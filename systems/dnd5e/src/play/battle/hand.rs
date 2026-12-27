use super::*;
use rustforge_protocol::Grid;
use serde::{Deserialize, Serialize};

const HAND: &str = "mage-hand";

#[derive(Serialize, Deserialize)]
struct Hand {
    col: i32,
    row: i32,
    bag: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Command {
    guide: bool,
    door: Option<String>,
    chest: Option<String>,
    article: Option<String>,
    drop: bool,
}

pub(super) fn within(grid: &Grid, a: geo::Pt, b: geo::Pt, feet: f32) -> bool {
    let d = if matches!(grid.kind, rustforge_protocol::GridKind::Square) {
        (a.0 - b.0).abs().max((a.1 - b.1).abs())
    } else {
        geo::dist(a, b)
    };
    d * grid.feet.max(1) as f32 <= feet * grid.size as f32 + 0.01
}

/// Парит ли «Волшебная рука» заклинателя рядом с объектом.
pub(crate) fn hand_beside(t: &Token, grid: &Grid, object: &SceneObject) -> bool {
    t.effects.iter().any(|e| e.condition == HAND)
        && t.system.get::<Hand>("mageHand").is_some_and(|hand| {
            let at = (object.x + object.w / 2., object.y + object.h / 2.);
            within(grid, cell_center(grid, hand.col, hand.row, 1), at, 5.)
        })
}

pub(super) fn check_reach(t: &mut Token, grid: &Grid, path: &[[i32; 2]]) -> bool {
    let Some(hand) = t.system.get::<Hand>("mageHand") else {
        return false;
    };
    let at = cell_center(grid, hand.col, hand.row, 1);
    if within(grid, center(grid, t), at, 30.)
        && path
            .iter()
            .all(|&[c, r]| within(grid, cell_center(grid, c, r, t.size), at, 30.))
    {
        return false;
    }
    t.effects.retain(|e| e.condition != HAND);
    t.system.set::<Hand>("mageHand", None);
    true
}

impl Ctx<'_> {
    pub(super) fn mage_hand(
        &self,
        actor: &str,
        source: &str,
        [col, row]: [i32; 2],
        choice: Option<&str>,
    ) -> R {
        let cmd: Command =
            serde_json::from_str(choice.unwrap_or("{}")).map_err(|_| "Неверная команда руки.")?;
        if (cmd.door.is_some() as u8 + cmd.chest.is_some() as u8 + cmd.drop as u8) > 1
            || (cmd.article.is_some() && cmd.chest.is_none())
        {
            return Err("Выберите одно взаимодействие.".into());
        }
        let mut w = self.lock();
        let (si, caster) = w.battle_source(actor, source)?;
        let scene = &w.scenes[si];
        let grid = &scene.scene.grid;
        if col < 0 || row < 0 || col >= grid.cols as i32 || row >= grid.rows as i32 {
            return Err("Выберите клетку на карте.".into());
        }
        let round = w
            .combat
            .as_ref()
            .filter(|_| w.fight_here(&scene.scene.id))
            .map_or(1, |c| c.round);
        let origin = center(grid, &caster);
        let to = cell_center(grid, col, row, 1);
        let mut hand = Hand {
            col,
            row,
            bag: None,
        };
        let (from, until) = if cmd.guide {
            let active = caster
                .effects
                .iter()
                .find(|e| e.condition == HAND && e.until_round > round)
                .ok_or("Рука уже исчезла.")?;
            let old = caster
                .system
                .get::<Hand>("mageHand")
                .ok_or("Сначала сотворите руку.")?;
            hand.bag = old.bag;
            (cell_center(grid, old.col, old.row, 1), active.until_round)
        } else {
            cast_slot(&w, &caster, HAND, None)?;
            (origin, round.saturating_add(10))
        };
        if !within(grid, origin, to, 30.)
            || !within(grid, from, to, 30.)
            || !within(grid, origin, from, 30.)
        {
            return Err("До руки и от её прежней позиции должно быть не более 30 футов.".into());
        }
        let walls = segs(&scene.walls, |b| b.movement);
        if geo::blocked(from, to, &walls) {
            return Err("Рука не может пройти сквозь стену.".into());
        }
        let near = |at| within(grid, to, at, 5.) && !geo::blocked(to, at, &walls);
        let mut edits = Changes::default();
        let mut verb = if cmd.guide {
            "перемещает руку"
        } else {
            "творит заклинание"
        };
        if let Some(id) = hand.bag.take() {
            // Груз остаётся обычным мешком на сцене даже после исчезновения руки.
            if let Some(o) = scene.objects.iter().find(|o| o.id == id)
                && let Some(b) = chest_of(o)
                && b.opened
                && !b.locked
                && !b.hidden
                && b.name == "Мешок"
                && b.loot.len() == 1
                && b.loot[0].quantity == 1
                && light_item(&b.loot[0].article)
                && geo::dist(from, (o.x + o.w / 2., o.y + o.h / 2.)) < 1.
            {
                let mut bag = o.clone();
                bag.x = to.0 - bag.w / 2.;
                bag.y = to.1 - bag.h / 2.;
                edits.objects.push((si, bag));
                if !cmd.drop {
                    hand.bag = Some(id);
                } else {
                    verb = "оставляет предмет";
                }
            }
        }
        if hand.bag.is_some() && (cmd.chest.is_some() || cmd.door.is_some()) {
            return Err("Сначала положите переносимый предмет.".into());
        }
        if let Some(id) = cmd.door {
            let (wi, wall) = scene
                .walls
                .iter()
                .enumerate()
                .find(|(_, v)| v.id == id)
                .ok_or("Нет двери.")?;
            let mut wall = wall.clone();
            let door = wall
                .door
                .as_mut()
                .filter(|d| !d.secret)
                .ok_or("Дверь недоступна.")?;
            if !near(((wall.x1 + wall.x2) / 2., (wall.y1 + wall.y2) / 2.)) {
                return Err("Поместите руку рядом с дверью.".into());
            }
            if door.locked || door.open {
                return Err("Нужна закрытая незапертая дверь.".into());
            }
            door.open = true;
            edits.walls.insert((si, wi), wall);
            verb = "открывает дверь";
        }
        if let Some(id) = cmd.chest {
            let mut obj = scene
                .objects
                .iter()
                .find(|o| o.id == id && (actor == MASTER_ID || w.player_sees_object(o)))
                .cloned()
                .ok_or("Сундук недоступен.")?;
            let mut chest = chest_of(&obj)
                .filter(|c| !c.hidden)
                .ok_or("Сундук недоступен.")?;
            if !near((obj.x + obj.w / 2., obj.y + obj.h / 2.)) {
                return Err("Поместите руку рядом с сундуком.".into());
            }
            if chest.locked {
                return Err("Сундук заперт.".into());
            }
            if let Some(article) = cmd.article {
                if !chest.opened {
                    return Err("Сначала откройте сундук.".into());
                }
                if !light_item(&article) {
                    return Err("Нужен предмет с известным весом до 10 фунтов.".into());
                }
                let stock = chest
                    .loot
                    .iter_mut()
                    .find(|s| s.article == article && s.quantity > 0)
                    .ok_or("Предмета уже нет.")?;
                let mut taken = stock.clone();
                taken.quantity = 1;
                stock.quantity -= 1;
                chest.loot.retain(|s| s.quantity > 0);
                let size = grid.size as f32 * 0.6;
                let mut bag = SceneObject {
                    id: w.fresh_id(None)?,
                    asset: String::new(),
                    x: to.0 - size / 2.,
                    y: to.1 - size / 2.,
                    w: size,
                    h: size,
                    ..Default::default()
                };
                set_chest(
                    &mut bag,
                    Some(&Chest {
                        name: "Мешок".into(),
                        hidden: false,
                        locked: false,
                        opened: true,
                        loot: vec![taken],
                        unseen: false,
                        lock: None,
                    }),
                );
                hand.bag = Some(bag.id.clone());
                edits.objects.push((si, bag));
                verb = "поднимает предмет";
            } else {
                if chest.opened {
                    return Err("Сундук уже открыт.".into());
                }
                chest.opened = true;
                verb = "открывает сундук";
            }
            set_chest(&mut obj, Some(&chest));
            edits.objects.push((si, obj));
        }
        if !cmd.guide {
            pay_spell(
                &w,
                &mut edits,
                &caster,
                rules::spell(HAND).ok_or("Нет заклинания.")?,
                None,
            );
        }
        let t = edits.token(&w, w.find_token(source).ok_or(NO_TOKEN)?);
        t.effects.retain(|e| e.condition != HAND);
        t.effects.push(TimedEffect {
            condition: HAND.into(),
            source: None,
            until_round: until,
            drops_temp_hp: false,
            spell: None,
            circle: 0,
        });
        t.system.set("mageHand", Some(&hand));
        let audience = if w.player_sees(source) {
            Audience::Public
        } else {
            Audience::Master
        };
        let record = entry(
            &w,
            actor,
            audience,
            ChatBody::Text {
                text: format!("Волшебная рука · {} {}", caster.name, verb),
            },
            0,
        );
        self.commit_battle(&mut w, edits, &[record], None)
    }
}

fn light_item(article: &str) -> bool {
    article
        .strip_prefix("item/")
        .and_then(rules::item)
        .is_some_and(|i| i.weight > 0. && i.weight <= 10.)
}
