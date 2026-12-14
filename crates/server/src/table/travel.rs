//! Карта мира, часы кампании и привалы. Движение, броски и восстановление сохраняются вместе.

use std::collections::HashSet;

use rustforge_protocol::{
    Audience, Campaign, ChatBody, ChatEntry, MASTER_ID, Scene,
    progress::RestKind,
    travel::{
        MapKind, TravelAction, TravelDetour, TravelEncounter, TravelJob, TravelPending,
        TravelRoute, WorldMap, WorldMapConfig,
    },
};

use rustforge_system_api::{Changes, MAX_MINUTE, entry, forward};

use super::{Inner, Table};

type R<T = ()> = Result<T, String>;

impl Table {
    pub(super) fn travel_act(&self, actor: &str, action: TravelAction) -> R {
        if actor != MASTER_ID {
            return Err("Путешествием управляет мастер.".into());
        }
        let scene_id = match &action {
            TravelAction::SetMapKind { scene, .. }
            | TravelAction::SaveMap { scene, .. }
            | TravelAction::SetCalendar { scene, .. }
            | TravelAction::Move { scene, .. }
            | TravelAction::Rest { scene, .. }
            | TravelAction::Resume { scene }
            | TravelAction::Cancel { scene }
            | TravelAction::ResolveEncounter { scene, .. }
            | TravelAction::OpenLocation { scene }
            | TravelAction::Return { scene } => scene.clone(),
        };
        let mut inner = self.lock();
        let index = inner
            .scenes
            .iter()
            .position(|sd| sd.scene.id == scene_id)
            .ok_or("Сцена не найдена.")?;
        let mut scene = inner.scenes[index].scene.clone();
        let (campaign_index, mut campaign) = inner.campaign_clock(&scene.campaign_id)?;
        let mut edits = Changes::default();
        let mut records = Vec::new();
        let mut campaign_changed = false;
        let mut library_changed = false;
        match action {
            TravelAction::SetMapKind { map_kind, .. } => {
                if inner
                    .combat
                    .as_ref()
                    .is_some_and(|combat| combat.scene_id == scene_id)
                    || campaign
                        .detour
                        .as_ref()
                        .is_some_and(|d| d.world == scene_id || d.tactical == scene_id)
                    || scene
                        .world_map
                        .as_ref()
                        .is_some_and(|m| m.pending.is_some() || m.encounter.is_some())
                {
                    return Err("Сначала завершите текущий бой или путешествие.".into());
                }
                scene.map_kind = map_kind;
                library_changed = true;
                if map_kind == MapKind::World {
                    scene.world_map.get_or_insert_with(Box::default);
                }
                edits.scene = Some((index, scene));
            }
            TravelAction::SaveMap { config, .. } => {
                validate_config(&inner, &scene, &config)?;
                let map = world(&mut scene)?;
                idle(map)?;
                let location = map
                    .location
                    .take()
                    .filter(|id| config.points.iter().any(|p| &p.id == id));
                map.location = location
                    .or_else(|| config.start.clone())
                    .or_else(|| config.points.first().map(|p| p.id.clone()));
                if map.config.regions != config.regions {
                    map.checks.clear();
                }
                map.config = config;
                edits.scene = Some((index, scene));
            }
            TravelAction::SetCalendar { calendar, .. } => {
                if inner.combat.is_some() {
                    return Err("Во время боя время отсчитывается раундами.".into());
                }
                if !date_valid(&calendar.date)
                    || calendar.minute > MAX_MINUTE
                    || calendar.minute < campaign.calendar.minute
                {
                    return Err(
                        "Укажите корректную дату и время кампании без перемотки назад.".into(),
                    );
                }
                if inner.scenes.iter().any(|sd| {
                    sd.scene.campaign_id == campaign.id
                        && sd
                            .scene
                            .world_map
                            .as_ref()
                            .is_some_and(|map| map.pending.is_some() || map.encounter.is_some())
                }) {
                    return Err(
                        "Календарь можно править после завершения перехода или привала.".into(),
                    );
                }
                campaign.calendar = calendar;
                campaign_changed = true;
            }
            TravelAction::Return { .. } => {
                if inner.active != scene_id || inner.combat.is_some() {
                    return Err("Завершите бой на открытой сцене.".into());
                }
                let detour = campaign
                    .detour
                    .take()
                    .filter(|d| d.tactical == scene_id)
                    .ok_or("У этой сцены нет обратного пути.")?;
                if !inner
                    .scene(&detour.world)
                    .is_some_and(|sd| sd.scene.map_kind == MapKind::World)
                {
                    return Err("Карта мира больше недоступна.".into());
                }
                edits.active = Some(detour.world);
                campaign_changed = true;
            }
            action => {
                if inner.active != scene_id || campaign.detour.is_some() || inner.combat.is_some() {
                    return Err("Откройте карту мира для группы и завершите текущий бой.".into());
                }
                let map = world(&mut scene)?;
                let now = campaign.calendar.minute;
                match action {
                    TravelAction::Move { route, origin, .. } => {
                        idle(map)?;
                        if map.location.as_deref() != Some(&origin) {
                            return Err("Группа уже сменила позицию.".into());
                        }
                        let edge = map
                            .config
                            .routes
                            .iter()
                            .find(|r| r.id == route)
                            .ok_or("Маршрут не найден.")?;
                        let destination = other_end(edge, &origin)
                            .ok_or("Маршрут не начинается в текущей точке.")?;
                        map.pending = Some(TravelPending {
                            job: TravelJob::Route {
                                route,
                                destination: destination.to_owned(),
                            },
                            remaining: u32::from(edge.minutes),
                            region: edge.region.clone(),
                            started: now,
                        });
                        advance(&mut inner, map, &mut campaign, &mut edits, &mut records)?;
                        campaign_changed = true;
                    }
                    TravelAction::Rest { rest, heroes, .. } => {
                        idle(map)?;
                        let point = map
                            .config
                            .points
                            .iter()
                            .find(|p| Some(&p.id) == map.location.as_ref())
                            .ok_or("Сначала выберите начальную точку.")?;
                        if heroes
                            .iter()
                            .any(|hero| !map.config.party.contains(&hero.hero))
                        {
                            return Err("Этот герой не входит в группу.".into());
                        }
                        let minutes =
                            inner
                                .system
                                .plan_rest(&inner.world, &campaign, rest, &heroes)?;
                        map.pending = Some(TravelPending {
                            job: TravelJob::Rest { rest, heroes },
                            remaining: minutes,
                            region: point.region.clone(),
                            started: now,
                        });
                        advance(&mut inner, map, &mut campaign, &mut edits, &mut records)?;
                        campaign_changed = true;
                    }
                    TravelAction::Resume { .. } => {
                        if map.encounter.is_some() || map.pending.is_none() {
                            return Err("Сначала разрешите встречу или выберите переход.".into());
                        }
                        advance(&mut inner, map, &mut campaign, &mut edits, &mut records)?;
                        campaign_changed = true;
                    }
                    TravelAction::Cancel { .. } => {
                        if map.encounter.is_some() {
                            return Err("Сначала разрешите встречу.".into());
                        }
                        let task = map.pending.take().ok_or("Путешествие не приостановлено.")?;
                        let note = match task.job {
                            TravelJob::Route { .. } => {
                                "Группа прервала переход и вернулась к началу маршрута."
                            }
                            TravelJob::Rest { .. } => "Группа прервала отдых.",
                        };
                        note_entry(&inner, &mut records, Audience::Public, note.to_owned());
                    }
                    TravelAction::ResolveEncounter { open, .. } => {
                        let encounter =
                            map.encounter.take().ok_or("Нет встречи для разрешения.")?;
                        if open {
                            let target = encounter
                                .entry
                                .tactical
                                .as_deref()
                                .ok_or("Для встречи не указана тактическая сцена.")?;
                            open_detour(&inner, &scene_id, target, &mut campaign, &mut edits)?;
                            campaign_changed = true;
                        } else {
                            note_entry(
                                &inner,
                                &mut records,
                                Audience::Public,
                                "Мастер разрешил встречу.".into(),
                            );
                        }
                    }
                    TravelAction::OpenLocation { .. } => {
                        idle(map)?;
                        let target = map
                            .config
                            .points
                            .iter()
                            .find(|p| Some(&p.id) == map.location.as_ref())
                            .and_then(|p| p.tactical.as_deref())
                            .ok_or("У этой точки нет тактической сцены.")?;
                        open_detour(&inner, &scene_id, target, &mut campaign, &mut edits)?;
                        campaign_changed = true;
                    }
                    _ => unreachable!("обработано выше"),
                }
                edits.scene = Some((index, scene));
            }
        }
        if campaign_changed {
            // Время в пути идёт для всех длительных эффектов кампании.
            let elapsed = campaign
                .calendar
                .minute
                .saturating_sub(inner.campaigns[campaign_index].calendar.minute);
            edits.elapse_minutes(&inner, &campaign.id, elapsed);
            edits.campaign = Some((campaign_index, campaign));
        }
        let switching = edits.active.is_some();
        self.commit_changes(&mut inner, edits, &records, None, false)?;
        drop(inner);
        if switching || campaign_changed || library_changed {
            self.send_library();
        }
        if switching {
            self.send_combat();
        }
        Ok(())
    }
}

