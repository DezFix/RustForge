use super::*;

impl Ctx<'_> {
    pub(super) fn knock(
        &self,
        actor: &str,
        source: &str,
        target: &str,
        requested: Option<u8>,
    ) -> R {
        let mut w = self.lock();
        let (si, caster) = w.battle_source(actor, source)?;
        let spell = rules::spell("knock").ok_or("Нет заклинания.")?;
        let slot = cast_slot(&w, &caster, &spell.id, requested)?;
        let sd = &w.scenes[si];
        let grid = &sd.scene.grid;
        let from = center(grid, &caster);
        let mut edits = Changes::default();
        let unavailable = "Выберите видимый запертый сундук или дверь.";
        let at = if let Some(id) = target.strip_prefix("door:") {
            let (wi, wall) = sd
                .walls
                .iter()
                .enumerate()
                .find(|(_, wall)| wall.id == id)
                .ok_or(unavailable)?;
            let mut wall = wall.clone();
            let door = wall
                .door
                .as_mut()
                .filter(|d| d.locked && !d.secret && !d.open)
                .ok_or(unavailable)?;
            door.locked = false;
            let at = ((wall.x1 + wall.x2) / 2., (wall.y1 + wall.y2) / 2.);
            edits.walls.insert((si, wi), wall);
            at
        } else if let Some(id) = target.strip_prefix("chest:") {
            let mut object = sd
                .objects
                .iter()
                .find(|o| o.id == id && (actor == MASTER_ID || w.player_sees_object(o)))
                .cloned()
                .ok_or(unavailable)?;
            let mut chest = chest_of(&object)
                .filter(|c| c.locked && !c.hidden)
                .ok_or(unavailable)?;
            chest.locked = false;
            set_chest(&mut object, Some(&chest));
            let at = (object.x + object.w / 2., object.y + object.h / 2.);
            edits.objects.push((si, object));
            at
        } else {
            return Err(unavailable.into());
        };
        let px = grid.size as f32 / grid.feet.max(1) as f32;
        let mut silent = false;
        for focus in sd.tokens.iter().filter_map(|t| t.concentration.as_ref()) {
            let Some(area) = &focus.area else { continue };
            if focus.traits.silences && includes(area, px, at) {
                silent = true;
            }
            let pierces = focus.traits.truesight_pierces && w.sight(&caster).1 > 0;
            if focus.traits.obscures && !pierces {
                let d = (at.0 - from.0, at.1 - from.1);
                let k = (((area.x - from.0) * d.0 + (area.y - from.1) * d.1)
                    / (d.0 * d.0 + d.1 * d.1).max(0.0001))
                .clamp(0., 1.);
                if includes(area, px, (from.0 + k * d.0, from.1 + k * d.1)) {
                    return Err(unavailable.into());
                }
            }
        }
        if has(&caster, "blinded")
            || !hand::within(grid, from, at, 60.)
            || geo::blocked(from, at, &segs(&sd.walls, |b| b.sight || b.movement))
        {
            return Err("Выберите видимый замок в пределах 60 футов.".into());
        }
        pay_spell(&w, &mut edits, &caster, spell, slot);
        let sound = if silent {
            "Звук подавлен «Тишиной»."
        } else {
            "Громкий стук слышен на расстоянии до 300 футов."
        };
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
                text: format!("{} · Открывание · замок отперт. {sound}", caster.name),
            },
            0,
        );
        self.commit_battle(&mut w, edits, &[record], None)
    }
}
