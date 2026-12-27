// Поиск по английским статьям: формы слов («goblins» → «Goblin»), название
// важнее текста, совпадения подсвечены. Ищет только в том, что есть в оглавлении.
export interface WikiText {
  title: string
  subtitle: string
  summary: string
  body: string
  facts: [string, string][]
}

export interface Part {
  text: string
  hit: boolean
}

export interface Found {
  id: string
  title: Part[]
  snippet: Part[]
}

interface Filter {
  section: string | null
  level: number | null
  school: string | null
  class: string | null
  cr: string | null
  pack?: string | null
}

const WORD = /[a-z0-9’']+/gi
const SNIPPET = 160

/** Основа слова: без окончаний множественного числа и времени. */
function stem(word: string): string {
  const w = word.toLowerCase().replaceAll('’', "'").replace(/'s?$/, '')
  if (w.length > 4 && w.endsWith('ies')) return `${w.slice(0, -3)}y`
  for (const end of ['ing', 'ed', 'es', 's']) if (w.endsWith(end) && w.length - end.length >= 3) return w.slice(0, -end.length)
  return w
}

const words = (text: string) => (text.match(WORD) ?? []).map(stem).filter(Boolean)

/** Текст без разметки: ссылки — подписью, без звёздочек и таблиц. */
const plain = (md: string) => md
  .replace(/\[\[(?:[^\]|]*\|)?([^\]]*)\]\]/g, '$1')
  .replace(/[*#|]+|^-+$|^> /gm, ' ')
  .replace(/\s+/g, ' ')
  .trim()

function marked(text: string, query: string[]): Part[] {
  const out: Part[] = []
  let at = 0
  for (const m of text.matchAll(WORD)) {
    const s = stem(m[0])
    const hit = query.find((q) => s.startsWith(q))
    if (!hit) continue
    const len = s === hit ? m[0].length : hit.length
    if (m.index > at) out.push({ text: text.slice(at, m.index), hit: false })
    out.push({ text: text.slice(m.index, m.index + len), hit: true })
    at = m.index + len
  }
  if (at < text.length) out.push({ text: text.slice(at), hit: false })
  return out
}

function snippet(text: string, query: string[]): Part[] {
  const first = [...text.matchAll(WORD)].find((m) => query.some((q) => stem(m[0]).startsWith(q)))?.index
  if (first === undefined) return []
  const from = first < 60 ? 0 : text.lastIndexOf(' ', first - 40) + 1
  const cut = text.slice(from, from + SNIPPET)
  const parts = marked(cut, query)
  if (from) parts.unshift({ text: '…', hit: false })
  if (from + SNIPPET < text.length) parts.push({ text: '…', hit: false })
  return parts
}

function fits(t: WikiText, meta: { section: string; pack?: string | null }, f: Filter): boolean {
  if (f.section && meta.section !== f.section) return false
  if (f.pack && meta.pack !== f.pack) return false
  const sub = t.subtitle.toLowerCase()
  if (f.level !== null && (sub.startsWith('cantrip') ? 0 : Number(/^level (\d)/.exec(sub)?.[1] ?? -1)) !== f.level) return false
  if (f.school && !sub.endsWith(f.school)) return false
  if (f.class && !(/\*\*Classes:\*\* (.*)$/m.exec(t.body)?.[1] ?? '').toLowerCase().includes(f.class)) return false
  return !f.cr || /cr ([\d/]+)/.exec(sub)?.[1] === f.cr
}

export function find(texts: Record<string, WikiText>, metas: { id: string; section: string; pack?: string | null }[], query: string, filter: Filter): Found[] {
  const q = words(query)
  if (!q.length && !filter.section && !filter.pack) return []
  const out: (Found & { score: number; name: string })[] = []
  for (const meta of metas) {
    const t = texts[meta.id]
    if (!t || !fits(t, meta, filter)) continue
    let score = 0
    let text = ''
    if (q.length) {
      const title = words(t.title)
      text = plain(`${t.summary === t.body ? '' : `${t.summary} `}${t.body}`)
      const all = words(`${t.subtitle} ${text}`)
      const inTitle = q.filter((w) => title.some((x) => x.startsWith(w))).length
      if (!q.every((w) => title.some((x) => x.startsWith(w)) || all.some((x) => x.startsWith(w)))) continue
      score = inTitle * 100 + (title.join(' ') === q.join(' ') ? 1000 : 0) + (inTitle === q.length ? 200 - title.length : 0)
    }
    out.push({ id: meta.id, title: marked(t.title, q), snippet: q.length ? snippet(text, q) : [], score, name: t.title })
  }
  return out.sort((a, b) => b.score - a.score || a.name.localeCompare(b.name, 'en')).map(({ id, title, snippet }) => ({ id, title, snippet }))
}
