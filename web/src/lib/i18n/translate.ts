// Перевод готовой надписи. Правила, сервер и данные остаются общими: меняется
// только то, что видно на экране.
//
// Словарь: русская надпись → английская. `{}` в ключе — вставка, в переводе
// она называется по номеру: `{0}`; с числом — `{0|round|rounds}`.

const CYR = /[А-Яа-яЁё]/
const WORD = /[А-Яа-яЁё]+/g
/** Границы частей составной строки, от крупных к мелким. */
const SPLITS = [/(\n+)/, /( · )/, /((?<=[.!?…]) )/, /( — |; )/, /(: )/, /( \(|\)|«|»|[“”]|(?<!\[)\[(?!\[)|(?<!\])\](?!\]))/, /(, )/, /( = )/, /((?:^| )[+−]? ?\d+ )/, /( ?[+/→] ?)/]
const CACHE = 5000
/** Короче этого — единица измерения («{} футов»): вставка в ней — одно значение, не перечень. */
const UNIT = 8
/** Сколько слов бывает в имени. */
const NAME = 4

interface Pattern {
  re: RegExp
  out: string
  weight: number
}

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
const upper = (s: string) => s.charAt(0).toUpperCase() + s.slice(1)
const lower = (s: string) => s.charAt(0).toLowerCase() + s.slice(1)

export interface Translate {
  (text: string): string
  /** Написанное человеком: только готовая фраза целиком, без разбора на части. */
  phrase(text: string): string
  /** Имена людей и героев: «Лира» — не музыкальный инструмент. */
  keep(names: string[]): void
}

export function translator(dict: Record<string, string | null>, missed?: (text: string) => void): Translate {
  const exact = new Map<string, string>()
  // Шаблон ищется по самому длинному слову его постоянной части.
  const byWord = new Map<string, Pattern[]>()
  for (const [ru, en] of Object.entries(dict)) {
    if (en === null) continue
    if (!ru.includes('{}')) {
      exact.set(ru, en)
      continue
    }
    const parts = ru.split('{}')
    const words = parts.join(' ').match(WORD)
    if (!words) continue
    const key = words.reduce((a, b) => (b.length > a.length ? b : a)).toLowerCase()
    const weight = parts.join('').length
    // Счётное место (`{0|день|дней}`) — только число.
    const hole = (n: number) => (en.includes(`{${n}|`) ? '([\\d.,–-]+)' : weight < UNIT ? '([^,;:]*?)' : '([\\s\\S]*?)')
    const re = parts.map((p, n) => (n ? hole(n - 1) : '') + escape(p)).join('')
    const pattern = { re: new RegExp(`^${re}$`), out: en, weight }
    byWord.set(key, [...(byWord.get(key) ?? []), pattern])
  }

  const fill = (out: string, args: string[]) =>
    out.replace(/\{(\d+)(?:\|([^|}]*)\|([^}]*))?\}/g, (_, i: string, one?: string, many?: string) => {
      const arg = args[+i] ?? ''
      return one === undefined ? line(arg) : `${arg} ${Math.abs(parseFloat(arg)) === 1 ? one : many}`
    })

  /** Перевод целиком или `null`. */
  function whole(text: string): string | null {
    if (kept.has(text)) return text
    const found = exact.get(text)
    if (found !== undefined) return found
    const first = text.charAt(0)
    if (first !== first.toLowerCase()) {
      const small = exact.get(lower(text))
      if (small !== undefined) return upper(small)
    } else if (first !== first.toUpperCase()) {
      const big = exact.get(upper(text))
      if (big !== undefined) return big
    }
    let best: Pattern | null = null
    let args: string[] = []
    for (const word of new Set(text.toLowerCase().match(WORD) ?? [])) {
      for (const p of byWord.get(word) ?? []) {
        if (best && best.weight >= p.weight) continue
        const m = p.re.exec(text)
        if (m) [best, args] = [p, m.slice(1)]
      }
    }
    if (best) return fill(best.out, args)
    // «Гоблин-воин 2», «Копьё ×3» — название и номер или количество; «2 сцены».
    const numbered = /^(.*\S)( ×?\d+)$/.exec(text)
    const name = numbered && whole(numbered[1]!)
    if (name) return name + numbered[2]
    const counted = /^(\d[\d.,]* )(\D+)$/.exec(text)
    const what = counted && whole(counted[2]!)
    if (what) return counted[1] + what
    return subject(text)
  }

  /** «Лира вскрывает замок»: имя и строка стола о том, что оно делает. */
  function subject(text: string): string | null {
    for (let i = text.indexOf(' '), n = 0; i > 0 && n < NAME; i = text.indexOf(' ', i + 1), n++) {
      const rest = text.slice(i + 1)
      if (!/^[а-яё]/.test(rest)) continue
      const who = whole(text.slice(0, i))
      const does = who && whole(rest)
      if (does) return `${who} ${does}`
    }
    return null
  }

  /** Знак в конце надписи («Бросок:») к словарю не относится. */
  function piece(text: string): string | null {
    const found = whole(text)
    if (found !== null) return found
    const tail = /[:.,!?…]+$/.exec(text)?.[0]
    const base = tail && whole(text.slice(0, -tail.length))
    return base ? base + tail : null
  }

  /** То же, пробелы по краям остаются. */
  function edged(text: string): string | null {
    const core = text.trim()
    const found = core && piece(core)
    return found ? text.replace(core, () => found) : null
  }

  function split(text: string, level: number): string {
    if (!CYR.test(text)) return text
    const found = edged(text)
    if (found !== null) return found
    // Кусок строки с разметкой начинается со знака: «— Выберите вид», «· 3 дня».
    const lead = /^\s*[·—–•,;:]\s+/.exec(text)?.[0]
    if (lead) return lead + split(text.slice(lead.length), level)
    for (let i = level; i < SPLITS.length; i++) {
      const parts = text.split(SPLITS[i]!)
      if (parts.length < 2) continue
      let out = ''
      for (let n = 0; n < parts.length; n++) {
        if (n % 2) {
          out += parts[n]
          continue
        }
        // Знак может быть и внутри готовой надписи: «Тайлы: Калибровка сетки: рамка».
        let end = parts.length - (parts.length % 2 ? 1 : 2)
        let ready: string | undefined
        for (; end > n && !ready; end -= 2) ready = exact.get(parts.slice(n, end + 1).join(''))
        if (!ready) out += split(parts[n]!, i)
        else {
          out += ready
          n = end + 2
        }
      }
      return out
    }
    missed?.(text.trim())
    return text
  }

  const cache = new Map<string, string>()
  let kept = new Set<string>()
  function line(text: string): string {
    if (!CYR.test(text)) return text
    const known = cache.get(text)
    if (known !== undefined) return known
    const out = split(text, 0)
    if (cache.size >= CACHE) cache.clear()
    cache.set(text, out)
    return out
  }
  return Object.assign(line, {
    phrase: (text: string) => exact.get(text.trim()) ?? text,
    keep(names: string[]) {
      if (names.length === kept.size && names.every((n) => kept.has(n))) return
      kept = new Set(names)
      cache.clear()
    },
  })
}
