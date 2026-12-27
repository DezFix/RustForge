// latest.json для автообновления: версия, адрес установщика и его подпись.
// Установщик и `.sig` лежат рядом; файл пишется туда же.
// Запуск: node latest.mjs <папка с установщиком> "Что нового"
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

export const REPO = 'DezFix/RustForge'
export const root = resolve(import.meta.dirname, '../..')
const conf = JSON.parse(readFileSync(join(root, 'app/src-tauri/tauri.conf.json'), 'utf8'))
export const version = conf.version
export const setup = `${conf.productName}_${version}_x64-setup.exe`

export function writeLatest(dir, notes) {
  const sig = join(dir, `${setup}.sig`)
  if (!existsSync(sig)) throw new Error(`Нет подписи ${sig}: проверьте ключ.`)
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
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  writeLatest(process.argv[2], process.argv[3] ?? '')
}
