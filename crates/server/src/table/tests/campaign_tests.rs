//! Ведение кампании: показ выбранным, сохранённые встречи, задания, заметки
//! группы и итоги сессии.

use super::automation_tests::{allowed, foe};
use super::turn_tests::{Fight, hero};
use super::*;
use rustforge_dnd5e::actions::{LootDrop, ProgressAction};
use rustforge_dnd5e::economy::Stash;
use rustforge_protocol::campaign::{
    EncounterDraft, Handout, NotesVersion, PartyNotes, Quest, QuestDraft, QuestGoal, SessionRecap,
};
use rustforge_protocol::travel::TravelAction;
use rustforge_protocol::wiki::{JournalPage, WikiDraft, WikiSection};
use serde_json::json;

const HOUR: i64 = 3_600_000;

fn two_players() -> (Arc<Table>, tempfile::TempDir, String, String) {
    let (t, dir) = table();
    let anya = t.join("Аня", "", "one").unwrap().player.id;
    let dima = t.join("Дима", "", "two").unwrap().player.id;
    (t, dir, anya, dima)
}

/// Намерение и всё, что после него пришло каждому.
fn send(t: &Table, who: &str, msg: ClientMsg, viewers: &[&str]) -> Vec<Vec<ServerMsg>> {
    let mut rx: Vec<_> = viewers.iter().map(|_| t.subscribe()).collect();
    t.act(who, msg);
    viewers
        .iter()
        .zip(&mut rx)
        .map(|(v, rx)| seen(rx, v))
        .collect()
}

fn refused(t: &Table, who: &str, msg: ClientMsg) {
    let got = send(t, who, msg, &[who]);
    assert!(denied(&got[0]), "должно быть запрещено");
}

fn page(title: &str, body: &str, secret: bool) -> JournalPage {
    JournalPage {
        id: String::new(),
        title: title.into(),
        body: body.into(),
        secret,
    }
}

fn letter(t: &Table) {
    allowed(
        t,
        MASTER_ID,
        ClientMsg::WikiSave {
            id: Some("world/letter".into()),
            draft: WikiDraft {
                section: WikiSection::Plot,
                title: "Письмо барона".into(),
                summary: String::new(),
                body: String::new(),
                visible: false,
                pages: vec![
                    page("Лицо", "Приезжайте к полуночи.", false),
                    page("Шифр", "Мост заминирован.", true),
                ],
                system: Default::default(),
            },
        },
    );
}

fn show(page: Option<&str>, to: &[&str], keep: bool) -> ClientMsg {
    ClientMsg::WikiShow {
        id: "world/letter".into(),
        page: page.map(Into::into),
        to: to.iter().map(|s| (*s).into()).collect(),
        keep,
    }
}

// --- показать не всем ---

#[test]
fn a_picture_is_shown_to_the_chosen_only() {
    let (t, _dir, anya, dima) = two_players();
    let asset = t.put_asset(b"not really an image", "png").unwrap();
    let image = |to: &[&String], asset: Option<&String>| ClientMsg::ShowImage {
        asset: asset.cloned(),
        to: to.iter().map(|s| (*s).clone()).collect(),
        keep: false,
    };
    let got = send(
        &t,
        MASTER_ID,
        image(&[&anya], Some(&asset)),
        &[&anya, &dima, MASTER_ID],
    );
    assert!(
        got[0]
            .iter()
            .any(|m| matches!(m, ServerMsg::ImageShown { asset: Some(a), to } if *a == asset && to.is_empty())),
        "адресату — картинка без списка остальных"
    );
    assert!(
        !format!("{:?}", got[1]).contains(&asset),
        "остальным ничего"
    );
    assert!(
        got[2]
            .iter()
            .any(|m| matches!(m, ServerMsg::ImageShown { to, .. } if *to == [anya.clone()]))
    );
    let shown = |who: &str| t.snapshot(who, None).shown_image;
    assert_eq!(shown(&anya).as_deref(), Some(asset.as_str()));
    assert_eq!(shown(&dima), None, "и при новом входе");
    // Другому — другую: первая у Ани остаётся.
    let second = t.put_asset(b"second image", "png").unwrap();
    allowed(&t, MASTER_ID, image(&[&dima], Some(&second)));
    assert_eq!(shown(&anya).as_deref(), Some(asset.as_str()));
    assert_eq!(shown(&dima).as_deref(), Some(second.as_str()));
    allowed(&t, MASTER_ID, image(&[], None));
    assert_eq!((shown(&anya), shown(&dima)), (None, None));
    refused(&t, MASTER_ID, image(&[&"nobody".to_owned()], Some(&asset)));
}

