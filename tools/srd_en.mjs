// Разбор английского SRD 5.2.1 (Markdown из OmnisGM Rules, src/dnd/srd-5.2/en)
// в тексты статей: заклинания, чудесные предметы и существа. Идентификаторы —
// те же, что у русского справочника (английское название через дефис).
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const FILES = { spell: ['07_Spells.md', 3], magic: ['10_MagicItems.md', 4], monster: ['12_MonstersA-Z.md', 3], beast: ['13_Animals.md', 3] }
const SUMMARY = 220

export const slug = (name) => name.toLowerCase().replace(/['’]/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')

/** Следы инструментов в исходнике: метки книг, опечатка «1e/Day», прямой апостроф. */
const clean = (md) => md.replace(/\r/g, '').replace(/\|XPHB\|?/g, '').replace(/(\d)e\/Day/g, '$1/Day').replace(/'/g, '’')

/** Разделы нужного уровня: [название, текст]. */
function sections(md, level) {
  const out = []
  let open = null
  for (const line of clean(md).split('\n')) {
    const [, marks, name] = /^(#{1,6}) (.+)$/.exec(line) ?? []
    if (marks && marks.length <= level) {
      open = marks.length === level ? [name.trim(), []] : null
      if (open) out.push(open)
    } else open?.[1].push(line)
  }
  return out.map(([name, lines]) => [name, lines.join('\n').trim()])
}

const plain = (s) => s.replace(/\[\[(?:[^\]|]*\|)?([^\]]*)\]\]/g, '$1').replace(/[*_]{1,3}/g, '').replace(/\s+/g, ' ').trim()

/** Первое предложение: суть статьи в списках. */
export function gist(md) {
  const first = plain(md.split(/\n\s*\n/).find((p) => p.trim() && !/^[|>#-]|^Table:/.test(p.trim())) ?? '')
  const end = /[.!?](?:\s|$)/.exec(first)
  const out = end ? first.slice(0, end.index + 1) : first
  return out.length > SUMMARY ? `${out.slice(0, SUMMARY - 1).trimEnd()}…` : out
}

/** Без вида под названием («*Ring, Rare* …» — и той же строкой) и без разделителей. */
const text = (md) => md.replace(/^\*(?:[^*\n]+\*\s*\n|[^*\n]*, [^*\n]*\*\s*)/, '').replace(/^---\s*$/gm, '').replace(/^Table: (.+)$/gm, '**$1**').replace(/\n{3,}/g, '\n\n').trim()

function spell(md) {
  const facts = {}
  const label = { 'Casting Time': 'Время', Range: 'Дистанция', Component: 'Компоненты', Components: 'Компоненты', Duration: 'Длительность' }
  const body = text(md).replace(/^\*\*(Casting Time|Range|Components?|Duration):\*\*\s*(.+)$/gm, (_, name, value) => {
    facts[label[name]] = value.trim()
    return ''
  }).replace(/\n{3,}/g, '\n\n').trim()
  return { summary: gist(body), body, facts }
}

/** Особенности и действия существа — списком, как в русской статье. */
function monster(md) {
  const parts = sections(`# x\n${md}`, 4)
  const body = parts.map(([name, block]) => {
    const list = []
    for (const line of block.split('\n').map((l) => l.trim()).filter(Boolean)) {
      if (line.startsWith('**_')) list.push(`- ${line.replace(/^\*\*_(.+?)_\*\*/, '**$1**')}`)
      else if (/^- /.test(line) || !list.length) list.push(line)
      else list[list.length - 1] += ` ${line}`
    }
    return `### ${name}\n${list.join('\n')}`
  }).join('\n\n')
  const first = gist(/^- \*\*[^*]+\*\* (.+)$/m.exec(body)?.[1] ?? '')
  // Бросок атаки ничего не говорит о существе: тогда — что оно умеет.
  if (first && !/Attack Roll|Saving Throw/.test(first)) return { summary: first, body }
  const actions = [...(body.split(/^### /m).find((p) => p.startsWith('Actions')) ?? '').matchAll(/^- \*\*([^*]+?)\.?\*\*/gm)].map((m) => m[1])
  return { summary: actions.length ? `Actions: ${actions.join(', ')}.` : `${/^\*([^*]+)\*/m.exec(md)?.[1] ?? ''}.`, body }
}

/** Папка с английским SRD → `id статьи → { title, summary, body, facts? }`. */
export function readSrd(dir) {
  const out = {}
  for (const [kind, [file, level]] of Object.entries(FILES)) {
    const path = join(dir, file)
    if (!existsSync(path)) throw new Error(`нет файла ${path}`)
    for (const [name, md] of sections(readFileSync(path, 'utf8'), level)) {
      const creature = kind === 'monster' || kind === 'beast'
      const made = creature ? monster(md) : kind === 'spell' ? spell(md) : { summary: gist(text(md)), body: text(md) }
      out[`${creature ? 'monster' : kind}/${slug(name)}`] = { title: name, ...made }
    }
  }
  // Заклинания в описаниях существ и предметов ведут на свои статьи.
  const spells = new Set(Object.entries(out).filter(([id]) => id.startsWith('spell/')).map(([, a]) => a.title))
  for (const a of Object.values(out)) a.body = a.body.replace(/(?<!\*)\*([^*\n]+)\*(?!\*)/g, (all, name) => (spells.has(name) ? `*[[${name}]]*` : all))
  return out
}
