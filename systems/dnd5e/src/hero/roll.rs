//! Броски с листа героя: формулу считает сервер по посчитанному листу.

use crate::sheet::Derived;
use crate::sheet::Sheet;

use crate::actions::SheetRoll;

use crate::rules;

fn d20(bonus: i32) -> String {
    match bonus {
        0 => "1d20".into(),
        b if b > 0 => format!("1d20+{b}"),
        b => format!("1d20-{}", -b),
    }
}

/// Формула и подпись броска: («1d20+7», «Арвен: Скрытность»).
pub fn sheet_formula(
    sheet: &Sheet,
    d: &Derived,
    roll: &SheetRoll,
) -> Result<(String, String), String> {
    let who = if sheet.name.is_empty() {
        "Герой".to_owned()
    } else {
        sheet.name.clone()
    };
    let (formula, what) = match roll {
        SheetRoll::Ability { ability } => {
            let i = ability.index();
            let jack = if sheet.is("bard", 2) {
                i32::from(d.prof) / 2
            } else {
                0
            };
            (
                d20(i32::from(d.mods[i]) + jack + i32::from(crate::worn::total(sheet).checks)),
                format!("проверка {}", rules::ability_name(i).to_lowercase()),
            )
        }
        SheetRoll::Save { ability } => {
            let line = d
                .saves
                .iter()
                .find(|s| s.ability == *ability)
                .ok_or("Нет такого спасброска.")?;
            (
                d20(i32::from(line.bonus)),
                format!(
                    "спасбросок {}",
                    rules::ability_name(ability.index()).to_lowercase()
                ),
            )
        }
        SheetRoll::Skill { skill } => {
            let line = d
                .skills
                .iter()
                .find(|s| s.skill == *skill)
                .ok_or("Нет такого навыка.")?;
            (
                d20(i32::from(line.bonus)),
                rules::skill_name(*skill).to_owned(),
            )
        }
        SheetRoll::Initiative => (d20(i32::from(d.initiative)), "инициатива".into()),
        SheetRoll::Attack { index } => {
            let a = d
                .attacks
                .get(usize::from(*index))
                .ok_or("Нет такой атаки.")?;
            (d20(i32::from(a.to_hit)), format!("{} — атака", a.name))
        }
        SheetRoll::Damage { index } => {
            let a = d
                .attacks
                .get(usize::from(*index))
                .ok_or("Нет такой атаки.")?;
            let mut formula = a.damage.clone();
            let mut kinds = a.damage_type.clone();
            for part in &a.extra {
                formula.push_str(&format!("+{}", part.damage));
                kinds.push_str(&format!(" и {}", part.damage_type));
            }
            (formula, format!("{} — урон, {kinds}", a.name))
        }
        SheetRoll::SpellAttack => {
            let s = d
                .spellcasting
                .as_ref()
                .ok_or("Герой не творит заклинания.")?;
            (d20(i32::from(s.attack)), "атака заклинанием".into())
        }
        SheetRoll::SpellEffect { spell } => {
            let listed = |c: &super::multi::ClassLevel| {
                let (cantrips, spells) = sheet.class_spells(c.class);
                cantrips.contains(spell) || spells.contains(spell)
            };
            let known = sheet.classes().any(|c| listed(&c))
                || sheet.granted.contains(spell)
                || sheet.background_feat.spells.contains(spell)
                || sheet.feats.iter().any(|f| f.spells.contains(spell))
                || rules::species(&sheet.species)
                    .and_then(|s| s.lineages.iter().find(|l| l.id == sheet.lineage))
                    .is_some_and(|l| l.cantrips.contains(spell));
            let sp = rules::spell(spell)
                .filter(|_| known)
                .ok_or("Герой не знает этого заклинания.")?;
            let dmg = crate::casting::spell_formula(sp, sheet.level, None)
                .ok_or("У заклинания нет броска урона.")?;
            (dmg, sp.name.clone())
        }
        SheetRoll::DeathSave => ("1d20".into(), "спасбросок от смерти".into()),
        SheetRoll::HitDie => {
            let con = i32::from(d.mods[2]);
            let f = match con {
                0 => format!("1d{}", d.hit_die),
                c if c > 0 => format!("1d{}+{c}", d.hit_die),
                c => format!("1d{}-{}", d.hit_die, -c),
            };
            (f, "кость хитов".into())
        }
    };
    Ok((formula, format!("{who}: {what}")))
}
