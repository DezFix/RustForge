//! Вопросы посреди действия (SRD 5.2.1): «Легендарное сопротивление» после
//! провала, «Божественная кара» после попадания, «Упорный» воина. Решают,
//! уже увидев бросок, но до последствий. Поэтому действие прерывается раньше,
//! чем что-то сохранит, а после ответа выполняется заново на тех же костях с
//! принятым решением.
use super::reaction::{Offer, choice};
use super::*;
use rustforge_protocol::combat::{PROMPT_PASS, PromptOption};
use rustforge_system_api::CombatWait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;

/// Служебный отказ: действие ждёт решения.
const ASKED: &str = "\u{1}resist";
const SUCCEED: &str = "resist";

/// Что выполняется и что придётся повторить после ответа.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub(crate) enum Deed {
    /// Намерение участника.
    Msg {
        actor: String,
        msg: Value,
        counter: Counter,
    },
    /// Ответ на карточку реакции.
    Answer {
        actor: String,
        option: String,
        wait: Box<CombatWait>,
    },
    /// Кнопка карточки в летописи.
    Button {
        actor: String,
        entry: u32,
        button: String,
        tokens: Vec<String>,
    },
    /// Смена хода.
    Turn {
        ended: Option<String>,
        started: Option<String>,
    },
    /// Токен прошёл по зонам заклинаний, затем по паутине и шипам.
    Zones {
        token: String,
        path: Vec<[i32; 2]>,
    },
    Webs {
        token: String,
        path: Vec<[i32; 2]>,
    },
    /// Сработала ловушка.
    Trap {
        scene: String,
        note: String,
        token: String,
    },
    /// Действие зоны карты.
    Trigger {
        scene: String,
        token: String,
        title: String,
        rule: Value,
    },
    /// Игла в замке.
    Needle {
        token: String,
    },
}

/// Прерванное действие: зерно костей и решения по номерам вопросов.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Case {
    deed: Deed,
    seed: u64,
    #[serde(default)]
    decided: Vec<(u32, Option<String>)>,
    /// Действие началось вне боя: ход за него не платит.
    #[serde(default)]
    free: bool,
}

/// Чем платит выбравший: списывается сразу, до повтора действия.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "price", rename_all = "camelCase")]
pub(in crate::play) enum Price {
    /// Запас умения героя: столько единиц.
    Pool { id: String, n: u8 },
    /// Реакция того, кто отвечает.
    Reaction,
    /// Ячейка заклинания этого круга.
    Slot { level: u8 },
    /// Кость хитов.
    HitDie,
    /// Эффект на токене: кость вдохновения.
    Effect { condition: String },
    /// Использование «Легендарного сопротивления».
    Legendary,
    /// Ресурс своего хода: бонусное действие.
    Turn { resource: String },
    /// Не показывать карточки удара до конца хода.
    Hush,
}

pub(super) fn pool(id: &str, n: u8) -> Vec<Price> {
    vec![Price::Pool { id: id.into(), n }]
}

/// Вопрос посреди действия.
#[derive(Default)]
pub(super) struct Question {
    /// Кто решает: владелец этого токена.
    pub token: String,
    /// О ком речь в начале строки.
    pub who: String,
    pub title: String,
    pub text: String,
    /// Варианты: id, подпись, цена.
    pub options: Vec<(String, String, Vec<Price>)>,
    /// Подпись отказа; пусто — «Не сейчас».
    pub pass: String,
    /// Ждать без таймера (решения мастера).
    pub patient: bool,
    /// Вопрос начинает бой, если его ещё нет.
    pub begins: bool,
}

