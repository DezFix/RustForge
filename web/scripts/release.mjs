// Сборка релиза приложения мастера: подписанный установщик NSIS и latest.json
// для обновлений. Ключ подписи — `~/.tauri/rustforge.key` (или переменная
// TAURI_SIGNING_PRIVATE_KEY). Выкладывает релиз человек: команда печатается в конце.
// Запуск (tauri берётся из web/node_modules): npm run app:installer -- "Что нового в этой версии"
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'

const REPO = 'DezFix/RustForge'
const root = resolve(import.meta.dirname, '../..')
const conf = JSON.parse(readFileSync(join(root, 'app/src-tauri/tauri.conf.json'), 'utf8'))
const version = conf.version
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
const setup = `${conf.productName}_${version}_x64-setup.exe`
const sig = join(dir, `${setup}.sig`)
if (!existsSync(sig)) {
  console.error(`Нет подписи ${sig}: проверьте ключ.`)
  process.exit(1)
}
const latest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    'windows-x86_64': {
      signature: readFileSync(sig, 'utf8').trim(),
      url: `https://github.com/${REPO}/releases/download/v${version}/${setup}`,
    },
  },
}
writeFileSync(join(dir, 'latest.json'), JSON.stringify(latest, null, 2))
console.log(`\nГотово: ${join(dir, setup)} и latest.json.`)
console.log(`Выложить релиз:\n  gh release create v${version} "${join(dir, setup)}" "${join(dir, 'latest.json')}" --repo ${REPO} --title "RustForge ${version}" --notes "${notes}"`)
