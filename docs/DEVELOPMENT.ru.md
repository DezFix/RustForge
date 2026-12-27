# Разработка

[English](DEVELOPMENT.md) · **Русский**

Как RustForge устроен, собирается и проверяется.

## Как это работает

Программа мастера — это окно Tauri с сервером внутри. Права и броски кубиков принадлежат серверу, а клиенты отправляют только то, что хотят сделать. Каждый мир — отдельная база SQLite. Интерфейс написан на Svelte и TypeScript, карта использует PixiJS. Правила вынесены в отдельный модуль WebAssembly, поэтому ядро ничего не знает о D&D.

| Путь | Что там |
|---|---|
| `app/src-tauri` | Программа мастера: окно, миры, обновления, обмен по сети |
| `crates/server` | Сервер стола |
| `crates/core`, `crates/storage` | Общая логика, хранение миров |
| `crates/protocol` | Сообщения между сервером и клиентами |
| `crates/system-api`, `crates/system-sdk`, `crates/systems` | Подключение игровых систем |
| `crates/wiki`, `crates/dungeon` | Справочник и генератор подземелий |
| `systems/dnd5e` | Правила D&D 5e и материалы SRD |
| `systems/simple-d6` | Небольшой пример системы |
| `web` | Интерфейс мастера и игроков |
| `tools` | Импорт SRD и подготовка картинок |

Типы TypeScript создаются из Rust командой `cargo test -p rustforge-protocol`. Не меняйте их вручную.

## Команды

Запускайте их в папке `web` после `npm ci`:

| Команда | Что делает |
|---|---|
| `npm run app` | Запускает программу для разработки |
| `npm run app:build` | Собирает программу без установщика |
| `npm run app:installer -- "Что нового"` | Собирает подписанный установщик и `latest.json` для обновлений |

Нужна цель Rust `wasm32-unknown-unknown`:

```bash
rustup target add wasm32-unknown-unknown
```

## Проверки

Сначала соберите интерфейс: он вшивается в сервер.

```bash
cd web && npm ci && npm run build && npm run check && cd ..
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

GitHub Actions запускает те же проверки при каждом push и собирает неподписанный установщик: **Actions → запуск → Artifacts → RustForge-setup**.

## Релиз

1. Укажите версию в `Cargo.toml`, `web/package.json` и `app/src-tauri/tauri.conf.json`.
2. Опишите новое в `docs/release-<версия>.md`.
3. Отправьте тег: `git tag v<версия>`, затем `git push origin v<версия>`. GitHub Actions проверит код, соберёт установщик и выложит релиз.

Чтобы программа обновлялась сама, в секретах репозитория нужен ключ подписи `TAURI_SIGNING_PRIVATE_KEY`: тогда рядом с установщиком появится `latest.json`. Без ключа релиз выйдет, но обновление придётся скачать вручную.

Собрать подписанный релиз можно и на своём компьютере: `npm run app:installer -- "Что нового"` с ключом `~/.tauri/rustforge.key`. Скрипт напечатает команду для публикации.

Старые миры должны открываться без потери данных.
