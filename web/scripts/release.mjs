// Сборка релиза приложения мастера: подписанный установщик NSIS и latest.json
// для обновлений. Ключ подписи — `~/.tauri/rustforge.key` (или переменная
// TAURI_SIGNING_PRIVATE_KEY). То же без сборки на своём компьютере делает GitHub
// по тегу v<версия> (.github/workflows/build.yml). Выкладывает релиз человек: команда печатается в конце.
// Запуск (tauri берётся из web/node_modules): npm run app:installer -- "Что нового в этой версии"
import { spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { REPO, root, setup, version, writeLatest } from './latest.mjs'

const notes = process.argv.slice(2).join(' ')

const key = process.env.TAURI_SIGNING_PRIVATE_KEY ?? join(homedir(), '.tauri', 'rustforge.key')
if (!process.env.TAURI_SIGNING_PRIVATE_KEY && !existsSync(key)) {
  console.error(`Нет ключа подписи: ${key}. Без него обновления не проверятся.`)
  process.exit(1)
}
const env = {
  ...process.env,
  TAURI_SIGNING_PRIVATE_KEY: key,
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? '',
}
const build = spawnSync('tauri build --bundles nsis', { cwd: root, env, stdio: 'inherit', shell: true })
if (build.status !== 0) process.exit(build.status ?? 1)

const dir = join(root, 'target/release/bundle/nsis')
try {
  writeLatest(dir, notes)
} catch (e) {
  console.error(e.message)
  process.exit(1)
}
console.log(`\nГотово: ${join(dir, setup)} и latest.json.`)
console.log(`Выложить релиз:\n  gh release create v${version} "${join(dir, setup)}" "${join(dir, 'latest.json')}" --repo ${REPO} --title "RustForge ${version}" --notes "${notes}"`)