fn advance(
    inner: &mut Inner,
    map: &mut WorldMap,
    campaign: &mut Campaign,
    edits: &mut Changes,
    records: &mut Vec<ChatEntry>,
) -> R {
    let mut task = map.pending.take().ok_or("Нет незаконченного перехода.")?;
    let resting = matches!(task.job, TravelJob::Rest { .. });
    let region = map
        .config
        .regions
        .iter()
        .find(|r| Some(&r.id) == task.region.as_ref());
    let mut checks = 0_u32;
    let mut last = 0;
    if let Some(region) = region {
        let frequency = if resting {
            region.rest_every
        } else {
            region.travel_every
        };
        if frequency > 0 {
            let key = format!("{}:{}", if resting { "rest" } else { "travel" }, region.id);
            let counter = map.checks.entry(key).or_default();
            while task.remaining > 0 {
                let step = task.remaining.min(u32::from(frequency - *counter));
                forward(&mut campaign.calendar, step)?;
                task.remaining -= step;
                *counter += step as u16;
                if *counter == frequency {
                    *counter = 0;
                    checks += 1;
                    last = inner.rng.u8(1..=100);
                    // Встреча — бросок таблицы мира или строка списка региона.
                    let table = region
                        .table
                        .as_deref()
                        .and_then(|id| inner.roll_tables.iter().find(|t| t.id == id))
                        .cloned();
                    if last <= region.chance
                        && let Some(table) = table
                    {
                        let (total, row) = roll_table(inner, &table)?;
                        map.encounter = Some(TravelEncounter {
                            region: region.name.clone(),
                            roll: last,
                            entry_roll: total.clamp(0, i32::from(u16::MAX)) as u16,
                            entry: rustforge_protocol::travel::EncounterOption {
                                name: format!("{}: {row}", table.name),
                                tactical: None,
                            },
                        });
                        break;
                    }
                    if last <= region.chance && !region.encounters.is_empty() {
                        let entry_roll = inner.rng.usize(0..region.encounters.len());
                        map.encounter = Some(TravelEncounter {
                            region: region.name.clone(),
                            roll: last,
                            entry_roll: (entry_roll + 1) as u16,
                            entry: region.encounters[entry_roll].clone(),
                        });
                        break;
                    }
                }
            }
        }
    }
    if checks > 0 {
        let summary = map.encounter.as_ref().map_or_else(
            || {
                format!(
                    "Случайные встречи · проверок {checks}, последний d100 = {last}. Встреч нет."
                )
            },
            |hit| {
                format!(
                    "{} · d100 = {} · результат {} — {}.",
                    hit.region, hit.roll, hit.entry_roll, hit.entry.name
                )
            },
        );
        note_entry(inner, records, Audience::Master, summary);
    }
    if map.encounter.is_none() {
        forward(&mut campaign.calendar, task.remaining)?;
        task.remaining = 0;
    }
    if task.remaining > 0 {
        let note = match &task.job {
            TravelJob::Route { .. } => "Встреча в пути. Переход приостановлен.",
            TravelJob::Rest {
                rest: RestKind::Short,
                ..
            } => "Короткий отдых прерван. Нужно начать его заново.",
            TravelJob::Rest {
                rest: RestKind::Long,
                ..
            } => {
                task.remaining += 60;
                "Долгий отдых прерван. Для продолжения нужен дополнительный час."
            }
        };
        note_entry(inner, records, Audience::Public, note.into());
        if !matches!(
            task.job,
            TravelJob::Rest {
                rest: RestKind::Short,
                ..
            }
        ) {
            map.pending = Some(task);
        }
        return Ok(());
    }
    match task.job {
        TravelJob::Route { destination, .. } => {
            let point = map
                .config
                .points
                .iter()
                .find(|p| p.id == destination)
                .ok_or("Конец маршрута удалён.")?;
            note_entry(
                inner,
                records,
                Audience::Public,
                format!("Группа прибыла в «{}».", point.name),
            );
            map.location = Some(destination);
        }
        TravelJob::Rest { rest, heroes } => {
            let system = inner.system.clone();
            system.finish_rest(&mut inner.world, campaign, rest, &heroes, edits, records)?;
        }
    }
    if map.encounter.is_some() {
        note_entry(
            inner,
            records,
            Audience::Public,
            "Мастер разрешает случайную встречу.".into(),
        );
    }
    Ok(())
}