#[test]
fn an_article_opens_for_the_chosen_and_stays_in_the_journal() {
    let (t, dir, anya, dima) = two_players();
    letter(&t);
    let got = send(&t, MASTER_ID, show(None, &[&anya], true), &[&anya, &dima]);
    assert!(
        got[0]
            .iter()
            .any(|m| matches!(m, ServerMsg::WikiShown { article } if article.pages.len() == 1))
    );
    let raw = format!("{got:?}");
    assert!(!raw.contains("заминирован"), "секретная страница не ушла");
    assert!(!format!("{:?}", got[1]).contains("барона"), "Диме ничего");
    let kept = |t: &Table, who: &str| t.snapshot(who, None).handouts;
    let mine: Vec<Handout> = kept(&t, &anya);
    assert_eq!(mine.len(), 1);
    assert_eq!(
        (mine[0].title.as_str(), mine[0].to.len()),
        ("Письмо барона", 0)
    );
    assert!(kept(&t, &dima).is_empty());
    assert_eq!(kept(&t, MASTER_ID)[0].to, std::slice::from_ref(&anya));
    // То же ещё одному — запись одна, адресатов двое.
    allowed(&t, MASTER_ID, show(None, &[&dima], true));
    assert_eq!(kept(&t, MASTER_ID)[0].to, [anya.clone(), dima.clone()]);
    // Правка статьи не меняет уже показанного; журнал переживает перезапуск.
    allowed(
        &t,
        MASTER_ID,
        ClientMsg::WikiDelete {
            id: "world/letter".into(),
        },
    );
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let mine = kept(&t, &anya);
    assert!(
        mine[0].article.as_ref().unwrap().pages[0]
            .body
            .contains("полуночи")
    );
    let id = mine[0].id.clone();
    refused(&t, &anya, ClientMsg::DeleteHandout { id: id.clone() });
    allowed(&t, MASTER_ID, ClientMsg::DeleteHandout { id });
    assert!(kept(&t, &anya).is_empty());
}

#[test]
fn one_page_can_be_shown_even_a_secret_one() {
    let (t, _dir, anya, dima) = two_players();
    letter(&t);
    let got = send(
        &t,
        MASTER_ID,
        show(Some("p2"), &[&anya], false),
        &[&anya, &dima],
    );
    let shown = got[0].iter().find_map(|m| match m {
        ServerMsg::WikiShown { article } => Some(article),
        _ => None,
    });
    let pages = &shown.expect("страница показана").pages;
    assert_eq!(pages.len(), 1);
    assert!(pages[0].body.contains("заминирован") && !pages[0].secret);
    assert!(!format!("{:?}", got[1]).contains("заминирован"));
    assert!(
        t.snapshot(&anya, None).handouts.is_empty(),
        "без галочки не остаётся"
    );
    refused(&t, MASTER_ID, show(Some("p9"), &[&anya], false));
}

// --- сохранённые встречи ---

fn goblin(col: i32, row: i32) -> TokenDraft {
    let mut d = draft("Гоблин", None, false);
    d.stat = Some("goblin-warrior".into());
    (d.col, d.row) = (col, row);
    // Сохранён раненым — на карту встанет целым.
    let hp = json!({ "current": 3, "max": 10, "temp": 2 });
    d.resources
        .insert("hp".into(), serde_json::from_value(hp).unwrap());
    d
}

fn ambush(scene: &str, spots: bool) -> ClientMsg {
    ClientMsg::SaveEncounter {
        id: Some("ambush".into()),
        encounter: EncounterDraft {
            name: "  Засада на мосту ".into(),
            scene: Some(scene.into()),
            spots,
            tokens: vec![goblin(3, 4), goblin(5, 4)],
        },
    }
}

