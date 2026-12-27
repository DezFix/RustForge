//! Мир-пример для первого запуска: подземелье, четыре героя, гоблины за
//! дверью, письмо и задание. На нём же держится обучение.
//!
//! `cargo run -p rustforge-server --example example_world` пишет
//! `systems/dnd5e/example.zip` (русский) и `example-en.zip` (английский).

use std::path::Path;
use std::sync::Arc;

use rustforge_dnd5e::Dnd5eMsg;
use rustforge_dnd5e::actions::CharacterStart;
use rustforge_dnd5e::{hero::random_sheet, sheet::Sheet};
use rustforge_protocol::campaign::{QuestDraft, QuestGoal};
use rustforge_protocol::combat::ResourceValue;
use rustforge_protocol::settings::DungeonArgs;
use rustforge_protocol::wiki::{JournalPage, WikiDraft, WikiSection};
use rustforge_protocol::{ClientMsg, Disposition, MASTER_ID, Portrait, TokenDraft};
use rustforge_server::Table;
use rustforge_storage::Store;

/// Код карты и комната входа.
const SEED: u32 = 7;
const ROOMS: u8 = 7;

struct Texts {
    world: &'static str,
    campaign: &'static str,
    scene: &'static str,
    /// Воин, плут, жрица, волшебник: первые трое уже на карте.
    heroes: [&'static str; 4],
    goblin: &'static str,
    dummy: &'static str,
    letter: [&'static str; 3],
    quest: &'static str,
    goals: [&'static str; 2],
}

const RU: Texts = Texts {
    world: "Пример: Склеп под мельницей",
    campaign: "Первая вылазка",
    scene: "Склеп под мельницей",
    heroes: ["Бранд", "Пип", "Элен", "Орин"],
    goblin: "Гоблин-воин",
    dummy: "Манекен",
    letter: [
        "Письмо мельника",
        "Гоблины засели в склепе под мельницей и таскают зерно.",
        "Добрые люди!\n\nВторую неделю из подвала слышен смех, а мешки с зерном пропадают. Вчера я нашёл люк и ступени в старый склеп. Спускаться один боюсь.\n\nПомогите — в долгу не останусь.\n\n*Мельник Гаррет*",
    ],
    quest: "Прогнать гоблинов из склепа",
    goals: ["Найти, где прячутся гоблины", "Вернуть зерно мельнику"],
};

const EN: Texts = Texts {
    world: "Example: The Crypt Under the Mill",
    campaign: "First Outing",
    scene: "The Crypt Under the Mill",
    heroes: ["Brand", "Pip", "Helen", "Orin"],
    goblin: "Goblin Warrior",
    dummy: "Training Dummy",
    letter: [
        "The Miller's Letter",
        "Goblins have settled in the crypt under the mill and keep stealing grain.",
        "Good people!\n\nFor two weeks I have heard laughter from the cellar, and sacks of grain keep vanishing. Yesterday I found a hatch and steps down to an old crypt. I dare not go alone.\n\nHelp me, and I will not forget it.\n\n*Garret the miller*",
    ],
    quest: "Drive the goblins out of the crypt",
    goals: [
        "Find where the goblins hide",
        "Bring the grain back to the miller",
    ],
};

fn main() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../systems/dnd5e");
    build(&RU, &root.join("example.zip"))?;
    build(&EN, &root.join("example-en.zip"))?;
    Ok(())
}

/// Готовый герой 1 уровня нужных вида и класса.
fn hero(species: &str, class: &str, name: &str, portrait: &str) -> Sheet {
    let mut sheet = (0..)
        .map(|seed| random_sheet(&mut fastrand::Rng::with_seed(seed), &[]))
        .find(|s| s.species == species && s.class == class)
        .expect("такой герой найдётся");
    sheet.name = name.into();
    sheet.portrait = Some(Portrait::Gallery {
        id: portrait.into(),
    });
    sheet
}

fn token(name: &str, at: [i32; 2], color: &str) -> TokenDraft {
    TokenDraft {
        image: None,
        name: name.into(),
        col: at[0],
        row: at[1],
        size: 1,
        color: color.into(),
        owner: None,
        hidden: false,
        character: None,
        resources: Default::default(),
        bars: Vec::new(),
        legacy_hp: None,
        conditions: Vec::new(),
        stat: None,
        vision: None,
        template: None,
        aura: None,
        facing: None,
        disposition: None,
    }
}

fn hits(max: u16) -> std::collections::BTreeMap<String, ResourceValue> {
    let full = ResourceValue {
        current: max,
        max,
        temp: 0,
    };
    [("hp".to_owned(), full)].into()
}

fn build(x: &Texts, dest: &Path) -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let system: Arc<dyn rustforge_system_api::GameSystem> = Arc::new(rustforge_dnd5e::Dnd5e);
    let store = Store::open_briefly(dir.path())?;
    let table = Table::open(store, system)?;
    let act = |msg: ClientMsg| table.act(MASTER_ID, msg);
    let rules = |msg: Dnd5eMsg| table.act(MASTER_ID, msg);

    act(ClientMsg::RenameWorld {
        name: x.world.into(),
    });
    let first = table.campaigns()[0].id.clone();
    act(ClientMsg::RenameCampaign {
        id: first,
        name: x.campaign.into(),
    });
    let old = table.snapshot(MASTER_ID, None).content.scene.id;
    let args = DungeonArgs {
        name: x.scene.into(),
        seed: Some(SEED),
        rooms: ROOMS,
        torches: true,
        chests: true,
        secrets: false,
        entrance: 0,
        campaign: None,
    };
    act(ClientMsg::Dungeon {
        args,
        preview: false,
    });
    let library = table.snapshot(MASTER_ID, None).library.expect("библиотека");
    let scene = library
        .scenes
        .iter()
        .find(|s| s.name == x.scene)
        .expect("сцена создана")
        .id
        .clone();
    act(ClientMsg::SetActiveScene {
        scene_id: scene.clone(),
    });
    act(ClientMsg::DeleteScene { scene_id: old });

    for (i, (species, class, portrait)) in [
        ("human", "fighter", "human-knight"),
        ("halfling", "rogue", "halfling-rogue"),
        ("human", "cleric", "priestess"),
        ("human", "wizard", "old-wizard"),
    ]
    .into_iter()
    .enumerate()
    {
        rules(Dnd5eMsg::CreateCharacter {
            id: Some(format!("example-hero-{i}")),
            start: CharacterStart::Import {
                sheet: Box::new(hero(species, class, x.heroes[i], portrait)),
            },
        });
    }

    let spots = rooms(&table, &scene);
    let place = |token: TokenDraft| {
        act(ClientMsg::CreateToken {
            scene_id: scene.clone(),
            id: None,
            token,
        });
    };
    let start = &spots[0];
    for (i, at) in start.iter().enumerate().take(3) {
        let c = table.snapshot(MASTER_ID, None).characters[i].clone();
        place(TokenDraft {
            character: Some(c.id.clone()),
            ..token(x.heroes[i], *at, "#2c4f8a")
        });
    }
    place(TokenDraft {
        resources: hits(50),
        bars: vec!["hp".into()],
        disposition: Some(Disposition::Neutral),
        ..token(x.dummy, start[5], "#8a6a3a")
    });
    for (i, at) in spots[1].iter().take(3).enumerate() {
        place(TokenDraft {
            resources: hits(10),
            bars: vec!["hp".into()],
            stat: Some("goblin-warrior".into()),
            ..token(&format!("{} {}", x.goblin, i + 1), *at, "#7a2a1f")
        });
    }

    act(ClientMsg::WikiSave {
        id: None,
        draft: WikiDraft {
            section: WikiSection::Plot,
            title: x.letter[0].into(),
            summary: x.letter[1].into(),
            body: String::new(),
            visible: true,
            pages: vec![JournalPage {
                id: String::new(),
                title: x.letter[0].into(),
                body: x.letter[2].into(),
                secret: false,
            }],
            system: Default::default(),
        },
    });
    act(ClientMsg::SaveQuest {
        id: None,
        quest: QuestDraft {
            name: x.quest.into(),
            goals: x
                .goals
                .iter()
                .map(|text| QuestGoal {
                    text: (*text).into(),
                    open: true,
                    ..QuestGoal::default()
                })
                .collect(),
            reward: serde_json::Value::Null,
            reward_open: false,
            done: false,
        },
    });

    let view = table.snapshot(MASTER_ID, None);
    println!(
        "{}: героев {}, токенов {}, заданий {}, летопись {}",
        x.world,
        view.heroes
            .iter()
            .filter(|h| !h.draft && h.approved)
            .count(),
        view.content.tokens.len(),
        view.quests.len(),
        view.chat.len()
    );
    for t in &view.content.tokens {
        println!("  {} {}:{}", t.name, t.col, t.row);
    }
    table.with_store(|s| rustforge_storage::export_world(s, dest))
}

/// Свободные клетки у середины входа и ближайшей к нему комнаты, от середины
/// наружу.
fn rooms(table: &Table, scene: &str) -> Vec<Vec<[i32; 2]>> {
    let grid = table.snapshot(MASTER_ID, Some(scene)).content.scene.grid;
    let options = rustforge_dungeon::Options {
        seed: SEED,
        rooms: ROOMS,
        torches: true,
        chests: true,
        secrets: false,
        entrance: 0,
    };
    let preview = rustforge_dungeon::preview(&options).expect("карта");
    let mut centers: Vec<[i32; 2]> = preview
        .rooms
        .iter()
        .map(|&(_, x, y)| [(x * grid.cols as f32) as i32, (y * grid.rows as f32) as i32])
        .collect();
    let from = centers.remove(0);
    centers.sort_by_key(|c| (c[0] - from[0]).pow(2) + (c[1] - from[1]).pow(2));
    [from, centers[0]]
        .iter()
        .map(|c| {
            [[0, 0], [-1, 0], [0, 1], [-1, 1], [1, 1], [1, 0]]
                .iter()
                .map(|d| [c[0] + d[0], c[1] + d[1]])
                .collect()
        })
        .collect()
}