impl Question {
    pub fn new(t: &Token, title: &str, text: impl Into<String>) -> Self {
        Self {
            token: t.id.clone(),
            who: t.name.clone(),
            title: title.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    pub fn option(mut self, id: &str, label: impl Into<String>, price: Vec<Price>) -> Self {
        debug_assert!(
            self.options.iter().all(|(other, ..)| other != id),
            "два ответа с одним id: {id}"
        );
        self.options.push((id.into(), label.into(), price));
        self
    }
}

struct Asked {
    call: u32,
    question: Question,
}

#[derive(Default)]
struct Desk {
    calls: u32,
    decided: Vec<(u32, Option<String>)>,
    asked: Option<Asked>,
    /// Часть действия уже сохранена: повторить его нельзя.
    settled: bool,
}

thread_local! {
    /// Действие, спасброски которого можно отложить. Вызов системы идёт в
    /// одном потоке; вне действия (`None`) никого не спрашивают.
    static DESK: RefCell<Option<Desk>> = const { RefCell::new(None) };
}

/// Закрывает стол, даже если действие оборвалось паникой.
struct Seat;

impl Seat {
    fn take(decided: Vec<(u32, Option<String>)>) -> Self {
        let desk = Desk {
            decided,
            ..Default::default()
        };
        DESK.with(|d| *d.borrow_mut() = Some(desk));
        Self
    }

    fn leave(self) -> Option<Asked> {
        let asked = DESK.with(|d| d.borrow_mut().take()).and_then(|d| d.asked);
        // Действие повторится с начала: незаписанные последствия забываются.
        class::save::forget();
        asked
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        DESK.with(|d| *d.borrow_mut() = None);
    }
}

pub(super) fn busy() -> bool {
    DESK.with(|d| d.borrow().is_some())
}

/// Изменения сохранены: дальше действие идёт без остановок.
pub(super) fn settled() {
    DESK.with(|d| {
        if let Some(desk) = d.borrow_mut().as_mut() {
            desk.settled = true;
        }
    });
}

/// Сохранить то, что вернётся само, если действие прервётся (цена хода).
pub(super) fn refundable<T>(run: impl FnOnce() -> T) -> T {
    let before = DESK.with(|d| d.borrow().as_ref().map(|desk| desk.settled));
    let out = run();
    if let Some(before) = before {
        DESK.with(|d| {
            if let Some(desk) = d.borrow_mut().as_mut() {
                desk.settled = before;
            }
        });
    }
    out
}

pub(super) fn of_ability(ability: Ability) -> &'static str {
    match ability {
        Ability::Str => "Силы",
        Ability::Dex => "Ловкости",
        Ability::Con => "Телосложения",
        Ability::Int => "Интеллекта",
        Ability::Wis => "Мудрости",
        Ability::Cha => "Харизмы",
    }
}

/// Задать вопрос посреди действия. `None` — не спрошено или отказ; ошибка
/// прерывает действие до ответа. Вызывать при каждом поводе: по порядку
/// вызовов ответы находят свои вопросы.
pub(super) fn consult(ask: impl FnOnce() -> Option<Question>) -> R<Option<String>> {
    DESK.with(|d| {
        let mut desk = d.borrow_mut();
        let Some(desk) = desk.as_mut() else {
            return Ok(None);
        };
        desk.calls += 1;
        let call = desk.calls;
        if let Some((_, answer)) = desk.decided.iter().find(|(n, _)| *n == call) {
            return Ok(answer.clone());
        }
        if desk.settled {
            return Ok(None);
        }
        let Some(question) = ask().filter(|q| !q.options.is_empty()) else {
            return Ok(None);
        };
        desk.asked = Some(Asked { call, question });
        Err(ASKED.into())
    })
}

/// Итог спасброска с учётом «Легендарного сопротивления». Ошибка `ASKED`
/// прерывает действие, пока мастер не решит.
pub(super) fn verdict(
    w: &World,
    t: &Token,
    ability: Ability,
    dc: u8,
    (passed, value): (bool, Option<i32>),
) -> R<(bool, Option<i32>)> {
    if passed {
        return Ok((true, value));
    }
    let answer = consult(|| {
        let (_, left) = w.token(&t.id).and_then(limited::legendary)?;
        let text = format!("{} Осталось: {left}.", failure(ability, dc, value));
        let mut q = Question::new(t, "Легендарное сопротивление", text);
        q.pass = "Провалить".into();
        (q.patient, q.begins) = (true, true);
        (left > 0).then(|| q.option(SUCCEED, "Преуспеть", vec![Price::Legendary]))
    })?;
    Ok((answer.is_some(), value))
}

/// «проваливает спасбросок Мудрости: 9 против СЛ 15.»
pub(super) fn failure(ability: Ability, dc: u8, value: Option<i32>) -> String {
    let value = value.map_or_else(
        || format!("автопровал, СЛ {dc}"),
        |v| format!("{v} против СЛ {dc}"),
    );
    format!("проваливает спасбросок {}: {value}.", of_ability(ability))
}

impl Ctx<'_> {
    /// Выполнить действие без мира под замком; может остановиться на вопросе.
    pub(crate) fn judge(&self, deed: Deed) -> R<Option<Resume>> {
        if busy() {
            return self.perform(&deed);
        }
        let (seed, free) = {
            let w = self.lock();
            (w.rng.get_seed(), w.combat.is_none())
        };
        self.play(Case {
            deed,
            seed,
            decided: Vec::new(),
            free,
        })
    }

