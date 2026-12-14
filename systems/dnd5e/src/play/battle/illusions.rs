use super::*;
use rustforge_protocol::{ButtonWho, CardButton};
use std::collections::BTreeMap;

type Images = BTreeMap<String, PlacedArea>;

pub(super) fn place(
    t: &mut Token,
    id: &str,
    area: &PlacedArea,
    focus: bool,
    until: u32,
    card: &mut ChatEntry,
    dc: u8,
) {
    let mut images: Images = t.system.get("images").unwrap_or_default();
    if id == "minor-illusion" {
        t.effects
            .retain(|e| !e.condition.starts_with("image:minor-illusion:"));
    }
    images.retain(|key, _| t.effects.iter().any(|e| &e.condition == key));
    let key = format!("image:{id}:{}", card.id);
    images.insert(key.clone(), area.clone());
    t.system.set("images", Some(&images));
    t.effects.push(TimedEffect {
        condition: key.clone(),
        source: focus.then(|| t.id.clone()),
        until_round: until,
        drops_temp_hp: false,
        spell: None,
        circle: 0,
    });
    card.body = ChatBody::Text {
        text: format!("На карте · {}", area.label),
    };
    card.buttons = vec![
        CardButton {
            id: format!("study:{dc}:{key}"),
            label: "Изучить образ".into(),
            targets: true,
            who: ButtonWho::Everyone,
        },
        CardButton {
            id: format!("dispel:{key}"),
            label: "Убрать образ".into(),
            targets: false,
            who: ButtonWho::Master,
        },
    ];
    if id != "minor-illusion" {
        card.buttons.push(CardButton {
            id: format!("move:{key}"),
            label: "Переместить образ".into(),
            targets: false,
            who: ButtonWho::Author,
        });
    }
}

impl Ctx<'_> {
    pub(super) fn move_image(&self, actor: &str, source: &str, key: &str, point: geo::Pt) -> R {
        let mut w = self.lock();
        let (si, caster) = w.battle_source(actor, source)?;
        let grid = &w.scenes[si].scene.grid;
        let (width, height) = extent(grid);
        if !(0.0..=width).contains(&point.0) || !(0.0..=height).contains(&point.1) {
            return Err("Выберите точку на карте.".into());
        }
        let spell = match key.split(':').nth(1) {
            Some(id @ ("silent-image" | "major-image")) => id,
            _ => return Err("Этот образ нельзя перемещать.".into()),
        };
        let mut images: Images = caster.system.get("images").unwrap_or_default();
        let image = images
            .get_mut(key)
            .filter(|_| caster.effects.iter().any(|e| e.condition == key))
            .ok_or("Образ уже исчез.")?;
        let from = center(grid, &caster);
        let range = f32::from(area_rule(spell).ok_or("Нет области.")?.range) * grid.size as f32
            / grid.feet.max(1) as f32;
        if spell == "major-image" && geo::dist(from, (image.x, image.y)) > range {
            return Err("Подойдите ближе к образу.".into());
        }
        if geo::dist(from, point) > range {
            return Err("Новая точка за пределами дистанции заклинания.".into());
        }
        image.x = point.0;
        image.y = point.1;
        image.tx = point.0;
        image.ty = point.1;
        let mut edits = Changes::default();
        edits
            .token(&w, w.find_token(source).ok_or("Нет заклинателя.")?)
            .system
            .set("images", Some(&images));
        self.commit_battle(&mut w, edits, &[], None)
    }

    pub(super) fn image_button(
        &self,
        actor: &str,
        card: &ChatEntry,
        button: &str,
        tokens: &[String],
    ) -> R {
        if let Some(key) = button.strip_prefix("dispel:") {
            if actor != MASTER_ID {
                return Err("Только мастер может убрать образ.".into());
            }
            let mut w = self.lock();
            let pos = w.scenes.iter().enumerate().find_map(|(si, s)| {
                s.tokens
                    .iter()
                    .position(|t| t.effects.iter().any(|e| e.condition == key))
                    .map(|ti| (si, ti))
            });
            let mut edits = Changes::default();
            if let Some(pos) = pos {
                let t = edits.token(&w, pos);
                let focus = t
                    .effects
                    .iter()
                    .any(|e| e.condition == key && e.source.is_some());
                t.effects.retain(|e| e.condition != key);
                if focus {
                    edits.break_concentration(&w, pos);
                }
            }
            let mut done = card.clone();
            done.buttons.clear();
            done.body = ChatBody::Text {
                text: "Образ исчез.".into(),
            };
            return self.commit_battle(&mut w, edits, &[], Some(done));
        }
        let (dc, key) = button
            .strip_prefix("study:")
            .and_then(|r| r.split_once(':'))
            .ok_or("Нет образа.")?;
        let dc = dc.parse::<i32>().map_err(|_| "Нет СЛ.")?;
        let source = tokens.first().ok_or("Выберите исследующего героя.")?;
        self.with_cost(actor, Some(source), crate::casting::ACTION, || {
            let mut w = self.lock();
            let (si, t) = w.battle_source(actor, source)?;
            let sd = &w.scenes[si];
            let image = sd
                .tokens
                .iter()
                .find(|s| s.effects.iter().any(|e| e.condition == key))
                .and_then(|s| s.system.get::<Images>("images"))
                .and_then(|mut images| images.remove(key))
                .ok_or("Образа уже нет на этой сцене.")?;
            let from = center(&sd.scene.grid, &t);
            if geo::blocked(from, (image.x, image.y), &segs(&sd.walls, |b| b.sight)) {
                return Err("Образ скрыт стеной.".into());
            }
            let hero = w.hero_on(&t).ok_or("Выберите героя.")?;
            let (formula, _) = hero::sheet_formula(
                &hero.sheet,
                &hero.derived,
                &SheetRoll::Skill {
                    skill: crate::srd::Skill::Investigation,
                },
            )?;
            let roll = Formula::parse(&formula)?.roll(&mut w.rng);
            let ok = roll.total >= dc;
            let mut result = entry(
                &w,
                actor,
                Audience::Master,
                ChatBody::Roll {
                    label: Some(format!(
                        "{} · Расследование · {} · {}",
                        t.name,
                        image.label,
                        if ok {
                            "иллюзия распознана"
                        } else {
                            "ничего необычного"
                        }
                    )),
                    roll,
                    effect: None,
                },
                0,
            );
            if ok {
                result.buttons.push(CardButton {
                    id: format!("discerned:{key}"),
                    label: "Распознано".into(),
                    targets: false,
                    who: ButtonWho::Author,
                });
            }
            self.commit_battle(&mut w, Changes::default(), &[result], None)
        })
    }
}