fn note_entry(inner: &Inner, records: &mut Vec<ChatEntry>, audience: Audience, text: String) {
    records.push(entry(
        inner,
        MASTER_ID,
        audience,
        ChatBody::Text { text },
        records.len() as u32,
    ));
}

fn world(scene: &mut Scene) -> R<&mut WorldMap> {
    if scene.map_kind != MapKind::World {
        return Err("Выберите карту мира.".into());
    }
    Ok(scene.world_map.get_or_insert_with(Box::default).as_mut())
}
fn idle(map: &WorldMap) -> R {
    if map.pending.is_some() || map.encounter.is_some() {
        return Err("Сначала завершите переход, отдых или встречу.".into());
    }
    Ok(())
}
fn other_end<'a>(route: &'a TravelRoute, start: &str) -> Option<&'a str> {
    if route.from == start {
        Some(&route.to)
    } else if route.to == start {
        Some(&route.from)
    } else {
        None
    }
}
fn open_detour(
    inner: &Inner,
    world: &str,
    target: &str,
    campaign: &mut Campaign,
    edits: &mut Changes,
) -> R {
    if !inner.scene(target).is_some_and(|s| {
        s.scene.campaign_id == campaign.id && s.scene.map_kind == MapKind::Tactical
    }) {
        return Err("Связанная тактическая сцена недоступна.".into());
    }
    campaign.detour = Some(TravelDetour {
        world: world.into(),
        tactical: target.into(),
    });
    edits.active = Some(target.into());
    Ok(())
}

