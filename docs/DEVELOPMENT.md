# Development

**English** · [Русский](DEVELOPMENT.ru.md)

How RustForge is arranged, built and checked.

## How it works

The master's program is a Tauri window with a server inside. The server owns the rights and dice rolls, and clients send only what they want to do. Each world is a separate SQLite database. The interface is written in Svelte and TypeScript, the map uses PixiJS. The rules are a separate WebAssembly module, so the core knows nothing about D&D.

| Path | What it holds |
|---|---|
| `app/src-tauri` | The master's program: window, worlds, updates, exchange over the network |
| `crates/server` | Server of the table |
| `crates/core`, `crates/storage` | Common logic, world storage |
| `crates/protocol` | Messages between the server and clients |
| `crates/system-api`, `crates/system-sdk`, `crates/systems` | Connection of game systems |
| `crates/wiki`, `crates/dungeon` | Reference and dungeon generator |
| `systems/dnd5e` | D&D 5e rules and SRD content |
| `systems/simple-d6` | A small example of a system |
| `web` | Interface of the master and players |
| `tools` | Import of the SRD and preparation of pictures |

TypeScript types are generated from Rust with `cargo test -p rustforge-protocol`. Do not edit them by hand.

## Commands

Run them in the `web` folder after `npm ci`:

| Command | What it does |
|---|---|
| `npm run app` | Starts the program for development |
| `npm run app:build` | Builds the program without an installer |
| `npm run app:installer -- "What is new"` | Builds a signed installer and `latest.json` for updates |

You need the Rust target `wasm32-unknown-unknown`:

```bash
rustup target add wasm32-unknown-unknown
```

## Checks

First build the interface: it is embedded in the server.

```bash
cd web && npm ci && npm run build && npm run check && cd ..
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

GitHub Actions runs the same checks on every push and builds an unsigned installer: **Actions → run → Artifacts → RustForge-setup**.

## Release

1. Set the version in `Cargo.toml`, `web/package.json` and `app/src-tauri/tauri.conf.json`.
2. Describe what is new in `docs/release-<version>.md`.
3. Push a tag: `git tag v<version>`, then `git push origin v<version>`. GitHub Actions checks the code, builds the installer and publishes the release.

For automatic updates the repository secrets need the signing key `TAURI_SIGNING_PRIVATE_KEY`: then `latest.json` is published next to the installer. Without the key the release is still published, but people have to download the update themselves.

You can also build a signed release on your own computer: `npm run app:installer -- "What is new"` with the key `~/.tauri/rustforge.key`. The script prints the command that publishes it.

Old worlds must open without losing data.
