<div align="center">

<img src="app/src-tauri/icons/128x128@2x.png" width="120" alt="RustForge logo">

# RustForge

**Local virtual tabletop for D&D 5e where the program does the math**

[![Release](https://img.shields.io/github/v/release/DezFix/RustForge?label=release&color=blue)](https://github.com/DezFix/RustForge/releases/latest)
![Platform](https://img.shields.io/badge/platform-Windows-blue)
![Rules](https://img.shields.io/badge/rules-SRD%205.2.1-blue)

**English** · [Русский](README.ru.md)

[Download](https://github.com/DezFix/RustForge/releases/latest) · [What's new](https://github.com/DezFix/RustForge/releases) · [Report a bug](https://github.com/DezFix/RustForge/issues)

</div>

RustForge is a table for playing D&D over a local network. The game master runs the program on their computer, and players join from a browser by link. Rolls, damage, conditions, rest and turn order are counted by the rules of 2024. The interface and rules are in Russian and English.

## Features

- **Players install nothing.** A link and a browser are enough.
- **Automatic combat.** Attacks, saving throws, reactions, conditions, zones and weapon mastery follow the rules.
- **Living map.** Fog of war, walls, light, darkvision, height, auras and video maps.
- **Hidden things stay hidden.** The server does not send players the enemies, notes and tokens they should not see.
- **Character builder.** Heroes from level 1 to 20, with equipment, spells and level-up.
- **Tools for the master.** Media library, merchants, random NPCs, macros and undo of the last action in combat.
- **Rules reference.** Spells, creatures and items from SRD 5.2.1.

## Install

| File | Who it is for |
|---|---|
| `RustForge_…_x64-setup.exe` | The game master, on 64-bit Windows |

Download it from [Releases](https://github.com/DezFix/RustForge/releases/latest). Players need only a browser.

## Quick start

1. Open RustForge and create a world: **Новый мир** (New world).
2. Press **Впустить игроков** (Let players in).
3. Send players the link. They must be in the same local network or in the same Radmin VPN network.
4. Players open the link and choose a hero.
5. When the game is over, press **Закрыть вход** (Close the entrance).

## Limitations

- **Early version.** Not every spell from the SRD is automated yet.
- **Local network only.** To play over the internet, connect everyone with a VPN, such as Radmin VPN.
- **Only the master's computer keeps the world.** While it is off, players cannot join.
- **SRD content only.** Texts and pictures from the published D&D books are not included.

## Documentation

| Document | What it covers |
|---|---|
| [Development](docs/DEVELOPMENT.md) | Structure, build, checks, release |
| [Content sources](systems/dnd5e/content/srd/ATTRIBUTION.md) | Where the rules, translation and pictures come from |

## Build

You need Rust, Node.js 24 and Windows.

```bash
git clone https://github.com/DezFix/RustForge.git
cd RustForge/web
npm ci
npm run app:build
```

More commands are in [Development](docs/DEVELOPMENT.md).

## Support

RustForge is free. If you find it useful, you can support it on [Ko-fi](https://ko-fi.com/dezfix).

## License

The code is under the MIT license.

This work includes material from the System Reference Document 5.2.1 ("SRD 5.2.1") by Wizards of the Coast LLC, available at https://www.dndbeyond.com/srd. The SRD 5.2.1 is licensed under the [Creative Commons Attribution 4.0 International License](https://creativecommons.org/licenses/by/4.0/legalcode). Russian translation © 2026 Petr Radilov ([OmnisGM](https://rules.omnisgm.com)), CC BY 4.0. RustForge is not affiliated with Wizards of the Coast.