    fn play(&self, mut case: Case) -> R<Option<Resume>> {
        loop {
            self.lock().rng.seed(case.seed);
            let seat = Seat::take(case.decided.clone());
            self.free.set(case.free);
            let out = self.perform(&case.deed);
            self.free.set(false);
            let Some(asked) = seat.leave() else {
                return out;
            };
            // Карточке нужен бой: удар по боссу его и начинает.
            let begins =
                asked.question.begins && case.free && matches!(case.deed, Deed::Msg { .. });
            let mut w = self.lock();
            if w.combat.is_none() && begins {
                let scene = w
                    .find_token(&asked.question.token)
                    .map(|(si, _)| w.scenes[si].scene.id.clone())
                    .ok_or(NO_TOKEN)?;
                let wait = question(&case, &asked);
                drop(w);
                self.host.ensure_combat(&scene, Some(wait))?;
                return Ok(None);
            }
            if self.ask(&mut w, &case, &asked)? {
                return Ok(None);
            }
            case.decided.push((asked.call, None));
        }
    }

    /// То же, когда мир уже под замком (ход, переход, ловушка). `false` —
    /// действие ждёт ответа.
    pub(crate) fn judge_in(&self, w: &mut World, deed: Deed) -> R<bool> {
        let case = Case {
            deed,
            seed: w.rng.get_seed(),
            decided: Vec::new(),
            free: false,
        };
        self.play_in(w, case)
    }

    fn play_in(&self, w: &mut World, mut case: Case) -> R<bool> {
        loop {
            w.rng.seed(case.seed);
            let seat = Seat::take(case.decided.clone());
            let out = self.perform_in(w, &case.deed);
            let Some(asked) = seat.leave() else {
                out?;
                break;
            };
            if self.ask(w, &case, &asked)? {
                return Ok(false);
            }
            case.decided.push((asked.call, None));
        }
        // Продолжение, у которого уже свои спасброски и свои записи.
        match case.deed {
            Deed::Zones { token, path } => self.judge_in(w, Deed::Webs { token, path }),
            Deed::Turn {
                started: Some(id), ..
            } => {
                self.waver(w, &id)?;
                self.obey(w, &id).map(|()| true)
            }
            _ => Ok(true),
        }
    }

    fn perform(&self, deed: &Deed) -> R<Option<Resume>> {
        match deed {
            Deed::Msg {
                actor,
                msg,
                counter,
            } => {
                let msg = serde_json::from_value(msg.clone())
                    .map_err(|_| "Неизвестное намерение.".to_owned())?;
                self.counter.set(*counter);
                let done = self.dispatch_now(actor, msg);
                self.counter.set(Counter::Ask);
                done.map(|()| None)
            }
            Deed::Answer {
                actor,
                option,
                wait,
            } => self.answer_now(actor, option, wait),
            Deed::Button {
                actor,
                entry,
                button,
                tokens,
            } => {
                let entry = self
                    .lock()
                    .chat
                    .iter()
                    .find(|e| e.id == *entry)
                    .cloned()
                    .ok_or("Карточка уже изменилась.")?;
                self.card_button(actor, &entry, button, tokens)
                    .map(|()| None)
            }
            _ => {
                let mut w = self.lock();
                self.perform_in(&mut w, deed).map(|()| None)
            }
        }
    }