fn place(scene: &str, at: [i32; 2], ids: &[&str]) -> ClientMsg {
    ClientMsg::PlaceEncounter {
        id: "ambush".into(),
        scene_id: scene.into(),
        at,
        ids: ids.iter().map(|s| (*s).into()).collect(),
    }
}

fn cells(t: &Table, ids: &[&str]) -> Vec<(i32, i32, bool, String)> {
    let w = t.lock();
    ids.iter()
        .map(|id| {
            let k = w.token(id).expect("токен поставлен");
            (k.col, k.row, k.hidden, k.name.clone())
        })
        .collect()
}

#[test]
fn a_saved_encounter_is_placed_hidden_on_its_spots() {
    let (t, dir, anya, _) = two_players();
    let scene = active(&t);
    refused(&t, &anya, ambush(&scene, true));
    allowed(&t, MASTER_ID, ambush(&scene, true));
    assert!(
        t.snapshot(&anya, None).encounters.is_empty(),
        "игрокам не видна"
    );
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let saved = t.snapshot(MASTER_ID, None).encounters;
    assert_eq!(
        (saved.len(), saved[0].name.as_str()),
        (1, "Засада на мосту")
    );
    let got = send(
        &t,
        MASTER_ID,
        place(&scene, [0, 0], &["g1", "g2"]),
        &[&anya],
    );
    assert!(
        !format!("{:?}", got[0]).contains("Гоблин"),
        "скрыты от игроков"
    );
    let c = cells(&t, &["g1", "g2"]);
    assert_eq!((c[0].0, c[0].1, c[0].2), (3, 4, true));
    assert_eq!((c[1].0, c[1].1, c[1].2), (5, 4, true));
    assert_eq!((c[0].3.as_str(), c[1].3.as_str()), ("Гоблин 1", "Гоблин 2"));
    let hp = t.lock().token("g1").unwrap().resources["hp"];
    assert_eq!((hp.current, hp.max, hp.temp), (10, 10, 0), "ран нет");
}

#[test]
fn without_spots_the_group_stands_around_the_cell() {
    let (t, _dir, ..) = two_players();
    let scene = active(&t);
    allowed(&t, MASTER_ID, ambush(&scene, false));
    refused(&t, MASTER_ID, place("нет такой", [10, 10], &["g1", "g2"]));
    refused(&t, MASTER_ID, place(&scene, [10, 10], &["g1"]));
    assert!(t.lock().token("g1").is_none(), "не наполовину");
    allowed(&t, MASTER_ID, place(&scene, [10, 10], &["g1", "g2"]));
    let c = cells(&t, &["g1", "g2"]);
    assert_eq!(((c[0].0, c[0].1), (c[1].0, c[1].1)), ((9, 10), (11, 10)));
    allowed(
        &t,
        MASTER_ID,
        ClientMsg::DeleteEncounter {
            id: "ambush".into(),
        },
    );
    assert!(t.snapshot(MASTER_ID, None).encounters.is_empty());
}

// --- задания ---

fn goal(id: &str, text: &str, open: bool, done: bool) -> QuestGoal {
    QuestGoal {
        id: id.into(),
        text: text.into(),
        open,
        done,
    }
}

fn caravan(goals: Vec<QuestGoal>, reward_open: bool) -> ClientMsg {
    ClientMsg::SaveQuest {
        id: Some("caravan".into()),
        quest: QuestDraft {
            name: "Пропавший караван".into(),
            goals,
            reward: json!({ "gold": 200, "xp": 451 }),
            reward_open,
            done: false,
        },
    }
}

fn quests(t: &Table, who: &str) -> Vec<Quest> {
    t.snapshot(who, None).quests
}

fn stash(t: &Table) -> Stash {
    let view = serde_json::to_value(t.snapshot(MASTER_ID, None)).unwrap();
    serde_json::from_value(view["stash"].clone()).unwrap()
}

