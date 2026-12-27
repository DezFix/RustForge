// Английская вика: свои тексты статей по тем же id. Сервер о языке не знает,
// броски, области и предметы берутся из той же статьи — автоматика одна.
import type { Article } from '../protocol/Article'
import type { ArticleMeta } from '../protocol/ArticleMeta'
import type { WikiFilter } from '../protocol/WikiFilter'
import type { WikiHit } from '../protocol/WikiHit'
import { find, type Found, type WikiText } from './search'

let texts: Record<string, WikiText> | null = null

export async function loadWiki() {
  const { default: data } = await import('../../../../systems/dnd5e/lang/en/articles.json')
  texts = data as unknown as Record<string, WikiText>
}

const own = (id: string) => (texts && Object.hasOwn(texts, id) ? texts[id]! : null)

/** Название, подпись и суть статьи на языке интерфейса. */
export function shownMeta(m: ArticleMeta): ArticleMeta {
  const t = own(m.id)
  return t ? { ...m, title: t.title, subtitle: t.subtitle, summary: t.summary } : m
}

/** Статья на языке интерфейса; механика (`use`) — та же. */
export function shownArticle(a: Article): Article {
  const t = own(a.meta.id)
  return t ? { ...a, meta: shownMeta(a.meta), body: t.body, facts: t.facts.map(([label, value]) => ({ label, value })), source: SOURCE } : a
}

/** Текст для копии статьи в «Мой мир»; по-русски сервер берёт свой. */
export function copyText(id: string) {
  const t = own(id)
  if (!t) return undefined
  return { title: t.title, summary: t.summary, body: `${t.facts.map(([label, value]) => `- **${label}:** ${value}`).join('\n')}\n\n${t.body}\n\n*Source: ${SOURCE}*` }
}

/** Ответ сервера на поиск; статьи системы ищутся по английским текстам,
 *  статьи мира и свои пакеты — как нашёл сервер. */
export function shownHits(catalog: ArticleMeta[] | null, hits: WikiHit[], total: number, query: string, filter: WikiFilter): { hits: WikiHit[]; total: number } {
  if (!texts) return { hits, total }
  const rest = hits.filter((h) => !own(h.meta.id))
  const metas = new Map((catalog ?? []).filter((m) => own(m.id)).map((m) => [m.id, m]))
  const found: Found[] = find(texts, [...metas.values()], query, filter)
  return {
    hits: [...found.slice(0, 200).map((f) => ({ meta: shownMeta(metas.get(f.id)!), title: f.title, snippet: f.snippet })), ...rest],
    total: found.length + rest.length,
  }
}

const SOURCE = 'This work includes material from the System Reference Document 5.2.1 (“SRD 5.2.1”) by Wizards of the Coast LLC, available at https://www.dndbeyond.com/srd. '
  + 'The SRD 5.2.1 is licensed under the Creative Commons Attribution 4.0 International License, available at https://creativecommons.org/licenses/by/4.0/legalcode. '
  + 'Adapted and abridged by RustForge.'
