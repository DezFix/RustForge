//! Умения-действия классов и видов (SRD 5.2.1) в общем списке героя: кнопки и
//! переключатели «на этот ход». Что они делают, решает `play/battle/class`.

use crate::casting::{
    ACTION, ActionAim, ActionChoice, ActionGroup, Area, AreaShape, BONUS, HeroAction,
};
use crate::sheet::{Derived, Sheet};
use crate::srd::Ability;

/// Начало id всех действий-умений.
pub const PREFIX: &str = "feat:";

fn choice(id: impl Into<String>, name: impl Into<String>) -> ActionChoice {
    ActionChoice {
        id: id.into(),
        name: name.into(),
    }
}

/// Эффекты «Жестокого удара»: id, название, с какого уровня.
pub const BRUTAL: [(&str, &str, u8); 4] = [
    ("forceful", "Толчок", 9),
    ("hamstring", "Подсечка", 9),
    ("staggering", "Потрясение", 13),
    ("sundering", "Раскол", 13),
];

/// Состояния, которые снимает «Возложение рук»: с какого уровня паладина.
pub const CURES: [(&str, &str, u8); 7] = [
    ("poisoned", "Отравление", 1),
    ("blinded", "Слепота", 14),
    ("charmed", "Очарование", 14),
    ("deafened", "Глухота", 14),
    ("frightened", "Испуг", 14),
    ("paralyzed", "Паралич", 14),
    ("stunned", "Ошеломление", 14),
];

/// Сколько очков чародейства стоит ячейка круга 1–5 и с какого уровня.
pub const MAKE_SLOT: [(u8, u8); 5] = [(2, 2), (3, 3), (5, 5), (6, 7), (7, 9)];

/// Круги, на которые есть свободные ячейки.
fn circles(s: &Sheet, d: &Derived, top: u8) -> Vec<ActionChoice> {
    (1..=top)
        .filter(|&l| crate::casting::free_slots(s, d, l) > 0)
        .map(|l| choice(l.to_string(), format!("{l} круг")))
        .collect()
}

struct List<'a> {
    s: &'a Sheet,
    d: &'a Derived,
    out: Vec<HeroAction>,
}