#[test]
fn players_get_only_the_open_part_of_a_quest() {
    let (t, _dir, anya, _) = two_players();
    let hidden = "Узнать, кто заплатил разбойникам";
    let goals = |first: bool| {
        vec![
            goal("a", "Осмотреть место", first, false),
            goal("b", hidden, false, false),
        ]
    };
    let got = send(&t, MASTER_ID, caravan(goals(false), false), &[&anya]);
    assert!(
        !format!("{:?}", got[0]).contains("караван"),
        "закрытое не уходит"
    );
    assert!(quests(&t, &anya).is_empty());
    let got = send(&t, MASTER_ID, caravan(goals(true), false), &[&anya]);
    let raw = format!("{:?}", got[0]);
    assert!(raw.contains("Осмотреть место") && !raw.contains(hidden) && !raw.contains("200"));
    let mine = &quests(&t, &anya)[0];
    assert_eq!((mine.goals.len(), mine.reward_text.as_str()), (1, ""));
    allowed(&t, MASTER_ID, caravan(goals(true), true));
    let mine = &quests(&t, &anya)[0];
    assert_eq!(mine.reward_text, "200 зм, 451 опыта");
    refused(&t, &anya, caravan(goals(true), true));
    // Снова всё закрыто — задание у игроков исчезает.
    let got = send(&t, MASTER_ID, caravan(goals(false), false), &[&anya]);
    assert!(
        got[0]
            .iter()
            .any(|m| matches!(m, ServerMsg::Quests { quests } if quests.is_empty()))
    );
}

#[test]
fn a_finished_quest_pays_once() {
    let f = hero("fighter", 1, |_| {});
    let xp = || f.t.lock().characters.hero(0).sheet.xp;
    let before = xp();
    allowed(
        &f.t,
        MASTER_ID,
        caravan(vec![goal("a", "Найти логово", true, false)], true),
    );
    let finish = |heroes: Vec<String>| ClientMsg::FinishQuest {
        id: "caravan".into(),
        heroes,
    };
    refused(&f.t, &f.player, finish(vec!["mage".into()]));
    refused(&f.t, MASTER_ID, finish(vec!["кто это".into()]));
    assert!(!quests(&f.t, MASTER_ID)[0].done);
    allowed(&f.t, MASTER_ID, finish(vec!["mage".into()]));
    assert_eq!(xp() - before, 451);
    assert_eq!(stash(&f.t).coins.gp, 200);
    assert!(quests(&f.t, &f.player)[0].done);
    refused(&f.t, MASTER_ID, finish(vec!["mage".into()]));
    assert_eq!(xp() - before, 451, "второй раз не платят");
    let w = f.t.lock();
    let told = |e: &rustforge_protocol::ChatEntry| {
        matches!(&e.body, ChatBody::Text { text } if text == "Задание «Пропавший караван» выполнено.")
            && e.audience == Audience::Public
    };
    assert!(w.chat.iter().any(told));
}

// --- заметки группы ---

fn notes(t: &Table) -> PartyNotes {
    t.snapshot(MASTER_ID, None).party_notes
}

fn save(text: &str) -> ClientMsg {
    ClientMsg::NotesSave { text: text.into() }
}

