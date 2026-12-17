//! Токены по правилам ядра: проверка черновика мастера.

use rustforge_protocol::{Grid, Token, TokenDraft};

use crate::{GameSystem, World};

pub const MAX_TOKEN_NAME: usize = 40;

/// Размер от 1 до 4 клеток и цвет `#rrggbb`.
pub fn check_size_color(size: u8, color: &str) -> Result<(), String> {
    if !(1..=4).contains(&size) {
        return Err("Размер токена — от 1 до 4 клеток.".into());
    }
    let hex = color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !hex {
        return Err("Цвет должен быть в виде #rrggbb.".into());
    }
    Ok(())
}

/// Аура черновика: радиус до 300 футов, цвет `#rrggbb`; нулевая — без ауры.
fn check_aura(
    aura: Option<rustforge_protocol::TokenAura>,
) -> Result<Option<rustforge_protocol::TokenAura>, String> {
    let Some(mut aura) = aura.filter(|a| a.feet > 0) else {
        return Ok(None);
    };
    check_size_color(1, &aura.color)?;
    aura.feet = aura.feet.min(300);
    Ok(Some(aura))
}

/// Клетка токена в пределах сетки.
pub fn clamp_cell(grid: &Grid, size: u8, col: i32, row: i32) -> (i32, i32) {
    let max_col = (grid.cols as i32 - i32::from(size)).max(0);
    let max_row = (grid.rows as i32 - i32::from(size)).max(0);
    (col.clamp(0, max_col), row.clamp(0, max_row))
}

/// Собрать токен по черновику: картинка, имя, размер, владелец и хиты героя.
pub fn make_token(
    world: &World,
    system: &dyn GameSystem,
    id: String,
    d: TokenDraft,
    grid: &Grid,
) -> Result<Token, String> {
    if d.image
        .as_ref()
        .is_some_and(|asset| world.store.asset_path(asset).is_none())
    {
        return Err("Картинка токена не найдена.".into());
    }
    let name: String = d.name.trim().chars().take(MAX_TOKEN_NAME).collect();
    if name.is_empty() {
        return Err("У токена должно быть имя.".into());
    }
    check_size_color(d.size, &d.color)?;
    if let Some(owner) = &d.owner
        && !world.players.iter().any(|p| &p.stored.id == owner)
    {
        return Err("Нет такого игрока.".into());
    }
    // Токен героя принадлежит тому, кто играет героем; ресурсы — из листа героя.
    let defs = system.resources();
    let known = |id: &String| defs.iter().any(|r| &r.id == id);
    let (owner, mut resources, health) = match &d.character {
        Some(hero) => {
            let c = world
                .characters
                .iter()
                .find(|c| &c.id == hero)
                .ok_or("Такого героя нет.")?;
            let card = system.hero_card(c);
            (c.owner.clone(), card.resources, card.health)
        }
        None => (d.owner, d.resources, None),
    };
    resources.retain(|id, _| known(id));
    for v in resources.values_mut() {
        v.max = v.max.min(9999);
        v.current = v.current.min(v.max);
        v.temp = v.temp.min(9999);
    }
    // Полосы: выбранные мастером, иначе первый ресурс системы, который есть у токена.
    let mut bars: Vec<String> = d.bars.into_iter().filter(|b| known(b)).collect();
    bars.dedup();
    bars.truncate(rustforge_protocol::combat::MAX_BARS);
    if bars.is_empty()
        && let Some(first) = defs.iter().find(|r| resources.contains_key(&r.id))
    {
        bars.push(first.id.clone());
    }
    let conditions: Vec<String> = d
        .conditions
        .into_iter()
        .filter(|c| system.is_condition(c))
        .collect();
    let (col, row) = clamp_cell(grid, d.size, d.col, d.row);
    let mut token = Token {
        image: d.image,
        id,
        name,
        col,
        row,
        size: d.size,
        color: d.color,
        owner,
        hidden: d.hidden,
        character: d.character,
        resources,
        bars,
        legacy_hp: d.legacy_hp,
        conditions,
        stat: d.stat,
        // Ссылка на заготовку — только если она есть (иначе система не найдёт КЗ и атаки).
        template: d
            .template
            .filter(|id| world.templates.iter().any(|t| &t.id == id)),
        health,
        system: Default::default(),
        effects: Vec::new(),
        concentration: None,
        vision: d.vision.map(|v| rustforge_protocol::vision::TokenVision {
            darkvision: v.darkvision.min(1000),
            truesight: v.truesight.min(1000),
            bright: v.bright.min(1000),
            dim: v.dim.min(1000),
            flame: v.flame,
        }),
        elevation: 0,
        flying: false,
        aura: check_aura(d.aura)?,
        facing: d.facing.map(|a| a % 360),
        disposition: d.disposition,
    };
    system.new_token(world, &mut token);
    Ok(token)
}