    fn perform_in(&self, w: &mut World, deed: &Deed) -> R {
        match deed {
            Deed::Turn { ended, started } => {
                self.turn_effects(w, ended.as_deref(), started.as_deref())
            }
            Deed::Zones { token, path } => self.enter_zones(w, token, path),
            Deed::Webs { token, path } => self.cross_fields(w, token, path, false),
            Deed::Trap { scene, note, token } => self.spring_trap(w, scene, note, token),
            Deed::Trigger {
                scene,
                token,
                title,
                rule,
            } => self.pull_trigger(w, scene, token, title, rule),
            Deed::Needle { token } => self.sting(w, token),
            _ => Err("Мир уже занят.".into()),
        }
    }

    /// Показать карточку. `false` — боя нет или он уже ждёт другого решения:
    /// всё идёт как при отказе.
    fn ask(&self, w: &mut World, case: &Case, asked: &Asked) -> R<bool> {
        let answering = matches!(case.deed, Deed::Answer { .. });
        let Some(mut combat) = w
            .combat
            .clone()
            .filter(|c| c.waiting.is_none() || answering)
        else {
            return Ok(false);
        };
        combat.waiting = Some(question(case, asked));
        self.save_fight(w, combat)?;
        Ok(true)
    }

    /// Решено: списать цену и довести действие до конца.
    pub(super) fn resolve_resist(
        &self,
        wait: &CombatWait,
        mut case: Case,
        call: u32,
        prices: &[(String, Vec<Price>)],
        option: &str,
    ) -> R<Option<Resume>> {
        let answer = (option != PROMPT_PASS).then(|| option.to_owned());
        {
            let mut w = self.lock();
            let mut combat = w.combat.clone().ok_or("Бой окончен.")?;
            combat.waiting = None;
            let mut edits = Changes {
                combat: Some(combat),
                ..Default::default()
            };
            let mut records = Vec::new();
            let due = prices.iter().filter(|(id, _)| answer.as_ref() == Some(id));
            for price in due.flat_map(|(_, list)| list) {
                charge(&w, &mut edits, &mut records, &wait.token, price)?;
            }
            self.commit_battle(&mut w, edits, &records, None)?;
        }
        case.decided.push((call, answer));
        let actor = match &case.deed {
            Deed::Msg { actor, .. } | Deed::Answer { actor, .. } | Deed::Button { actor, .. } => {
                Some(actor.clone())
            }
            _ => None,
        };
        let done = match case.deed {
            Deed::Turn { .. }
            | Deed::Zones { .. }
            | Deed::Webs { .. }
            | Deed::Trap { .. }
            | Deed::Trigger { .. }
            | Deed::Needle { .. } => {
                let mut w = self.lock();
                self.play_in(&mut w, case).map(|_| None)
            }
            _ => self.play(case),
        };
        let resume = match (done, actor) {
            (Ok(resume), _) => resume,
            // Отказ — тому, чьё действие, а не ответившему мастеру.
            (Err(reason), Some(actor)) => {
                self.send(Outbound::to(
                    Visibility::Only(vec![actor]),
                    rustforge_protocol::ServerMsg::Denied { reason },
                ));
                None
            }
            (Err(reason), None) => return Err(reason),
        };
        self.pump_queue()?;
        Ok(resume)
    }
}

