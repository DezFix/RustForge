// Маленький Markdown для статей вики: заголовки, абзацы, списки, таблицы,
// **жирный**, *курсив*, ссылки [[Статья|подпись]] и [[@actor:id|Имя]]. Весь текст экранируется —
// HTML из статей не исполняется (статьи пишет мастер, читают игроки).

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}

/** Строка: экранирование, выделение и ссылки. */
function inline(src: string): string {
  let s = esc(src)
  s = s.replace(/\[\[([^\]|]+)(?:\|([^\]]+))?\]\]/g, (_, target: string, label?: string) => {
    // [[@actor:id|Имя]], [[@item:id|Предмет]] — ссылка по id, а не по названию.
    const ref = /^@(actor|item|article):([\w/.-]+)$/.exec(target.trim())
    if (ref) return `<a class="wl" href="#" data-kind="${ref[1]}" data-id="${ref[2]}">${(label ?? ref[2]).trim()}</a>`
    return `<a class="wl" href="#" data-wiki="${target.trim()}">${(label ?? target).trim()}</a>`
  })
  // «**_Мультиатака._**» — то же выделение, что и без подчёркиваний.
  s = s.replace(/\*\*_([^*]+)_\*\*/g, '<b>$1</b>').replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>')
  s = s.replace(/\*([^*]+)\*/g, '<i>$1</i>')
  return s
}

export function renderMarkdown(md: string): string {
  const out: string[] = []
  const lines = md.replace(/\r/g, '').split('\n')
  let para: string[] = []
  let list: string[] = []
  let table: string[][] = []
  let quote: string[] = []
  const flush = () => {
    if (para.length) out.push(`<p>${inline(para.join(' '))}</p>`)
    if (list.length) out.push(`<ul>${list.map((l) => `<li>${inline(l)}</li>`).join('')}</ul>`)
    if (table.length) {
      const [head, ...rows] = table
      out.push(
        `<table><thead><tr>${head.map((c) => `<th>${inline(c)}</th>`).join('')}</tr></thead><tbody>${rows
          .map((r) => `<tr>${r.map((c) => `<td>${inline(c)}</td>`).join('')}</tr>`)
          .join('')}</tbody></table>`,
      )
    }
    if (quote.length) {
      // Цитата из одного абзаца — строкой, иначе (блок характеристик) — со своей разметкой.
      const many = quote.length > 1 && quote.some((l) => !l || /^[#|]/.test(l))
      out.push(`<blockquote>${many ? `\n${renderMarkdown(quote.join('\n'))}\n` : inline(quote.join(' ').trim())}</blockquote>`)
    }
    para = []
    list = []
    table = []
    quote = []
  }
  for (const raw of lines) {
    const line = raw.trim()
    if (line === '>' || line.startsWith('> ')) {
      if (para.length || list.length || table.length) flush()
      quote.push(line.slice(2))
      continue
    }
    if (quote.length) flush()
    if (!line) {
      flush()
      continue
    }
    const h = /^(#{1,6})\s+(.*)$/.exec(line)
    if (h) {
      flush()
      const level = Math.min(4, h[1].length + 1)
      out.push(`<h${level}>${inline(h[2])}</h${level}>`)
      continue
    }
    if (line.startsWith('|')) {
      if (para.length || list.length) flush()
      if (/^\|[\s:|-]+\|$/.test(line)) continue
      table.push(line.replace(/^\||\|$/g, '').split('|').map((c) => c.trim()))
      continue
    }
    const li = /^[-*]\s+(.*)$/.exec(line) ?? /^\d+\.\s+(.*)$/.exec(line)
    if (li) {
      if (para.length || table.length) flush()
      list.push(li[1])
      continue
    }
    if (list.length || table.length) flush()
    para.push(line)
  }
  flush()
  return out.join('\n')
}
