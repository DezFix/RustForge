//! Формы героя: мастер назначает, владелец выбирает «Сменить форму» на токене.
//! Форма живёт в листе героя (`sheet.forms`, `sheet.form`), поэтому личность,
//! инвентарь, опыт и место в инициативе сохраняются, а мир после повторного
//! открытия помнит текущую форму.

use super::*;
use crate::casting::BONUS;
use crate::hero::{derive, forms};
use crate::sheet::HeroForm;
use rustforge_protocol::MASTER_ID;

/// Форма «Дикого облика», а не назначенная мастером.
pub(super) fn wild(form: &str) -> bool {
    form.starts_with(crate::options::WILD)
}

impl Ctx<'_> {
    /// Сменить форму (`None` — свой облик). В бою — бонусное действие.
    pub(crate) fn change_form(&self, actor: &str, hero: &str, form: Option<String>) -> R {
        let want = form.unwrap_or_default();
        let token = {
            let inner = self.lock();
            let i = inner.editable(actor, hero)?;
            let c = inner.hero(i);
            if c.draft {
                return Err("Сначала закончите создание героя.".into());
            }
            if want == c.sheet.form {
                return Ok(());
            }
            if !want.is_empty() && !c.sheet.forms.iter().any(|f| f.id == want) {
                return Err("У героя нет такой формы.".into());
            }
            if wild(&want) && c.pool("wild-shape") == 0 {
                return Err("«Дикий облик» исчерпан: нужен отдых.".into());
            }
            if c.derived.hp == 0 {
                return Err("Герой без сознания не может сменить форму.".into());
            }
            inner
                .scene_for(actor)
                .tokens
                .iter()
                .filter(|t| t.character.as_deref() == Some(hero))
                .filter(|t| inner.controls_token(actor, t))
                .min_by_key(|t| t.hidden)
                .map(|t| (t.id.clone(), t.hidden))
        };
        self.with_cost(actor, token.as_ref().map(|t| t.0.as_str()), BONUS, || {
            self.put_on_form(actor, hero, &want, token.as_ref().is_some_and(|t| t.1))
        })
    }

    fn put_on_form(&self, actor: &str, hero: &str, want: &str, hidden: bool) -> R {
        let mut inner = self.lock();
        let i = inner.editable(actor, hero)?;
        let c = inner.edit_hero(i, |c| {
            c.sheet.form = want.to_owned();
            if wild(want) {
                let spent = c.sheet.resources_spent.entry("wild-shape".into());
                *spent.or_default() += 1;
                c.sheet.hp.temp = c.sheet.hp.temp.max(u16::from(c.sheet.class_level("druid")));
            }
            if let Some(f) = forms::active(&c.sheet) {
                c.sheet.hp.temp = c.sheet.hp.temp.max(f.temp_hp);
            }
            c.derived = derive(&c.sheet);
        });
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        let name = hero_name(&c);
        let text = match forms::active(&c.sheet) {
            Some(f) => format!("{name} принимает форму «{}».", f.name),
            None => format!("{name} возвращается в свой облик."),
        };
        let audience = if hidden {
            Audience::Master
        } else {
            Audience::Public
        };
        self.post(actor, audience, ChatBody::Text { text })
    }

    /// Мастер задаёт формы героя целиком (правка, удаление).
    pub(crate) fn set_forms(&self, actor: &str, hero: &str, list: Vec<HeroForm>) -> R {
        if actor != MASTER_ID {
            return Err("Формы назначает мастер.".into());
        }
        let list = forms::clean(list);
        self.save_forms(hero, |forms| {
            *forms = list;
            Ok(())
        })
    }

    /// Мастер добавляет форму по существу бестиария.
    pub(crate) fn add_beast_form(&self, actor: &str, hero: &str, beast: &str) -> R {
        if actor != MASTER_ID {
            return Err("Формы назначает мастер.".into());
        }
        let m = forms::beast(beast).ok_or("Такого существа нет в бестиарии.")?;
        self.save_forms(hero, |list| {
            if list.len() >= forms::MAX_FORMS {
                return Err(format!("Не больше {} форм у героя.", forms::MAX_FORMS));
            }
            list.push(forms::from_beast(new_id(), m));
            Ok(())
        })
    }

    fn save_forms(&self, hero: &str, change: impl FnOnce(&mut Vec<HeroForm>) -> R) -> R {
        let mut inner = self.lock();
        let i = inner.editable(MASTER_ID, hero)?;
        let mut c = inner.hero(i);
        change(&mut c.sheet.forms)?;
        // Удалённая форма снимается с героя.
        if forms::active(&c.sheet).is_none() {
            c.sheet.form.clear();
        }
        c.derived = derive(&c.sheet);
        inner.set_hero(i, c.clone());
        inner.persist(|s| s.save_character(&c.id, &c));
        drop(inner);
        self.character_changed(&c);
        Ok(())
    }
}