fn validate_config(inner: &Inner, scene: &Scene, config: &WorldMapConfig) -> R {
    if config.points.len() > 150
        || config.routes.len() > 300
        || config.regions.len() > 40
        || config.party.len() > 50
    {
        return Err("На карте слишком много записей.".into());
    }
    let mut ids = HashSet::new();
    let name = |s: &str| !s.trim().is_empty() && s.chars().count() <= 80;
    let id = |s: &str| {
        !s.is_empty()
            && s.len() <= 64
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    let regions: HashSet<_> = config.regions.iter().map(|r| r.id.as_str()).collect();
    let points: HashSet<_> = config.points.iter().map(|p| p.id.as_str()).collect();
    let tactical = |target: &Option<String>| {
        target.as_ref().is_none_or(|target| {
            inner.scene(target).is_some_and(|sd| {
                sd.scene.campaign_id == scene.campaign_id && sd.scene.map_kind == MapKind::Tactical
            })
        })
    };
    let frequency = |n| n == 0 || (15..=1440).contains(&n);
    for region in &config.regions {
        if !id(&region.id)
            || !ids.insert(&region.id)
            || !name(&region.name)
            || !frequency(region.travel_every)
            || !frequency(region.rest_every)
            || region.chance > 100
            || region.encounters.len() > 100
            || region
                .table
                .as_deref()
                .is_some_and(|t| !inner.roll_tables.iter().any(|x| x.id == t))
            || region
                .encounters
                .iter()
                .any(|entry| !name(&entry.name) || !tactical(&entry.tactical))
        {
            return Err("Проверьте таблицу встреч и интервалы проверок (15–1440 минут).".into());
        }
    }
    ids.clear();
    for point in &config.points {
        if !id(&point.id)
            || !ids.insert(&point.id)
            || !name(&point.name)
            || !(0.0..=1.0).contains(&point.x)
            || !(0.0..=1.0).contains(&point.y)
            || point
                .region
                .as_deref()
                .is_some_and(|r| !regions.contains(r))
            || !tactical(&point.tactical)
        {
            return Err("Проверьте точки карты и ссылки на сцены.".into());
        }
    }
    ids.clear();
    for edge in &config.routes {
        if !id(&edge.id)
            || !ids.insert(&edge.id)
            || edge.from == edge.to
            || !points.contains(edge.from.as_str())
            || !points.contains(edge.to.as_str())
            || !(1..=10080).contains(&edge.minutes)
            || edge.region.as_deref().is_some_and(|r| !regions.contains(r))
        {
            return Err("Проверьте маршруты и их продолжительность (1–10080 минут).".into());
        }
    }
    if config
        .start
        .as_deref()
        .is_some_and(|start| !points.contains(start))
    {
        return Err("Начальная точка не найдена.".into());
    }
    ids.clear();
    if config.party.iter().any(|id| {
        !ids.insert(id)
            || !inner
                .characters
                .iter()
                .any(|c| &c.id == id && !inner.system.hero_card(c).summary.draft)
    }) {
        return Err("В группе должны быть разные готовые герои.".into());
    }
    Ok(())
}

fn date_valid(date: &str) -> bool {
    if date.len() != 10
        || !date.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return false;
    }
    let year: u16 = date[..4].parse().unwrap_or(0);
    let month: u8 = date[5..7].parse().unwrap_or(0);
    let day: u8 = date[8..].parse().unwrap_or(0);
    let max = match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => 0,
    };
    (100..=9900).contains(&year) && (1..=max).contains(&day)
}

/// Бросить таблицу: итог броска и текст выпавшей строки.
pub(super) fn roll_table(
    inner: &mut Inner,
    table: &rustforge_protocol::tables::RollTable,
) -> Result<(i32, String), String> {
    let roll = rustforge_core::dice::Formula::parse(&table.formula)?.roll(&mut inner.rng);
    let text = table
        .row(roll.total)
        .map_or_else(|| "ничего не выпало".to_owned(), |r| r.text.clone());
    Ok((roll.total, text))
}
