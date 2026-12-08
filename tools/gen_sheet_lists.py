"""Списки выбора для листа D&D 5e (`systems/dnd5e/lists`) из контента SRD.

Запуск из корня репозитория: python tools/gen_sheet_lists.py
"""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SYSTEM = ROOT / "systems" / "dnd5e"


def main() -> None:
    spells = json.loads((SYSTEM / "content" / "srd" / "spells.json").read_text(encoding="utf-8"))
    spells.sort(key=lambda s: (s["level"], s["name"]))
    out = [
        {"id": s["id"], "name": s["name"], "hint": "заговор" if s["level"] == 0 else f"{s['level']} круг"}
        for s in spells
    ]
    (SYSTEM / "lists").mkdir(exist_ok=True)
    (SYSTEM / "lists" / "spells.json").write_text(
        json.dumps(out, ensure_ascii=False, indent=1) + "\n", encoding="utf-8"
    )
    print(f"заклинаний: {len(out)}")

    srd = SYSTEM / "content" / "srd"
    gear = json.loads((srd / "items.json").read_text(encoding="utf-8"))
    magic = json.loads((srd / "magic-items.json").read_text(encoding="utf-8"))
    items = [{"id": f"item/{i['id']}", "name": i["name"], "hint": i.get("kind", "")} for i in gear]
    items += [{"id": f"magic/{i['id']}", "name": i["name"], "hint": i.get("rarity", "")} for i in magic]
    items.sort(key=lambda i: i["name"])
    (SYSTEM / "lists" / "items.json").write_text(
        json.dumps(items, ensure_ascii=False, indent=1) + "\n", encoding="utf-8"
    )
    print(f"предметов: {len(items)}")


if __name__ == "__main__":
    main()
