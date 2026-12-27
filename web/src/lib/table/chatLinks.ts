// Ссылки в чате: названия заклинаний, оружия и предметов из вики становятся
// кликабельными — щелчок открывает плавающее окно со статьёй.
import type { ArticleMeta } from '../protocol/ArticleMeta'
import { lang } from '../i18n/lang'
import { shownMeta } from '../i18n/wiki'
import { named } from '../i18n/screen'

export type ChatPart = { text: string; id?: string; mark?: 'ok' | 'no' }

/** Исход броска в тексте: выделяется цветом. */
const OUTCOME = lang === 'ru'
  ? /(?<![\p{L}])(успешно|успех|попадание|крит|провал|промах|автопровал)(?![\p{L}])/giu
  : /\b(success|succeeds|critical hit|hits?|failure|fails|miss|misses)\b/gi

function outcomes(part: ChatPart): ChatPart[] {
  if (part.id) return [part]
  const out: ChatPart[] = []
  let at = 0
  for (const m of part.text.matchAll(OUTCOME)) {
    const i = m.index ?? 0
    if (i > at) out.push({ text: part.text.slice(at, i) })
    const w = m[0].toLowerCase()
    out.push({ text: m[0], mark: /провал|промах|fail|miss/.test(w) ? 'no' : 'ok' })
    at = i + m[0].length
  }
  if (at < part.text.length) out.push({ text: part.text.slice(at) })
  return out
}

/** Разделы вики, на которые ссылается чат. */
const LINKED = new Set(['spells', 'equipment', 'magicItems', 'homebrew'])

/** По-английски название отличает заглавная буква: «Light» — не «light». */
const word = (s: string) => (lang === 'ru' ? s.toLowerCase() : s)

let cached: { catalog: ArticleMeta[]; find: RegExp | null; ids: Map<string, string> } | null = null

function index(catalog: ArticleMeta[]) {
  if (cached?.catalog === catalog) return cached
  const ids = new Map<string, string>()
  for (const meta of catalog) {
    const a = shownMeta(meta)
    if (!LINKED.has(a.section) || a.title.length < 3) continue
    const key = word(a.title)
    // Статья системы важнее одноимённой статьи мира.
    if (!ids.has(key) || a.pack) ids.set(key, a.id)
  }
  const names = [...ids.keys()].sort((a, b) => b.length - a.length)
  const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const find = names.length ? new RegExp(`(?<![\\p{L}\\p{N}])(?:${names.map(escape).join('|')})(?![\\p{L}\\p{N}])`, lang === 'ru' ? 'giu' : 'gu') : null
  cached = { catalog, find, ids }
  return cached
}

/** Разбить текст чата на куски; у названия из вики есть `id` статьи, у исхода броска — `mark`. */
export function chatParts(text: string, catalog: ArticleMeta[] | null | undefined): ChatPart[] {
  return links(text, catalog).flatMap(outcomes)
}

function links(text: string, catalog: ArticleMeta[] | null | undefined): ChatPart[] {
  if (!catalog?.length || !text) return [{ text }]
  const { find, ids } = index(catalog)
  if (!find) return [{ text }]
  const out: ChatPart[] = []
  let at = 0
  for (const m of text.matchAll(find)) {
    const i = m.index ?? 0
    // Героиня «Лира» — не музыкальный инструмент.
    if (named(m[0])) continue
    if (i > at) out.push({ text: text.slice(at, i) })
    out.push({ text: m[0], id: ids.get(word(m[0])) })
    at = i + m[0].length
  }
  if (at < text.length) out.push({ text: text.slice(at) })
  return out
}
