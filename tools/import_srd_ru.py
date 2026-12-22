#!/usr/bin/env python3
"""Импорт русского перевода SRD 5.2.1 (CC BY 4.0) в данные RustForge.

Источник текста — OmnisGM Rules: https://rules.omnisgm.com
Репозиторий: https://github.com/OmnisGM-App/OmnisGM-Rules
Перевод © 2026 Petr Radilov (OmnisGM), лицензия CC BY 4.0.

Запуск:
    python tools/import_srd_ru.py <путь к src/dnd/srd-5.2/ru>

Скрипт перезаписывает:
    systems/dnd5e/content/srd/spells.json
    systems/dnd5e/content/srd/monsters.json
    systems/dnd5e/content/srd/magic-items.json
и дополняет описания в systems/dnd5e/content/srd/items.json.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRD = ROOT / "systems" / "dnd5e" / "content" / "srd"

SIZE = ["Крошечный", "Маленький", "Средний", "Большой", "Огромный", "Громадный"]
# Размер в подзаголовке стоит в роде типа: «большая аберрация», «огромное исчадие».
SIZE_STEMS = ["крошечн", "маленьк", "средн", "больш", "огромн", "громадн"]


def split_size(sub):
    """«Большая аберрация» → («Большой», «аберрация»); «средний или маленький
    гуманоид» → («Средний или Маленький», «гуманоид»)."""
    words = sub.split()
    first = words[0].lower() if words else ""
    for stem, size in zip(SIZE_STEMS, SIZE):
        if first.startswith(stem):
            if len(words) > 3 and words[1].lower() == "или":
                other, _ = split_size(" ".join(words[2:]))
                return f"{size} или {other}", " ".join(words[3:])
            return size, " ".join(words[1:])
    return "Средний", sub
SCHOOL = {
    "Ограждение": "abjuration",
    "Вызов": "conjuration",
    "Прорицание": "divination",
    "Очарование": "enchantment",
    "Воплощение": "evocation",
    "Иллюзия": "illusion",
    "Некромантия": "necromancy",
    "Преобразование": "transmutation",
}
ABIL = ["Сила", "Ловкость", "Телосложение", "Интеллект", "Мудрость", "Харизма"]
ABIL_SHORT = ["Сил", "Лвк", "Тел", "Инт", "Мдр", "Хар"]
SAVE_KEYS = {"Силы": "str", "Ловкости": "dex", "Телосложения": "con", "Интеллекта": "int", "Мудрости": "wis", "Харизмы": "cha"}
COLORS = ["#7a2a1f", "#2a4a6a", "#3a5a2a", "#5a3a6a", "#6a4a1f", "#4a3a2a", "#2a5a5a", "#6a2a4a"]


def lines_of(path):
    return Path(path).read_text(encoding="utf-8").splitlines()


def slug(name):
    s = name.lower().replace("'", "").replace("’", "")
    s = re.sub(r"[^a-z0-9]+", "-", s).strip("-")
    return s


def clean_inline(s):
    s = s.replace("**", "").replace("__", "").replace("*", "")
    s = re.sub(r"\[\[([^|\]]+)\|?[^\]]*\]\]", r"\1", s)
    return s.strip()


def one_sentence(text, limit=220):
    text = clean_inline(text.replace("\n", " "))
    text = re.sub(r"\s+", " ", text).strip()
    if not text:
        return ""
    m = re.search(r"[.!?](?:\s|$)", text)
    out = text[: m.end()] if m else text
    if len(out) > limit:
        out = out[: limit - 1].rstrip() + "…"
    return out


def heading_blocks(path, level):
    """(русское имя, английское имя, тело) для заголовков вида «Имя (English)»."""
    lines = lines_of(path)
    out = []
    i = 0
    while i < len(lines):
        line = lines[i]
        m = re.match(r"^(#{2,5}) (.+)$", line)
        if m and len(m.group(1)) == level:
            head = m.group(2)
            hm = re.match(r"^(.+?) \((.+)\)$", head)
            if hm and re.search(r"[A-Za-z]", hm.group(2)):
                body = []
                i += 1
                while i < len(lines):
                    nxt = re.match(r"^(#{1,5}) ", lines[i])
                    if nxt and len(nxt.group(1)) <= level:
                        break
                    body.append(lines[i])
                    i += 1
                out.append((hm.group(1).strip(), hm.group(2).strip(), "\n".join(body).strip()))
                continue
        i += 1
    return out


def first_paragraph(text):
    for para in re.split(r"\n\s*\n", text.strip()):
        para = para.strip()
        if not para or para.startswith(("*", "**", "-", "|", ">", "#")):
            continue
        return para
    return ""


def wiki_ru(text):
    # В исходнике рядом с русскими названиями встречаются английские дубли.
    text = re.sub(r" \((?:Giant Fly|Berserker|Treant|Shrieker Fungi|Bulette|Mummy(?: Lord)?|Avatar of Death|Animated Object|Otherworldly Steed|Giant Insect|Draconic Spirit)\)", "", text)
    return text.replace("Table: ", "Таблица. ")


def parse_spells(src):
    parsed = {slug(en): (ru, body) for ru, en, body in heading_blocks(src / "07_Spells.md", 3)}
    old = json.loads((SRD / "spells.json").read_text(encoding="utf-8"))
    by_id = {s["id"]: s for s in old}

    # 15 заклинаний SRD 5.2, которых не было в стартовом наборе.
    classes = {
        "aura-of-life": ["cleric", "paladin"],
        "charm-monster": ["bard", "druid", "sorcerer", "warlock", "wizard"],
        "chromatic-orb": ["sorcerer", "wizard"],
        "dissonant-whispers": ["bard"],
        "dragons-breath": ["sorcerer", "wizard"],        "ensnaring-strike": ["ranger"],
        "enthrall": ["bard", "warlock"],
        "freezing-sphere": ["sorcerer", "wizard"],
        "hex": ["warlock"],
        "ice-knife": ["druid", "sorcerer", "wizard"],
        "mind-spike": ["sorcerer", "warlock", "wizard"],
        "searing-smite": ["paladin"],
        "shining-smite": ["paladin"],
        "summon-dragon": ["wizard"],
        "vitriolic-sphere": ["sorcerer", "wizard"],
    }
    aliases = {"arcanist-s-magic-aura": "arcanists-magic-aura", "hunter-s-mark": "hunters-mark"}

    out = []
    for en_slug, (ru, body) in sorted(parsed.items(), key=lambda kv: kv[0]):
        sid = aliases.get(en_slug, en_slug)
        base = by_id.get(sid)
        if base is None and sid not in classes:
            continue
        subtitle = re.search(r"^\*(.+?)\*$", body, re.M)
        subtitle = subtitle.group(1) if subtitle else ""
        lvl = 0
        lm = re.search(r"(\d+)-го (?:круга|уровня)", subtitle)
        if lm:
            lvl = int(lm.group(1))
        school_ru = next((name for name in SCHOOL if name.casefold() in subtitle.casefold()), "")
        school = base["school"] if base else SCHOOL[school_ru]
        fields = {}
        for key, label in [
            ("time", "Время накладывания"),
            ("range", "Дистанция"),
            ("components", "Компоненты"),
            ("duration", "Длительность"),
        ]:
            m = re.search(rf"\*\*{label}:\*\*\s*(.+)", body)
            fields[key] = clean_inline(m.group(1)) if m else ""
        # Описание — всё после последней записи шапки.
        desc = body
        pos = 0
        for label in ["Время накладывания", "Дистанция", "Компоненты", "Длительность"]:
            m = re.search(rf"\*\*{label}:\*\*[^\n]*", body)
            if m:
                pos = max(pos, m.end())
        desc = body[pos:].strip()
        if not desc:
            desc = body
        item = base or {
            "id": sid,
            "name": ru,
            "level": lvl,
            "school": school,
            "classes": classes.get(sid, []),
            "time": fields["time"],
            "range": fields["range"],
            "components": fields["components"],
            "duration": fields["duration"],
            "concentration": "концентрация" in (fields["duration"] + subtitle).lower(),
            "ritual": "ритуал" in (fields["time"] + subtitle).lower(),
            "summary": one_sentence(first_paragraph(desc)),
            "attack": False,
            "save": None,
            "damage": None,
        }
        item["name"] = ru
        if sid == "spiritual-weapon":
            desc = desc.replace("за каждые два уровня ячейки выше 2-го", "за каждый уровень ячейки выше 2-го")
        elif sid in ("dissonant-whispers", "flaming-sphere"):
            desc = desc.split("**_Использование ячейки более высокого уровня")[0].rstrip()
        item["text"] = wiki_ru(desc)
        item["level"] = lvl
        item["school"] = school
        item["time"] = fields["time"]
        item["range"] = fields["range"]
        item["components"] = "В, С" if sid == "scorching-ray" else fields["components"]
        item["duration"] = fields["duration"]
        item["concentration"] = "концентрация" in (fields["duration"] + subtitle).lower()
        item["ritual"] = "ритуал" in (fields["time"] + subtitle).lower()
        if not item.get("summary"):
            item["summary"] = one_sentence(first_paragraph(desc))
        out.append(item)
    # «Притворной смерти» в SRD 5.2 нет.
    out = [s for s in out if s["id"] != "feign-death"]
    return out


def parse_monsters(src):
    out = []
    for path in [src / "12_MonstersA-Z.md", src / "13_Animals.md"]:
        lines = lines_of(path)
        i = 0
        while i < len(lines):
            m = re.match(r"^### (.+?) \(([A-Za-z][^)]*)\)$", lines[i])
            if not m:
                i += 1
                continue
            ru, en = m.group(1).strip(), m.group(2).strip()
            body = []
            i += 1
            while i < len(lines) and not re.match(r"^#{1,3} ", lines[i]):
                body.append(lines[i])
                i += 1
            text = "\n".join(body).strip()
            mon = parse_monster(ru, en, text)
            if mon:
                out.append(mon)
    out.sort(key=lambda x: x["name"])
    return out


def parse_monster(ru, en, text):
    sub = re.search(r"^\*(.+?)\*$", text, re.M)
    sub = sub.group(1) if sub else ""
    size, rest = split_size(sub)
    kind, _, align = rest.partition(",")
    kind = kind.strip().lower() or "существо"
    align = align.strip() or "без мировоззрения"

    def field(label):
        m = re.search(rf"^- \*\*{label}:\*\*\s*(.+)$", text, re.M)
        return clean_inline(m.group(1)) if m else ""

    ac_raw = field("Класс доспеха")
    ac_m = re.match(r"(\d+)\s*(?:\((.+)\))?", ac_raw)
    ac = int(ac_m.group(1)) if ac_m else 10
    ac_note = (ac_m.group(2) or "") if ac_m else ""

    hp_raw = field("Хиты")
    hp_m = re.match(r"(\d+)\s*(?:\((.+)\))?", hp_raw)
    hp = int(hp_m.group(1)) if hp_m else 1
    dice = (hp_m.group(2) or f"{hp}").replace(" ", "") if hp_m else str(hp)

    abilities = [10] * 6
    mods = [0] * 6
    saves = [0] * 6
    table = re.search(r"\|\s*ЗНАЧ\s*\|(.+)\|\s*\n\|\s*МОД\s*\|(.+)\|\s*\n\|\s*СПАС\s*\|(.+)", text)
    if table:
        def ints(row):
            return [int(x) for x in re.findall(r"[-+]?\d+", row)]

        vals, mods, saves = ints(table.group(1))[:6], ints(table.group(2))[:6], ints(table.group(3))[:6]
        if len(vals) == 6:
            abilities = vals
        if len(mods) != 6:
            mods = [0] * 6
        if len(saves) != 6:
            saves = [0] * 6
    save_text = ", ".join(
        f"{ABIL_SHORT[i]} {saves[i]:+d}" for i in range(6) if i < len(saves) and saves[i] != mods[i]
    )

    cr_raw = field("ПО")
    if not cr_raw:
        m = re.search(r"^- \*\*ПО\*\*:?\s*(.+)$", text, re.M)
        cr_raw = clean_inline(m.group(1)) if m else ""
    cr_m = re.search(r"([0-9/]+)", cr_raw)
    cr = cr_m.group(1) if cr_m else "0"
    # «ОО 13 000, или 15 000 в логове»: тысячи отделены пробелом.
    xp_m = re.search(r"ОО\s*(\d[\d\s  ]*)", cr_raw)
    xp = int(re.sub(r"\D", "", xp_m.group(1))) if xp_m else 0
    lair_m = re.search(r"или\s*(\d[\d\s  ]*)в логове", cr_raw)
    lair_xp = int(re.sub(r"\D", "", lair_m.group(1))) if lair_m else 0
    init_m = re.match(r"[+-]\d+", field("Инициатива").replace("−", "-"))

    sections = {"Особенности": "traits", "Действия": "actions", "Бонусные действия": "bonus", "Реакции": "reactions", "Легендарные действия": "legendary"}
    parsed = {k: [] for k in sections.values()}
    cur = None
    chunk = []
    for line in text.splitlines():
        hm = re.match(r"^#### (.+)$", line)
        if hm:
            if cur:
                parsed[cur].extend(parse_named(chunk))
            cur = sections.get(hm.group(1).strip())
            chunk = []
            continue
        if cur is not None:
            chunk.append(line)
    if cur:
        parsed[cur].extend(parse_named(chunk))

    # Первое умение или действие — краткая суть для списка.
    first = parsed["traits"][0]["text"] if parsed["traits"] else ""
    if not first and parsed["actions"]:
        first = parsed["actions"][0]["text"]
    # Первая фраза броска — «Рукопашная атака: +5, досягаемость 5 футов.»:
    # вместо неё — перечень действий.
    if re.match(r"\W*(Рукопашная|Дальнобойная|Спасбросок) ", first):
        names = [re.sub(r"\s*\(.*?\)", "", a["name"]).strip().lower() for a in parsed["actions"]]
        first = f"Действия: {', '.join(names)}."
    summary = one_sentence(first) or f"{size} {kind}, {align}."

    color = COLORS[sum(map(ord, kind)) % len(COLORS)]
    monster = {
        "id": slug(en),
        "name": ru,
        "size": size,
        "type": kind,
        "alignment": align,
        "ac": ac,
        "acNote": ac_note,
        "hp": hp,
        "hpDice": dice,
        "speed": field("Скорость"),
        "initiative": int(init_m.group(0)) if init_m else None,
        "abilities": abilities,
        "saves": save_text,
        "skills": field("Навыки"),
        "resist": field("Сопротивления"),
        "immune": field("Иммунитеты"),
        "vulnerable": field("Уязвимости").replace("*", ""),
        "senses": field("Чувства"),
        "languages": field("Языки"),
        "gear": field("Снаряжение"),
        "cr": cr,
        "xp": xp,
        "lairXp": lair_xp,
        "summary": summary,
        "traits": parsed["traits"],
        "actions": parsed["actions"],
        "bonus": parsed["bonus"],
        "reactions": parsed["reactions"],
        "legendary": parsed["legendary"],
        "color": color,
    }


def parse_named(lines):
    out = []
    cur = None
    for line in lines:
        m = re.match(r"^\s*\*\*(.+?)\*\*\s*(.*)$", line)
        if m:
            if cur:
                out.append(cur)
            name = m.group(1).strip().strip("_").rstrip(".").strip()
            cur = {"name": name, "text": m.group(2).strip()}
            continue
        if cur is not None:
            s = line.strip()
            if s:
                cur["text"] = (cur["text"] + " " + s).strip()
    if cur:
        out.append(cur)
    return out


def split_top(s):
    """Разделить по запятой вне круглых скобок."""
    depth = 0
    for i, ch in enumerate(s):
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth = max(0, depth - 1)
        elif ch == "," and depth == 0:
            return s[:i], s[i + 1:]
    return s, ""


def parse_magic(src):
    out = []
    for ru, en, body in heading_blocks(src / "10_MagicItems.md", 4):
        sub = re.search(r"^\*(.+?)\*$", body, re.M)
        sub = sub.group(1) if sub else ""
        kind, rarity = split_top(sub)
        kind = kind.strip() or "Чудесный предмет"
        rarity = rarity.strip()
        attune = "настройка" in rarity.lower()
        rarity = re.sub(r"\s*\(.*?\)", "", rarity).strip() or "необычный"
        desc = body
        m = re.search(r"^\*.*?\*$", body, re.M)
        if m:
            desc = body[m.end():].strip()
        desc = wiki_ru(desc)
        roll = re.search(r"(\d+d\d+(?:\s*[+-]\s*\d+)?)", desc)
        out.append({
            "id": slug(en),
            "name": ru,
            "kind": kind,
            "rarity": rarity,
            "attunement": attune,
            "summary": one_sentence(first_paragraph(desc)),
            "text": desc,
            "roll": roll.group(1).replace(" ", "") if roll else None,
        })
    out.sort(key=lambda x: x["name"])
    return out


def fill_items():
    path = SRD / "items.json"
    items = json.loads(path.read_text(encoding="utf-8"))
    for it in items:
        if it.get("summary") and not it["summary"].startswith(f"{it.get('kind')},"):
            continue
        if it.get("weapon"):
            w = it["weapon"]
            kind = "Воинское" if w.get("martial") else "Простое"
            text = f"{kind} оружие, урон {w.get('damage')} {w.get('damageType')}"
            if w.get("range"):
                text += f", дистанция {w['range']} фт"
            text += "."
        elif it.get("armor"):
            base = it['armor']['base']
            text = f"Щит даёт +{base} к КЗ." if it['armor']['category'] == 'shield' else f"Доспех, базовый КЗ {base}."
        else:
            label = {'ammo': 'Боеприпасы', 'focus': 'Магическая фокусировка', 'tool': 'Инструменты'}.get(it.get('kind'), 'Снаряжение')
            weight = str(it.get('weight', 0)).replace('.', ',')
            text = f"{label}, вес {weight} фнт."
        it["summary"] = text
    write_list(path, items)


def write_list(path, data):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("[\n")
        f.write(",\n".join(json.dumps(x, ensure_ascii=False, separators=(",", ":")) for x in data))
        f.write("\n]\n")


def verify_catalog(path, entries):
    """Сверить результат с уже проверенным составом этой редакции SRD."""
    current = json.loads(path.read_text(encoding="utf-8"))
    expected = {entry["id"] for entry in current}
    ids = [entry["id"] for entry in entries]
    actual = set(ids)
    if len(ids) != len(actual):
        raise ValueError(f"{path.name}: повторяющиеся идентификаторы")
    if actual != expected:
        raise ValueError(
            f"{path.name}: проверьте изменения по оригиналу SRD 5.2.1. "
            f"Добавлены: {sorted(actual - expected)}. Пропали: {sorted(expected - actual)}"
        )


def main():
    if len(sys.argv) < 2:
        print("Укажите папку src/dnd/srd-5.2/ru репозитория OmnisGM-Rules")
        return 1
    src = Path(sys.argv[1])
    spells = parse_spells(src)
    monsters = parse_monsters(src)
    magic = parse_magic(src)
    print("заклинаний:", len(spells), "монстров:", len(monsters), "чудесных предметов:", len(magic))
    catalogs = {"spells.json": spells, "monsters.json": monsters, "magic-items.json": magic}
    for filename, entries in catalogs.items():
        verify_catalog(SRD / filename, entries)
    for filename, entries in catalogs.items():
        write_list(SRD / filename, entries)
    fill_items()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