#[test]
fn one_writes_in_the_party_notes_and_others_see_who() {
    let (t, dir, anya, dima) = two_players();
    refused(&t, &anya, save("без спроса"));
    let got = send(&t, &anya, ClientMsg::NotesTake, &[&dima]);
    assert!(got[0].iter().any(
        |m| matches!(m, ServerMsg::PartyNotes { notes } if notes.writer.as_ref().is_some_and(|w| w.name == "Аня"))
    ));
    refused(&t, &dima, ClientMsg::NotesTake);
    refused(&t, &dima, save("перебью"));
    allowed(&t, &anya, save("Барон лжёт"));
    allowed(&t, &anya, save("Барон лжёт про мост!"));
    allowed(&t, &anya, ClientMsg::NotesRelease);
    assert_eq!(
        (notes(&t).text.as_str(), notes(&t).by.as_str()),
        ("Барон лжёт про мост!", "Аня")
    );
    allowed(&t, &dima, ClientMsg::NotesTake);
    allowed(&t, &dima, save("Долг: 15 зм Грумму"));
    allowed(&t, &dima, ClientMsg::NotesRelease);
    let history = |t: &Table| -> Vec<NotesVersion> {
        send(t, &anya, ClientMsg::NotesHistory, &[&anya])
            .remove(0)
            .into_iter()
            .find_map(|m| match m {
                ServerMsg::NotesVersions { versions } => Some(versions),
                _ => None,
            })
            .expect("версии")
    };
    let all = history(&t);
    assert_eq!(all.len(), 2, "одна версия за подход, а не за каждую букву");
    assert_eq!((all[0].by.as_str(), all[1].by.as_str()), ("Дима", "Аня"));
    allowed(&t, &anya, ClientMsg::NotesRestore { id: all[1].id });
    assert_eq!(notes(&t).text, "Барон лжёт про мост!");
    assert_eq!(history(&t).len(), 3, "возврат ничего не стирает");
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    assert_eq!(notes(&t).text, "Барон лжёт про мост!");
}

#[test]
fn the_pen_is_freed_when_the_writer_leaves() {
    let (t, _dir) = table();
    let anya = t.join("Аня", "", "one").unwrap();
    let dima = t.join("Дима", "", "two").unwrap().player.id;
    allowed(&t, &anya.player.id, ClientMsg::NotesTake);
    t.leave(&anya.player.id, anya.conn);
    assert_eq!(notes(&t).writer, None);
    allowed(&t, &dima, ClientMsg::NotesTake);
}

// --- итоги сессии ---

fn recap(t: &Table, msg: ClientMsg) -> SessionRecap {
    send(t, MASTER_ID, msg, &[MASTER_ID])
        .remove(0)
        .into_iter()
        .find_map(|m| match m {
            ServerMsg::Recap { recap } => Some(recap),
            _ => None,
        })
        .expect("черновик")
}

fn fight(f: &Fight) {
    f.start();
    f.t.act(MASTER_ID, ClientMsg::NextTurn);
    let mut w = f.t.lock();
    w.combat.as_mut().unwrap().round = 5;
    let (s, i) = w.find_token("near").unwrap();
    let hp = w.scenes[s].tokens[i].resources.get_mut("hp").unwrap();
    hp.current = 0;
}

#[test]
fn the_recap_is_gathered_from_the_session() {
    let f = hero("fighter", 1, |_| {});
    foe(&f.t, &f.scene, "near", 8, 5);
    fight(&f);
    let id = f.t.lock().combat.as_ref().unwrap().id.clone();
    let action = ProgressAction::FinishCombat {
        combat: id,
        awards: vec![rustforge_dnd5e::actions::XpAward {
            hero: "mage".into(),
            xp: 225,
        }],
        loot: vec![LootDrop {
            article: "item/javelin".into(),
            quantity: 3,
            to: None,
        }],
        coins: 4500,
        gather: false,
    };
    allowed(&f.t, MASTER_ID, Dnd5eMsg::Progress { action });
    allowed(
        &f.t,
        MASTER_ID,
        caravan(
            vec![
                goal("a", "найден след", true, true),
                goal("b", "тайное дело", false, true),
            ],
            false,
        ),
    );
    allowed(
        &f.t,
        MASTER_ID,
        ClientMsg::FinishQuest {
            id: "caravan".into(),
            heroes: Vec::new(),
        },
    );
    let mut calendar = f.t.lock().campaigns[0].calendar.clone();
    calendar.minute += 30 * 60;
    let scene = f.scene.clone();
    let action = Box::new(TravelAction::SetCalendar { scene, calendar });
    allowed(&f.t, MASTER_ID, ClientMsg::Travel { action });
    refused(&f.t, &f.player, ClientMsg::RecapOpen);
    let r = recap(&f.t, ClientMsg::RecapOpen);
    assert_eq!(r.number, 1);
    let scene = f.t.lock().scenes[0].scene.name.clone();
    let lines: Vec<&str> = r.text.lines().collect();
    assert!(
        lines.contains(&format!("Бои: {scene} (победа, 5 раундов).").as_str()),
        "{}",
        r.text
    );
    assert!(lines.contains(&"Опыт: 225."), "{}", r.text);
    assert!(r.text.contains("×3, 45 зм."), "{}", r.text);
    assert!(
        lines.contains(&"Задания: «Пропавший караван» — найден след, выполнено."),
        "{}",
        r.text
    );
    assert!(
        !r.text.contains("тайное дело"),
        "закрытая цель в итоги не попадает"
    );
    assert!(
        lines.contains(&"Прошло времени: 1 день 6 часов."),
        "{}",
        r.text
    );
}

