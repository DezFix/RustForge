# RustForge

Локальный виртуальный стол для D&D: у мастера приложение, игроки заходят через браузер по ссылке.
«RustForge» — название проекта (раньше — рабочее «DnD-Fan»).

- План и критерии этапов: [PLAN.md](PLAN.md)
- Макет интерфейса: [docs/mockup/foundry.html](docs/mockup/foundry.html)
- Правила работы над проектом: [CLAUDE.md](CLAUDE.md)

## Что нужно

- Rust (stable) и Node.js 20+.
- Windows: WebView2 (есть в Windows 10/11).

Один раз установите веб-зависимости:

```powershell
npm --prefix web install
```

## Запуск

Приложение мастера в режиме разработки (сам поднимет Vite):

```powershell
npm --prefix web run app
```

Сборка готового `.exe` (веб-интерфейс вшит внутрь) — `target/release/rustforge-app.exe`:

```powershell
npm --prefix web run app:build
```

Установщик Windows x64 (NSIS) собирается командой ниже. Файл установки находится в `target/release/bundle/nsis/`.

```powershell
npm --prefix web run app:installer
```

## Обмен между мастерами

На главной можно сохранить открытый мир кнопкой «В архив» или выбранную кампанию кнопкой «Архив кампании». Кнопка «Из архива» добавляет копию на полку миров. Кампания открывается как отдельный мир со своими сценами, связанными героями и статьями «Мой мир» из исходного мира.

Для обмена подключите оба ПК к одной локальной IPv4-сети. На первом ПК в панели «Обмен по сети» выберите «Поделиться миром» или «Поделиться кампанией». На втором нажмите «Найти в сети» и «Забрать копию». Если Windows запросит доступ к сети для RustForge, разрешите его для частной сети. Кнопка «Закрыть обмен» завершает публикацию.

## Отладка

Только сервер, без окна мастера (отладка). Аргументы — пароль, порт и папка мира:

```powershell
npm --prefix web run gate -- лунный-камень 7777 target/debug-world
```

Окно мастера в обычном браузере (только для разработки): запустите сервер выше на порту 7777, затем

```powershell
npm --prefix web run dev
```

и откройте `http://localhost:5173/?master=dev`. Работа с мирами, архивы и QR в этом режиме недоступны.

## Проверки

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p rustforge-server --features dev-master --all-targets -- -D warnings
cargo test --workspace
npm --prefix web run check
```

`cargo test -p rustforge-protocol` заодно обновляет TypeScript-типы протокола в `web/src/lib/protocol`.
`cargo test -p rustforge-core` проверяет целостность контента `content/srd` (все ссылки между файлами ведут на существующие записи).

## Устройство

| Папка | Что внутри |
|---|---|
| `crates/protocol` | сообщения клиент↔сервер; из них генерируются TS-типы |
| `crates/server` | «Врата»: axum, WebSocket, комната и сессии, встроенный веб |
| `crates/core` | кубы, контент правил SRD (`rules`), расчёт героя (`hero`) |
| `crates/storage` | SQLite мира, картинки, архив мира |
| `crates/wiki` | вики: статьи SRD и «Мой мир», поиск tantivy с русским стеммером |
| `content/srd` | полный SRD 5.2.1 на русском: правила, 9 видов, 12 классов, 4 предыстории, 17 черт, 80 предметов снаряжения, 339 заклинаний, 330 существ, 258 чудесных предметов (JSON и Markdown) |
| `content/portraits.json` | встроенная галерея портретов (картинки — `web/public/portraits`) |
| `tools/gen_portraits.py` | генератор SVG-портретов галереи: `python tools/gen_portraits.py .` |
| `tools/gen_monsters.py` | устарел: бестиарий теперь импортируется из SRD целиком |
| `tools/import_srd_ru.py` | импорт русского SRD 5.2.1 (OmnisGM, CC BY 4.0) в `content/srd` |
| `app/src-tauri` | приложение мастера (Tauri 2) |
| `web` | интерфейс на Svelte 5 — один и тот же для мастера и игроков |