/// Списать цену ответа с того, кто отвечал.
pub(super) fn charge(
    w: &World,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
    token: &str,
    price: &Price,
) -> R {
    let t = w.token(token).cloned().ok_or(NO_TOKEN)?;
    let mut with_hero = |run: &mut dyn FnMut(&mut Character) -> R| -> R {
        let index = t
            .character
            .as_deref()
            .and_then(|id| w.hero_index(id))
            .ok_or("Выберите героя.")?;
        let mut hero = edits
            .heroes
            .get(&index)
            .map_or_else(|| w.hero(index), parse_hero);
        run(&mut hero)?;
        hero.derived = hero::derive(&hero.sheet);
        edits.stage_hero(w, index, hero, false);
        Ok(())
    };
    match price {
        Price::Pool { id, n } => with_hero(&mut |hero| {
            for _ in 0..*n {
                turn::spend_pool(hero, id)?;
            }
            Ok(())
        }),
        Price::Slot { level } => {
            let index = t.character.as_deref().and_then(|id| w.hero_index(id));
            let index = index.ok_or("Выберите героя.")?;
            let hero = edits
                .heroes
                .get(&index)
                .map_or_else(|| w.hero(index), parse_hero);
            check_slot_turn(w, &hero.id, Some(*level))?;
            if crate::casting::free_slots(&hero.sheet, &hero.derived, *level) == 0 {
                return Err(format!("Нет свободной ячейки {level} круга."));
            }
            spend_cast_slot(w, edits, Some((index, *level)));
            Ok(())
        }
        Price::Turn { resource } => {
            let combat = w.combat.as_ref().ok_or("Бой окончен.")?;
            let combat = edits.combat.get_or_insert_with(|| combat.clone());
            combat.spend(true, token, resource, 1)
        }
        Price::Hush => {
            let pos = w.find_token(token).ok_or(NO_TOKEN)?;
            class::mark(w, edits.token(w, pos), class::HUSH);
            Ok(())
        }
        Price::HitDie => with_hero(&mut |hero| {
            let die = hero::best_die(&hero.sheet).ok_or("Кости хитов кончились.")?;
            hero::spend_dice(&mut hero.sheet, die, 1)
        }),
        Price::Reaction => {
            let combat = w.combat.as_ref().ok_or("Бой окончен.")?;
            let combat = edits.combat.get_or_insert_with(|| combat.clone());
            combat.spend(true, token, "reaction", 1)
        }
        Price::Effect { condition } => {
            let pos = w.find_token(token).ok_or(NO_TOKEN)?;
            let effects = &mut edits.token(w, pos).effects;
            if let Some(i) = effects.iter().position(|e| &e.condition == condition) {
                effects.remove(i);
            }
            Ok(())
        }
        Price::Legendary => {
            let (key, _) = limited::legendary(&t)
                .filter(|(_, left)| *left > 0)
                .ok_or("Легендарное сопротивление уже потрачено.")?;
            limited::spend(w, edits, &t.id, &key);
            let audience = if w.player_sees(&t.id) {
                Audience::Public
            } else {
                Audience::Master
            };
            let text = format!("{} · Легендарное сопротивление: спасбросок удался", t.name);
            records.push(kinds::note(w, audience, text, records.len()));
            Ok(())
        }
    }
}

fn question(case: &Case, asked: &Asked) -> CombatWait {
    let q = &asked.question;
    let options: Vec<PromptOption> = q
        .options
        .iter()
        .map(|(id, label, _)| choice(id, label.clone()))
        .collect();
    let prices = q
        .options
        .iter()
        .filter(|(_, _, price)| !price.is_empty())
        .map(|(id, _, price)| (id.clone(), price.clone()))
        .collect();
    CombatWait {
        reason: if q.patient {
            "Подождите: мастер решает исход спасброска.".into()
        } else {
            format!("Подождите: решается «{}».", q.title)
        },
        id: rustforge_system_api::new_id(),
        token: q.token.clone(),
        who: q.who.clone(),
        text: q.text.clone(),
        options,
        title: Some(q.title.clone()),
        pass: Some(if q.pass.is_empty() {
            "Не сейчас".into()
        } else {
            q.pass.clone()
        }),
        patient: q.patient,
        data: serde_json::to_value(Offer::Resist {
            case: Box::new(case.clone()),
            call: asked.call,
            prices,
        })
        .expect("прерванное действие сериализуется"),
        ..Default::default()
    }
}
