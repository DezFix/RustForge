//! Что остаётся от поверженных существ: строка «Снаряжение» из бестиария
//! («Кольчужная рубаха, метательные копья (6)») превращается в предметы SRD.

use crate::rules;

/// Множественное число и другие имена из блоков существ.
const NAMES: [(&str, &str); 10] = [
    ("лёгкие молоты", "light-hammer"),
    ("метательные копья", "javelin"),
    ("копья", "spear"),
    ("ручные топоры", "handaxe"),
    ("кинжалы", "dagger"),
    ("проклёпанный кожаный доспех", "studded-leather-armor"),
    ("латный доспех", "plate-armor"),
    ("пистолет", "pistol"),
    ("святой символ", "holy-symbol"),
    ("волшебная палочка", "arcane-focus"),
];

/// Предметы SRD и количество; чего нет в правилах — пропускается.
pub fn gear(text: &str) -> Vec<(&'static str, u16)> {
    text.split(", ")
        .filter_map(|part| {
            let part = part.trim().to_lowercase();
            let (name, count) = match part.strip_suffix(')').and_then(|p| p.split_once(" (")) {
                Some((name, n)) => (name.to_owned(), n.parse().ok()?),
                None => (part, 1),
            };
            let id = NAMES
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, id)| *id)
                .or_else(|| {
                    let mut all = rules::srd().items.iter();
                    all.find(|i| i.name.to_lowercase() == name)
                        .map(|i| i.id.as_str())
                })?;
            Some((id, count))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    /// Снаряжение каждого существа SRD узнаётся целиком.
    #[test]
    fn every_creature_drops_its_gear() {
        for m in crate::content::monsters() {
            if m.gear.is_empty() || m.gear == "Жезл" {
                continue;
            }
            assert_eq!(
                super::gear(&m.gear).len(),
                m.gear.split(", ").count(),
                "{}: {}",
                m.name,
                m.gear
            );
        }
        let six = super::gear("Кольчужная рубаха, метательные копья (6), моргенштерн");
        assert_eq!(
            six,
            [("chain-shirt", 1), ("javelin", 6), ("morningstar", 1)]
        );
    }
}