impl List<'_> {
    fn is(&self, class: &str, level: u8) -> bool {
        self.s.is(class, level)
    }

    fn sub(&self, id: &str, level: u8) -> bool {
        self.s.sub(id, level)
    }

    fn left(&self, pool: &str) -> u8 {
        let mut all = self.d.resources.iter();
        all.find(|r| r.id == pool).map_or(0, |r| r.remaining)
    }

    /// «осталось 2 из 3» и причина, если запас пуст.
    fn stock(&self, pool: &str) -> (String, Option<String>) {
        let mut all = self.d.resources.iter();
        let Some(r) = all.find(|r| r.id == pool) else {
            return (String::new(), Some("Нет такого запаса.".into()));
        };
        (
            format!(" · {} из {}", r.remaining, r.max),
            (r.remaining == 0).then(|| format!("«{}»: запас исчерпан, нужен отдых.", r.name)),
        )
    }

    fn add(
        &mut self,
        id: &str,
        name: &str,
        detail: impl Into<String>,
        cost: &str,
    ) -> &mut HeroAction {
        let id = format!("{PREFIX}{id}");
        let mut a = HeroAction::new(ActionGroup::Feature, id, name, detail, cost);
        a.verb = Some("Выполнить".into());
        self.out.push(a);
        self.out.last_mut().expect("только что добавлено")
    }

    /// Умение с запасом: остаток в подписи, пустой запас закрывает кнопку.
    fn pooled(
        &mut self,
        id: &str,
        name: &str,
        text: &str,
        cost: &str,
        pool: &str,
    ) -> &mut HeroAction {
        let (tail, why) = self.stock(pool);
        let a = self.add(id, name, format!("{text}{tail}"), cost);
        a.unavailable = why;
        a
    }

    /// Умение за очки: сколько стоит и хватает ли.
    fn paid(
        &mut self,
        id: &str,
        name: &str,
        text: &str,
        cost: &str,
        (pool, n): (&str, u8),
    ) -> &mut HeroAction {
        let left = self.left(pool);
        let word = if n == 1 { "очко" } else { "очка" };
        let a = self.add(id, name, format!("{text} · {n} {word} из {left}"), cost);
        a.unavailable = (left < n).then(|| "Не хватает очков: нужен отдых.".into());
        a
    }

    fn toggle(&mut self, id: &str, name: &str, text: impl Into<String>) -> &mut HeroAction {
        let a = self.add(id, name, text, "");
        a.toggle = Some(id.into());
        a.verb = Some("Включить".into());
        a
    }

    fn fighter(&mut self) {
        if self.is("fighter", 2) {
            let text = "ещё одно действие в этот ход, кроме заклинания";
            self.pooled("action-surge", "Всплеск действий", text, "", "action-surge");
        }
        if self.is("fighter", 9) {
            let text = "свойство оружия на этот ход вместо своего";
            self.toggle("tactical", "Тактический мастер", text).choices = vec![
                choice("push", "Толчок"),
                choice("sap", "Ослабление"),
                choice("slow", "Замедление"),
            ];
        }
    }

    fn cleric(&mut self) {
        let level = self.s.class_level("cleric");
        if self.is("cleric", 2) {
            let dice = 1 + u8::from(level >= 7) + u8::from(level >= 13) + u8::from(level >= 18);
            let wis = self.d.mods[Ability::Wis.index()];
            let text = format!("30 фт · {dice}к8{wis:+}, вред — спасбросок Тел");
            let a = self.pooled(
                "divine-spark",
                "Божественная искра",
                &text,
                ACTION,
                "channel-divinity",
            );
            a.aim = ActionAim::Token;
            a.choices = vec![
                choice("heal", "Лечить"),
                choice("radiant", "Излучение"),
                choice("necrotic", "Некротика"),
            ];
        }
        if self.sub("life", 3) {
            let text = format!(
                "{} хитов раненым в 30 фт, не выше половины их максимума",
                u16::from(level) * 5
            );
            self.pooled(
                "preserve-life",
                "Сохранение жизни",
                &text,
                ACTION,
                "channel-divinity",
            );
        }
        if self.is("cleric", 10) {
            let list = crate::rules::srd().spells.iter().filter(|sp| {
                (1..=5).contains(&sp.level)
                    && sp.classes.iter().any(|c| c == "cleric")
                    && !sp.time.to_lowercase().contains("реакц")
            });
            let mut choices: Vec<_> = list
                .map(|sp| choice(&sp.id, format!("{} · {} круг", sp.name, sp.level)))
                .collect();
            choices.sort_by(|a, b| a.name.cmp(&b.name));
            let text = "следующее заклинание жреца до 5 круга — без ячейки и материалов";
            let id = "divine-intervention";
            self.pooled(id, "Божественное вмешательство", text, "", id)
                .choices = choices;
        }
    }

    fn rogue(&mut self) {
        if self.is("rogue", 3) {
            let text = "преимущество следующей атаки · до неё нельзя двигаться, после — скорость 0";
            self.add("steady-aim", "Точное прицеливание", text, BONUS);
        }
        if self.sub("thief", 3) {
            let text = "бонусным действием: магические предметы — в разделе «Предметы»";
            self.add("fast-hands", "Быстрые руки", text, BONUS).choices = vec![
                choice("sleight", "Ловкость рук"),
                choice("utilize", "Использовать предмет"),
            ];
        }
    }

    fn barbarian(&mut self) {
        let level = self.s.class_level("barbarian");
        if self.is("barbarian", 2) {
            let text = "преимущество вашим атакам Силой и врагам по вам, до вашего следующего хода";
            self.toggle("reckless", "Безрассудная атака", text);
        }
        if self.is("barbarian", 9) {
            let open: Vec<_> = BRUTAL.iter().filter(|e| e.2 <= level).collect();
            let mut choices = Vec::new();
            if level < 17 {
                choices.extend(open.iter().map(|e| choice(e.0, e.1)));
            } else {
                // С 17 уровня — два разных эффекта сразу.
                for (i, a) in open.iter().enumerate() {
                    for b in &open[i + 1..] {
                        choices.push(choice(
                            format!("{}+{}", a.0, b.0),
                            format!("{} и {}", a.1, b.1),
                        ));
                    }
                }
            }
            let dice = if level < 17 { 1 } else { 2 };
            let text = format!("вместо преимущества одной атаки: +{dice}к10 и эффект");
            self.toggle("brutal", "Жестокий удар", text).choices = choices;
        }
        if self.sub("berserker", 14) {
            let id = "intimidating-presence";
            let own = self.left(id) > 0;
            let rage = self.left("rage");
            let dc = 8 + self.d.mods[Ability::Str.index()] + self.d.prof as i8;
            let price = if own {
                "без затрат".to_owned()
            } else {
                format!("1 ярость из {rage}")
            };
            let text = format!("враги в 30 фт · Мудрость СЛ {dc}, испуг на минуту · {price}");
            self.add(id, "Пугающее присутствие", text, BONUS)
                .unavailable = (!own && rage == 0).then(|| "Нужен долгий отдых или ярость.".into());
        }
    }

    fn wizard(&mut self) {
        if self.sub("evoker", 14) {
            let used = self
                .s
                .resources_spent
                .get("overchannel")
                .copied()
                .unwrap_or(0);
            let text = if used == 0 {
                "следующее заклинание 1–5 круга: наибольший урон, без вреда себе".to_owned()
            } else {
                let n = used + 1;
                format!("наибольший урон · вам {n}к12 некротической энергией за круг")
            };
            self.toggle("overchannel", "Перегрузка", text);
        }
    }

    fn paladin(&mut self) {
        let level = self.s.class_level("paladin");
        if self.is("paladin", 1) {
            let pool = self.left("lay-on-hands");
            let a = self.pooled(
                "lay-on-hands",
                "Возложение рук",
                "касание",
                BONUS,
                "lay-on-hands",
            );
            a.aim = ActionAim::Token;
            a.helpful = true;
            a.verb = Some("Исцелить".into());
            a.amount = pool;
            a.variants = CURES
                .iter()
                .filter(|c| c.2 <= level)
                .map(|c| choice(c.0, c.1))
                .collect();
        }
        let channel = crate::hero::progress::channel(self.s, "paladin");
        if self.is("paladin", 3) {
            let text = "10 минут: где исчадия, небожители и нежить в 60 фт";
            self.pooled("divine-sense", "Божественное чувство", text, BONUS, channel);
        }
        if self.is("paladin", 9) {
            let most = self.d.mods[Ability::Cha.index()].max(1) as u8;
            let text = format!("до {most} врагов в 60 фт · Мудрость, испуг на минуту или до урона");
            let a = self.pooled("abjure-foes", "Отречение врагов", &text, ACTION, channel);
            a.aim = ActionAim::Token;
            a.targets = most;
            a.verb = Some("Отречь".into());
        }
        if self.sub("devotion", 3) {
            let cha = self.d.mods[Ability::Cha.index()].max(1);
            let text = format!("+{cha} к атакам рукопашным оружием на 10 минут");
            self.pooled("sacred-weapon", "Священное оружие", &text, "", channel);
        }
        if self.sub("devotion", 20) {
            let id = "holy-nimbus";
            let own = self.left(id) > 0;
            let slot = crate::casting::free_slots(self.s, self.d, 5) > 0;
            let price = if own {
                "без затрат"
            } else {
                "ячейка 5 круга"
            };
            let text = format!("10 минут: аура жжёт врагов · {price}");
            self.add(id, "Святой нимб", text, BONUS).unavailable =
                (!own && !slot).then(|| "Нужен долгий отдых или ячейка 5 круга.".into());
        }
    }

    fn monk(&mut self) {
        let level = self.s.class_level("monk");
        if self.is("monk", 1) {
            let a = self.add(
                "martial-strike",
                "Удар рукой",
                "ещё один безоружный удар",
                BONUS,
            );
            a.aim = ActionAim::Token;
            a.verb = Some("Ударить".into());
        }
        let fleet = if self.sub("open-hand", 11) {
            " · даром после другого бонусного действия"
        } else {
            ""
        };
        if self.is("monk", 2) {
            let n = if level >= 10 { "три" } else { "два" };
            let focus = ("focus", 1);
            let text = format!("{n} безоружных удара");
            self.paid("flurry", "Шквал ударов", &text, BONUS, focus);
            self.paid(
                "patient-defense",
                "Терпеливая защита",
                "Отход и Уклонение",
                BONUS,
                focus,
            );
            let text = format!("Отход и Рывок{fleet}");
            self.paid("wind-step", "Шаг ветра", &text, BONUS, focus);
        }
        if self.sub("open-hand", 6) {
            let die = match level {
                ..=10 => 8,
                11..=16 => 10,
                _ => 12,
            };
            let wis = self.d.mods[Ability::Wis.index()];
            let text = format!("+1к{die}{wis:+} хитов");
            self.pooled("wholeness", "Целостность тела", &text, BONUS, "wholeness");
        }
        if self.is("monk", 18) {
            let text = "в начале хода: минуту сопротивление всему, кроме силового поля";
            self.paid(
                "superior-defense",
                "Превосходная защита",
                text,
                "",
                ("focus", 3),
            );
        }
        if self.sub("open-hand", 17) {
            let text = "прервать вибрации: 10к12 урона, Телосложение — половина";
            self.add("quiver-end", "Дрожащая ладонь", text, ACTION);
        }
    }

    fn ranger(&mut self) {
        if self.is("ranger", 10) {
            let wis = self.d.mods[Ability::Wis.index()].max(1);
            let text = format!("1к8+{wis} временных хитов");
            self.pooled("tireless", "Неутомимый", &text, ACTION, "tireless");
        }
        if self.is("ranger", 14) {
            let text = "невидимость до конца следующего хода";
            self.pooled(
                "natures-veil",
                "Покров природы",
                text,
                BONUS,
                "natures-veil",
            );
        }
    }

    fn bard(&mut self) {
        let id = "bardic-inspiration";
        if self.is("bard", 1) {
            let die = match self.s.class_level("bard") {
                ..=4 => 6,
                5..=9 => 8,
                10..=14 => 10,
                _ => 12,
            };
            let text = format!("союзник в 60 фт получает 1к{die} на час");
            let a = self.pooled("inspire", "Бардовское вдохновение", &text, BONUS, id);
            a.aim = ActionAim::Token;
            a.helpful = true;
            a.verb = Some("Вдохновить".into());
        }
        if self.is("bard", 5) {
            let choices = circles(self.s, self.d, 9);
            let full = self
                .d
                .resources
                .iter()
                .any(|r| r.id == id && r.remaining == r.max);
            let a = self.add(
                "inspiration-font",
                "Источник вдохновения",
                "ячейка вместо кости",
                "",
            );
            a.unavailable = if full {
                Some("Все кости вдохновения на месте.".into())
            } else {
                choices.is_empty().then(|| "Нет свободных ячеек.".into())
            };
            a.choices = choices;
        }
    }

    fn druid(&mut self) {
        let shape = "wild-shape";
        if self.is("druid", 2) {
            let forms: Vec<_> = self
                .s
                .forms
                .iter()
                .filter(|f| !f.beast.is_empty())
                .map(|f| choice(&f.id, &f.name))
                .collect();
            let worn = !self.s.form.is_empty();
            let (tail, why) = self.stock(shape);
            let a = self.add(
                "wild-shape",
                "Дикий облик",
                format!("форма зверя{tail}"),
                BONUS,
            );
            if worn {
                a.detail = "вернуться в свой облик".into();
                a.verb = Some("Вернуться".into());
            } else {
                a.unavailable = why.or_else(|| {
                    let text = "Выберите известные облики в листе: «Повышение уровня».";
                    forms.is_empty().then(|| text.into())
                });
                a.choices = forms;
                a.verb = Some("Обернуться".into());
            }
            if let Some(rule) = crate::summons::rule("find-familiar") {
                let text = "фамильяр-фея до долгого отдыха";
                let slot = circles(self.s, self.d, 9).into_iter().next();
                let instead = slot.filter(|_| self.left(shape) == 0);
                let a = self.pooled("wild-companion", "Дикий спутник", text, ACTION, shape);
                // Обликов нет — по правилам годится ячейка заклинания.
                if let Some(slot) = instead {
                    a.detail = format!("{text} · ячейка: {}", slot.name);
                    a.unavailable = None;
                }
                a.aim = ActionAim::Cell;
                a.choices = crate::summons::choices(rule);
                a.verb = Some("Призвать".into());
            }
        }
        if self.is("druid", 5) {
            let mut choices = Vec::new();
            if self.left(shape) == 0 {
                choices.extend(
                    circles(self.s, self.d, 9)
                        .into_iter()
                        .map(|c| choice(format!("shape:{}", c.id), format!("Облик за {}", c.name))),
                );
            } else if self.left("wild-slot") > 0 && self.s.slots_used[0] > 0 {
                choices.push(choice("slot", "Ячейка 1 круга за облик"));
            }
            let text = "ячейка вместо облика или облик вместо ячейки";
            let a = self.add("wild-resurgence", "Дикое возрождение", text, "");
            a.unavailable = choices
                .is_empty()
                .then(|| "Обменивать сейчас нечего: облики ещё есть, ячейки целы.".into());
            a.choices = choices;
        }
        if self.sub("land", 3) {
            let dice = match self.s.class_level("druid") {
                ..=9 => 2,
                10..=13 => 3,
                _ => 4,
            };
            let text =
                format!("сфера 10 фт в 60 фт · {dice}к6 урона, раненому союзнику {dice}к6 хитов");
            let a = self.pooled("lands-aid", "Помощь земли", &text, ACTION, shape);
            a.aim = ActionAim::Area;
            a.area = Some(Area {
                shape: AreaShape::Sphere,
                feet: 10,
                count: None,
            });
        }
        if self.sub("land", 14) {
            let text = "куб 15 фт в 120 фт на минуту: союзникам укрытие и сопротивление";
            let a = self.pooled(
                "natures-sanctuary",
                "Святилище природы",
                text,
                ACTION,
                shape,
            );
            a.aim = ActionAim::Area;
            a.area = Some(Area {
                shape: AreaShape::Cube,
                feet: 15,
                count: None,
            });
        }
    }

    fn sorcerer(&mut self) {
        if self.is("sorcerer", 1) {
            let id = "innate-sorcery";
            let own = self.left(id) > 0;
            let points = self.is("sorcerer", 7) && self.left("sorcery") >= 2;
            let (tail, why) = self.stock(id);
            let tail = if own { tail } else { " · 2 очка".into() };
            let text = format!("минуту: СЛ +1, атаки заклинаниями с преимуществом{tail}");
            self.add(id, "Врождённое чародейство", text, BONUS)
                .unavailable = why.filter(|_| !points);
        }
        if !self.is("sorcerer", 2) {
            return;
        }
        let left = self.left("sorcery");
        let picks = crate::options::picks(&self.s.clone(), "metamagic").to_vec();
        let all = crate::options::groups()
            .iter()
            .find(|g| g.id == "metamagic");
        for o in all.into_iter().flat_map(|g| &g.options) {
            // «Усиленное» и «Ищущее» спрашивают карточкой после броска.
            if !picks.contains(&o.id) || matches!(o.id.as_str(), "empowered" | "seeking") {
                continue;
            }
            let cost = meta_cost(&o.id);
            let text = o.text.split_once(": ").map_or(o.text.as_str(), |(_, t)| t);
            let word = if cost == 1 { "очко" } else { "очка" };
            let detail = format!("{cost} {word} из {left} · следующее заклинание: {text}");
            let a = self.toggle(&format!("meta:{}", o.id), &o.name, detail);
            a.unavailable = (left < cost).then(|| "Не хватает очков чародейства.".into());
            if o.id == "transmuted" {
                a.choices = ELEMENTS
                    .iter()
                    .map(|(id, name)| choice(*id, *name))
                    .collect();
            }
        }
        let mut choices: Vec<_> = circles(self.s, self.d, 9)
            .into_iter()
            .filter(|_| {
                self.s
                    .resources_spent
                    .get("sorcery")
                    .is_some_and(|n| *n > 0)
            })
            .map(|c| choice(format!("points:{}", c.id), format!("{} → очки", c.name)))
            .collect();
        for (circle, (price, level)) in (1..).zip(MAKE_SLOT) {
            if self.s.class_level("sorcerer") >= level && left >= price {
                choices.push(choice(
                    format!("slot:{circle}"),
                    format!("{price} очков → {circle} круг"),
                ));
            }
        }
        let text = "ячейку в очки — без затрат, очки в ячейку — бонусным действием";
        let a = self.add("sorcery-font", "Источник магии", text, "");
        a.unavailable = choices
            .is_empty()
            .then(|| "Обменивать сейчас нечего.".into());
        a.choices = choices;
    }

    fn warlock(&mut self) {
        if self.is("warlock", 2) {
            let spent = self.s.slots_used.iter().any(|n| *n > 0);
            let all = self.s.class_level("warlock") >= 20;
            let text = if all {
                "минута обряда: все ячейки договора"
            } else {
                "минута обряда: половина ячеек договора"
            };
            let id = "magical-cunning";
            let a = self.pooled(id, "Магическая хитрость", text, "", id);
            if a.unavailable.is_none() && !spent {
                a.unavailable = Some("Все ячейки договора на месте.".into());
            }
        }
    }

    fn species(&mut self) {
        let level = self.s.level;
        let prof = self.d.prof;
        match self.s.species.as_str() {
            "dragonborn" => {
                let dice = 1 + u8::from(level >= 5) + u8::from(level >= 11) + u8::from(level >= 17);
                let dc = 8 + self.d.mods[Ability::Con.index()] + prof as i8;
                let shapes = [
                    ("breath-cone", "Оружие дыхания: конус", AreaShape::Cone, 15),
                    ("breath-line", "Оружие дыхания: линия", AreaShape::Line, 30),
                ];
                for (id, name, shape, feet) in shapes {
                    let text = format!("вместо одной атаки · {dice}к10 · Ловкость СЛ {dc}");
                    let a = self.pooled(id, name, &text, ACTION, "breath");
                    a.aim = ActionAim::Area;
                    a.area = Some(Area {
                        shape,
                        feet,
                        count: None,
                    });
                    a.or_cost = vec!["multiattack".into()];
                    a.verb = Some("Выдохнуть".into());
                }
            }
            "dwarf" => {
                let text = "10 минут: чувство вибрации 60 фт на камне";
                self.pooled("stonecunning", "Знание камня", text, BONUS, "stonecunning");
            }
            "goliath" => {
                if level >= 5 {
                    let text = "10 минут: Большой размер, +10 фт, преимущество проверкам Силы";
                    self.pooled("large-form", "Большая форма", text, BONUS, "large-form");
                }
                if self.s.lineage == "cloud" {
                    let a = self.pooled(
                        "cloud-jaunt",
                        "Прыжок облака",
                        "телепорт 30 фт",
                        BONUS,
                        "giant",
                    );
                    a.aim = ActionAim::Cell;
                    a.verb = Some("Переместиться".into());
                }
            }
            "orc" => {
                let text = format!("Рывок и {prof} временных хитов");
                self.pooled(
                    "adrenaline",
                    "Прилив адреналина",
                    &text,
                    BONUS,
                    "adrenaline",
                );
            }
            _ => {}
        }
    }
}

/// Стихии «Преобразованного заклинания».
pub const ELEMENTS: [(&str, &str); 6] = [
    ("кислот", "Кислота"),
    ("холод", "Холод"),
    ("огн", "Огонь"),
    ("электр", "Электричество"),
    ("яд", "Яд"),
    ("зву", "Звук"),
];

/// Цена варианта метамагии в очках чародейства.
pub fn meta_cost(id: &str) -> u8 {
    match id {
        "heightened" | "quickened" => 2,
        _ => 1,
    }
}

/// Все умения-действия героя.
pub fn actions(s: &Sheet, d: &Derived) -> Vec<HeroAction> {
    let mut list = List {
        s,
        d,
        out: Vec::new(),
    };
    for class in s.classes() {
        match class.class {
            "fighter" => list.fighter(),
            "cleric" => list.cleric(),
            "rogue" => list.rogue(),
            "barbarian" => list.barbarian(),
            "wizard" => list.wizard(),
            "paladin" => list.paladin(),
            "monk" => list.monk(),
            "ranger" => list.ranger(),
            "bard" => list.bard(),
            "druid" => list.druid(),
            "sorcerer" => list.sorcerer(),
            "warlock" => list.warlock(),
            _ => {}
        }
    }
    list.species();
    list.out
}
