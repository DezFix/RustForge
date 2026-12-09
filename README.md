# RustForge

Локальный виртуальный стол в духе Foundry VTT: у мастера приложение, игроки заходят через браузер по ссылке. Правила игр — подключаемые WASM-системы (первая — D&D 5e, SRD 5.2.1).

- Открытые задачи: [PLAN.md](PLAN.md); архитектура, решения и история: [COMPLETED.md](COMPLETED.md)
- Макет интерфейса: [docs/mockup/foundry.html](docs/mockup/foundry.html)
- Авторам систем и плагинов: [docs/systems.md](docs/systems.md), [docs/modules.md](docs/modules.md)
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

Установщик Windows x64 (NSIS) собирается командой ниже. Файл установки и `latest.json` для обновлений находятся в `target/release/bundle/nsis/`. В кавычках — что нового в версии.

```powershell
npm --prefix web run app:installer -- "Что нового"
```

### Обновления

При запуске приложение мастера проверяет `latest.json` последнего релиза в GitHub (`DezFix/RustForge`). Если версия новее, на полке миров появляется «Вышла новая версия». Кнопка «Обновить» сохраняет все миры архивами в папку `backups` данных приложения, ставит новую версию и перезапускает приложение.

Релизы подписываются ключом `%USERPROFILE%\.tauriustforge.key`, его открытая часть записана в `app/src-tauri/tauri.conf.json`. Ключ не кладите в репозиторий и сохраните копию: без него выпущенные копии приложения не примут обновление.

Порядок выпуска:

1. Поднять `version` в `app/src-tauri/tauri.conf.json` и `app/src-tauri/Cargo.toml`.
2. Собрать установщик командой выше.
3. Выложить релиз командой, которую напечатает сборка (`gh release create v<версия> …`): установщик и `latest.json`. Репозиторий или его релизы должны быть доступны без входа.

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

`cargo test -p rustforge-protocol` заодно обновляет TypeScript-типы протокола в `web/src/lib/protocol`. Устройство репозитория — в [COMPLETED.md](COMPLETED.md#репозиторий).
