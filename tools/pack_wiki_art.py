"""Crop two original 4×4 ImageGen contact sheets into the Wiki's WebP assets."""

from argparse import ArgumentParser
from pathlib import Path

from PIL import Image


CREATURES = """
monster/goblin-warrior monster/skeleton monster/young-red-dragon monster/mimic
monster/troll monster/giant-spider monster/werewolf monster/gelatinous-cube
species/human species/elf species/dwarf species/tiefling
class/fighter class/wizard class/cleric class/rogue
""".split()

MAGIC = """
spell/fireball spell/magic-missile spell/cure-wounds spell/shield
spell/lightning-bolt spell/ray-of-frost item/dagger item/longsword
item/plate-armor magic/potions-of-healing magic/wand-of-fireballs magic/spell-scroll
condition/prone condition/poisoned condition/blinded condition/frightened
""".split()


def pack(source: Path, ids: list[str], destination: Path) -> None:
    with Image.open(source) as atlas:
        if atlas.width != atlas.height:
            raise ValueError(f"Expected a square atlas: {source}")
        cuts = [round(atlas.width * i / 4) for i in range(5)]
        for index, article_id in enumerate(ids):
            row, column = divmod(index, 4)
            bounds = (
                cuts[column] + 3, cuts[row] + 3,
                cuts[column + 1] - 3, cuts[row + 1] - 3,
            )
            filename = f"{article_id.replace('/', '__')}.webp"
            atlas.crop(bounds).convert("RGB").save(destination / filename, quality=85)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("creatures", type=Path)
    parser.add_argument("magic", type=Path)
    args = parser.parse_args()
    output = Path(__file__).resolve().parents[1] / "systems" / "dnd5e" / "content" / "images"
    output.mkdir(exist_ok=True)
    pack(args.creatures, CREATURES, output)
    pack(args.magic, MAGIC, output)
