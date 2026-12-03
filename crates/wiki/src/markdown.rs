//! Простой текст из Markdown — для индекса и фрагментов поиска.

/// Убрать разметку: заголовки, выделение, таблицы, ссылки `[[Цель|подпись]]` → «подпись».
pub fn plain_text(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    for line in md.lines() {
        let line = line.trim();
        // Разделитель таблицы `|---|---|` пропускаем целиком.
        if line.starts_with('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
            continue;
        }
        let line = line.trim_start_matches(['#', '>', ' ']);
        let line = line.strip_prefix("- ").unwrap_or(line);
        let mut rest = line;
        while let Some(start) = rest.find("[[") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            match after.find("]]") {
                Some(end) => {
                    let inner = &after[..end];
                    out.push_str(inner.rsplit('|').next().unwrap_or(inner));
                    rest = &after[end + 2..];
                }
                None => {
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out.push(' ');
    }
    out.replace(['*', '_', '|', '`'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn strips_markup() {
        let md = "## Бой\n**Атака** по [[Состояния|состоянию]] и [[Огненный шар]].\n| a | b |\n|---|---|\n| 1 | 2 |";
        assert_eq!(
            super::plain_text(md),
            "Бой Атака по состоянию и Огненный шар. a b 1 2"
        );
    }
}
