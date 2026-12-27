// Перевод порциями. `--dump <папка>` — непереведённое по файлам с номерами;
// `--merge <файл…>` — строки «номер<TAB>перевод» в словарь.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { extract, ROOT } from './i18n-extract.mjs'

const DICT = join(ROOT, 'web/src/lib/i18n/en.json')
const dict = existsSync(DICT) ? JSON.parse(readFileSync(DICT, 'utf8')) : {}
const [mode, dir, ...rest] = process.argv.slice(2)
const all = extract()
if (mode === '--dump') {
  mkdirSync(dir, { recursive: true })
  const todo = [...all].filter(([k]) => !(k in dict)).map(([k, w]) => [k, [...w][0]]).sort((a, b) => a[1].localeCompare(b[1]))
  writeFileSync(join(dir, 'keys.json'), JSON.stringify(todo.map(([k]) => k)))
  const SIZE = 700
  for (let i = 0; i < todo.length; i += SIZE)
    writeFileSync(join(dir, `todo-${String(i / SIZE).padStart(2, '0')}.txt`), todo.slice(i, i + SIZE).map(([k], n) => `${i + n}\t${k}`).join('\n'))
  console.log(todo.length)
} else {
  const keys = JSON.parse(readFileSync(join(dir, 'keys.json'), 'utf8'))
  for (const f of rest)
    for (const l of readFileSync(f, 'utf8').split(/\r?\n/)) {
      const [n, en] = l.split('\t')
      if (en === undefined || !keys[+n]) { if (l.trim()) console.log('?', l); continue }
      const holes = keys[+n].split('{}').length - 1
      for (const m of en.matchAll(/\{(\d+)/g)) if (+m[1] >= holes) console.log('вставка', n, keys[+n], '→', en)
      dict[keys[+n]] = en === '-' ? null : en
    }
  writeFileSync(DICT, JSON.stringify(Object.fromEntries(Object.entries(dict).sort(([a], [b]) => (a < b ? -1 : 1))), null, 1) + '\n')
  console.log(Object.keys(dict).length)
}