#[test]
fn a_fight_is_named_after_the_placed_encounter() {
    let f = hero("fighter", 1, |_| {});
    allowed(&f.t, MASTER_ID, ambush(&f.scene, true));
    allowed(&f.t, MASTER_ID, place(&f.scene, [0, 0], &["g1", "near"]));
    fight(&f);
    allowed(&f.t, MASTER_ID, ClientMsg::EndCombat);
    let r = recap(&f.t, ClientMsg::RecapOpen);
    assert!(
        r.text
            .contains("Бои: Засада на мосту (прерван, 5 раундов)."),
        "{}",
        r.text
    );
}

#[test]
fn a_session_begins_after_a_six_hour_break() {
    let (t, dir, ..) = two_players();
    let first = recap(&t, ClientMsg::RecapOpen).since;
    t.lock().touch_session(first + 5 * HOUR);
    assert_eq!(
        recap(&t, ClientMsg::RecapOpen).since,
        first,
        "перерыв короткий"
    );
    // Правка черновика живёт, пока его не соберут заново.
    allowed(
        &t,
        MASTER_ID,
        ClientMsg::RecapText {
            text: "Сами напишем".into(),
        },
    );
    let r = recap(&t, ClientMsg::RecapOpen);
    assert_eq!((r.text.as_str(), r.edited), ("Сами напишем", true));
    let r = recap(
        &t,
        ClientMsg::RecapPublish {
            text: "Сами напишем".into(),
        },
    );
    let article = r.article.expect("статья журнала");
    {
        let w = t.lock();
        let a = w.wiki.get(&article).unwrap();
        assert_eq!((a.meta.title.as_str(), a.meta.visible), ("Сессия 1", true));
    }
    // Ещё раз — та же статья.
    let again = recap(
        &t,
        ClientMsg::RecapPublish {
            text: "Бои.\nОпыт.\n- раз\n- два".into(),
        },
    );
    assert_eq!(again.article.as_ref(), Some(&article));
    let body = t.lock().wiki.get(&article).unwrap().pages[0].body.clone();
    assert_eq!(body, "Бои.\n\nОпыт.\n\n- раз\n- два", "строки — абзацами");
    let last = first + 5 * HOUR;
    t.lock().touch_session(last + 6 * HOUR);
    drop(t);
    let t = Table::open(Store::open(dir.path()).unwrap(), dnd5e()).unwrap();
    let r = recap(&t, ClientMsg::RecapOpen);
    assert_eq!((r.number, r.since, r.article), (2, last + 6 * HOUR, None));
    assert_eq!(r.unpublished, None);
}

#[test]
fn an_unpublished_session_is_not_lost() {
    let (t, _dir, ..) = two_players();
    let first = recap(&t, ClientMsg::RecapOpen).since;
    allowed(
        &t,
        MASTER_ID,
        ClientMsg::RecapText {
            text: "Не успел".into(),
        },
    );
    t.lock().touch_session(first + 20 * HOUR);
    let r = recap(&t, ClientMsg::RecapOpen);
    assert_eq!((r.number, r.unpublished), (1, Some(first)));
    // Начало сдвигается вручную — и правки прошлого раза возвращаются.
    let r = recap(
        &t,
        ClientMsg::RecapSetup {
            number: 12,
            since: first,
        },
    );
    assert_eq!(
        (r.number, r.since, r.text.as_str()),
        (12, first, "Не успел")
    );
    let r = recap(&t, ClientMsg::RecapFresh);
    assert!(!r.edited && r.text != "Не успел");
}
