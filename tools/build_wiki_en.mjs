// Английская вика: собирает systems/dnd5e/lang/en/articles.json по русским
// статьям (id, состав и порядок — оттуда) и английским текстам:
//   главы правил и состояния — systems/dnd5e/content/srd/en/*.md;
//   названия и короткие тексты — systems/dnd5e/lang/en/words.json;
//   заклинания, предметы и существа — SRD 5.2.1 на английском: папка
//   src/dnd/srd-5.2/en из OmnisGM-App/OmnisGM-Rules (второй довод).
//
// Запуск:
//   RUSTFORGE_WIKI_DUMP=<файл> cargo test -p rustforge-dnd5e --lib english::dump -- --ignored
//   node tools/build_wiki_en.mjs <файл> [<папка srd-5.2/en>]
//
// Равенство состава и чисел двух вик проверяет тест `articles::tests::english`.
import { readFileSync, writeFileSync } from 'node:fs'
import { translator } from '../web/src/lib/i18n/translate.ts'
import { readSrd } from './srd_en.mjs'

const [dump, srdDir] = process.argv.slice(2)
const json = (path) => JSON.parse(readFileSync(path, 'utf8'))
const at = (path) => new URL(path, import.meta.url)
const SYS = '../systems/dnd5e/'
const { names, words, written: ours, missing } = json(at(`${SYS}lang/en/words.json`))
const ui = json(at('../web/src/lib/i18n/en.json'))
const srd = { ...(srdDir ? readSrd(srdDir) : {}), ...ours }
// Разделы, которых нет в исходнике SRD, хотя они есть в русской статье.
for (const [id, part] of Object.entries(missing)) if (srd[id]) srd[id].body += `\n\n${part}`
const articles = json(dump)

const missed = new Map()
let where = ''
const tr = translator({ ...ui, ...words }, (s) => missed.set(s, where))
const CYR = /[А-Яа-яЁё]/

/** Главы файла: `## Название {#id}`, `> суть`, текст. */
function chapters(file) {
  const out = {}
  for (const part of readFileSync(at(`${SYS}content/srd/en/${file}`), 'utf8').split(/^## /m).slice(1)) {
    const [, title, id] = /^(.*) \{#(\w+)\}/.exec(part)
    const [, summary] = /^> (.*)$/m.exec(part)
    out[id] = { title, summary, body: part.slice(part.indexOf(summary) + summary.length).trim() }
  }
  return out
}
const written = { rule: chapters('rules.md'), condition: chapters('conditions.md') }

const titleOf = (id, title) => names[id] ?? srd[id]?.title ?? tr(title)
const byRu = new Map(articles.map((a) => [a.meta.title.toLowerCase(), a.meta.id]))
const enTitle = (ru) => {
  const id = byRu.get(ru.toLowerCase())
  return id ? (written[id.split('/')[0]]?.[id.split('/')[1]]?.title ?? titleOf(id, ru)) : tr(ru)
}

/** Строка разметки: метки, ссылки и таблица остаются, слова переводятся. */
function line(text) {
  const [, mark, rest] = /^(\s*(?:#{1,4} |[-*] |\d+\. |> )?)(.*)$/s.exec(text)
  if (rest.startsWith('|')) return mark + rest.split('|').map((c) => (c.trim() ? ` ${line(c.trim())} ` : c)).join('|')
  return mark + rest.split(/(\[\[[^\]]+\]\]|\*\*[^*]+\*\*|\*[^*]+\*)/).map((p) => {
    const link = /^\[\[([^\]|]+)(?:\|([^\]]+))?\]\]$/.exec(p)
    if (link) {
      const target = enTitle(link[1])
      const label = link[2] ? tr(link[2]) : target
      return label === target ? `[[${target}]]` : `[[${target}|${label}]]`
    }
    const bold = /^(\*+)([^*]+?)(\.?)(\*+)$/.exec(p)
    if (bold) return bold[1] + tr(bold[2]) + bold[3] + bold[4]
    return tr(p)
  }).join('')
}
/** «Черты» вида — Traits, а не Feats: слово одно, понятия разные. */
const text = (md) => md.split('\n').map(line).join('\n')

/** Текст из SRD, а строки, которые добавил справочник, — из русской статьи. */
function fromSrd(kind, own, body, summary) {
  // До первого раздела у существа — вид, суть и таблица характеристик.
  if (kind === 'monster') {
    const head = body.split(/^### /m)[0].trim().split(/\n{2,}/)
    return [...head.map((p) => (/^[*|]/.test(p) ? text(p) : summary)), own].join('\n\n')
  }
  const added = kind === 'spell' ? body.split('\n\n').filter((p) => /^(Спасбросок: |\*\*Классы:\*\*)/.test(p)) : []
  return [own, ...added.map(text)].join('\n\n')
}

const absent = []
const out = {}
for (const { meta, body, facts } of articles) {
  where = meta.id
  const [kind, id] = meta.id.split('/')
  const ready = written[kind]?.[id]
  const own = srd[meta.id]
  if (srdDir && !own && ['spell', 'magic', 'monster'].includes(kind)) absent.push(meta.id)
  const a = {
    title: ready?.title ?? titleOf(meta.id, meta.title),
    // «Bestiary · CR 14 · Dragon (Chromatic)»: вид существа — с заглавной.
    subtitle: kind === 'monster' ? tr(meta.subtitle).replace(/ · ([a-z])/g, (_, c) => ` · ${c.toUpperCase()}`) : tr(meta.subtitle),
    summary: ready?.summary ?? own?.summary ?? line(meta.summary),
    body: ready?.body ?? (own && fromSrd(kind, own.body, body, own.summary)) ?? text(kind === 'species' ? body.replace(/^### Черты$/m, '### Traits') : body),
    facts: facts.map((f) => [kind === 'magic' && f.label === 'Вид' ? 'Category' : tr(f.label), own?.facts?.[f.label] ?? tr(f.value)]),
  }
  out[meta.id] = a
}

writeFileSync(at(`${SYS}lang/en/articles.json`), `${JSON.stringify(out, null, 1)}\n`)
// Названия и суть для экрана: «Огненный шар» в листе, на карте и в чате.
const titles = {}
for (const { meta } of articles) if (!CYR.test(out[meta.id].summary)) titles[meta.summary.trim()] ??= out[meta.id].summary
for (const { meta } of articles) titles[meta.title] = titles[meta.title] && !titles[meta.title].includes('.') ? titles[meta.title] : out[meta.id].title
writeFileSync(at(`${SYS}lang/en/titles.json`), `${JSON.stringify(titles, null, 1)}\n`)
const left = Object.entries(out).filter(([, a]) => CYR.test(JSON.stringify(a)))
const kinds = {}
for (const [id] of left) kinds[id.split('/')[0]] = (kinds[id.split('/')[0]] ?? 0) + 1
console.log(`статей ${articles.length}, с непереведённым: ${left.length}`, kinds)
if (absent.length) console.log('нет в SRD:', absent.join(' '))
if (process.env.MISSED) writeFileSync(process.env.MISSED, [...missed].map(([s, id]) => `${id}\t${s}`).join('\n'))
