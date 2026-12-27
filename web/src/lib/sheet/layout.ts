// Разметка листа от системы: чтение значений по путям, шаблоны подписей и
// подстановка значений в намерения. Смысл полей знает только система —
// здесь лишь механика (см. `crates/protocol/src/sheet.rs`).
import type { Snippet } from 'svelte'
import type { Area } from '../protocol/Area'
import type { SheetLayout } from '../protocol/SheetLayout'
import type { TableLink } from '../table/state.svelte'

/** Значения для подстановки: `row` — строка списка, остальное — `$имя`. */
export interface Scope {
  record: unknown
  row?: unknown
  lang: Record<string, string>
  vars?: Record<string, unknown>
  /** Списки выбора системы: для подписи `{путь|list:имя}`. */
  lists?: Record<string, { id: string; name: string }[]>
}

/** Значение по пути через точку (`derived.mods.0`). */
export function get(obj: unknown, path: string): unknown {
  if (!path) return obj
  let cur: unknown = obj
  for (const key of path.split('.')) {
    if (cur === null || cur === undefined || typeof cur !== 'object') return undefined
    cur = (cur as Record<string, unknown>)[key]
  }
  return cur
}

/** Копия `obj` с `value` по пути `path` (промежуточные объекты создаются). */
export function set<T>(obj: T, path: string, value: unknown): T {
  const keys = path.split('.')
  const copy = (o: unknown): Record<string, unknown> | unknown[] =>
    Array.isArray(o) ? [...o] : { ...((o as Record<string, unknown>) ?? {}) }
  const root = copy(obj) as Record<string, unknown>
  let cur: Record<string, unknown> = root
  keys.forEach((k, i) => {
    if (i === keys.length - 1) cur[k] = value
    else {
      cur[k] = copy(cur[k])
      cur = cur[k] as Record<string, unknown>
    }
  })
  return root as T
}

/** Значение по пути в области видимости: `row.…` — строка, иначе запись. */
function lookup(scope: Scope, path: string): unknown {
  if (path === 'row') return scope.row
  if (path.startsWith('row.')) return get(scope.row, path.slice(4))
  return get(scope.record, path)
}

/** Истинность для `when`: пустые списки, ноль, пустая строка и null ложны. */
export function truthy(v: unknown): boolean {
  if (Array.isArray(v)) return v.length > 0
  return !!v
}

/** Проверить условие `when`: `путь`, `!путь`, `путь=значение`, `путь!=значение`; части
 *  через `&` должны выполняться все. Пустое — истина. */
export function when(cond: string | undefined, scope: Scope): boolean {
  if (!cond) return true
  return cond.split('&').every((part) => {
    const ne = part.indexOf('!=')
    if (ne > 0) return String(lookup(scope, part.slice(0, ne).trim()) ?? '') !== part.slice(ne + 2).trim()
    const eq = part.indexOf('=')
    if (eq > 0) return String(lookup(scope, part.slice(0, eq).trim()) ?? '') === part.slice(eq + 1).trim()
    const not = part.startsWith('!')
    const v = truthy(lookup(scope, (not ? part.slice(1) : part).trim()))
    return not ? !v : v
  })
}

/** Перевод ключа системы (`SD6.might`) или сам текст. */
export function tr(text: string, lang: Record<string, string>): string {
  return lang[text] ?? text
}

function format(v: unknown, filter: string | undefined, scope: Scope): string {
  const lang = scope.lang
  if (filter?.startsWith('list:')) return scope.lists?.[filter.slice(5)]?.find((o) => o.id === v)?.name ?? String(v ?? '')
  if (v === null || v === undefined) return filter === 'signed' ? '+0' : ''
  if (filter === 'signed') {
    const n = Number(v)
    return Number.isFinite(n) ? (n >= 0 ? `+${n}` : `−${Math.abs(n)}`) : String(v)
  }
  if (filter?.startsWith('t:')) return lang[`${filter.slice(2)}${String(v)}`] ?? String(v)
  if (typeof v === 'number') return Number.isInteger(v) ? String(v) : String(Math.round(v * 10) / 10)
  if (typeof v === 'object') return ''
  return String(v)
}

/** Шаблон с подстановками `{путь}`, `{путь|signed}`, `{путь|t:префикс}`. */
export function render(template: string | undefined, scope: Scope): string {
  if (!template) return ''
  const text = tr(template, scope.lang)
  return text.replace(/\{([^{}|]+)(?:\|([^{}]+))?\}/g, (_, path: string, filter?: string) =>
    format(lookup(scope, path.trim()), filter?.trim(), scope))
}

/** Намерение по шаблону: строки `"$имя"`, `"$row.путь"`, `"$!row.путь"`
 *  заменяются значениями; ключ без значения убирается. */
export function fill(template: unknown, scope: Scope): unknown {
  const value = (s: string): unknown => {
    const not = s.startsWith('$!')
    const name = s.slice(not ? 2 : 1)
    let v: unknown
    if (name.startsWith('row.') || name === 'row') v = lookup(scope, name)
    else if (scope.vars && name in scope.vars) v = scope.vars[name]
    else v = lookup(scope, name)
    return not ? !truthy(v) : v
  }
  const walk = (t: unknown): unknown => {
    if (typeof t === 'string') return t.startsWith('$') ? value(t) : t
    if (Array.isArray(t)) return t.map(walk).filter((x) => x !== undefined && x !== null)
    if (t && typeof t === 'object') {
      const out: Record<string, unknown> = {}
      for (const [k, v] of Object.entries(t)) {
        const w = walk(v)
        if (w !== undefined && w !== null) out[k] = w
      }
      return out
    }
    return t
  }
  return walk(template)
}

/** Действие персонажа, как его понимает ядро: цель, область, причина отказа. */
export interface SheetAct {
  cost?: string
  slot?: string
  id: string
  name: string
  detail: string
  group: string
  aim: 'none' | 'token' | 'area' | 'cell'
  area?: Area
  /** Из чего выбирать для `aim: cell` (существа призыва). */
  choices: { id: string; name: string }[]
  unavailable?: string | null
  /** Ресурсы хода, которыми можно заплатить вместо `cost`. */
  orCost?: string[]
  /** Ресурс хода, который сначала открывает другая атака. */
  needs?: string
  ranged: boolean
  /** Подпись кнопки. */
  verb: string
  /** Сколько существ выбрать (конструктор магии D&D): на базовом круге
   *  `count`, за каждый круг выше — `perCircle`. */
  pick?: { count: number; perCircle: number; level: number }
  /** Варианты на выбор при сотворении («Ослеплённый» или «Оглохший»). */
  variants?: { id: string; name: string }[]
  /** Помогает цели: ложится на себя и союзников, а не на отмеченного врага. */
  helpful?: boolean
  /** Переключатель «на этот ход»: начало id эффекта на токене героя. */
  toggle?: string
  /** Счётчик: сколько единиц запаса можно вложить («Возложение рук»). */
  amount?: number
}

/** Включённый вариант переключателя: `''` — включён без вариантов, `null` — выключен. */
export function switchedOn(a: SheetAct, effects: string[]): string | null {
  if (!a.toggle) return null
  if (!a.choices.length) return effects.includes(a.toggle) ? '' : null
  // «Толчок и Подсечка» — два эффекта сразу.
  return a.choices.find((c) => c.id.split('+').every((x) => effects.includes(`${a.toggle}:${x}`)))?.id ?? null
}

const VERBS: Record<string, string> = { attack: 'Атаковать', spell: 'Сотворить', item: 'Использовать' }

/** Действие из данных системы: D&D (`aim`, `detail`, `group`) или
 *  «Простая к6» (`hint`, `targets`). */
export function toAct(raw: Record<string, unknown>): SheetAct {
  const aim = (raw.aim as SheetAct['aim'] | undefined) ?? (Number(raw.targets ?? 0) > 0 ? 'token' : 'none')
  const group = String(raw.group ?? '')
  return {
    id: String(raw.id),
    name: String(raw.name ?? raw.id),
    detail: String(raw.detail ?? raw.hint ?? ''),
    cost: String(raw.cost ?? ''),
    orCost: Array.isArray(raw.orCost) ? (raw.orCost as string[]) : [],
    needs: typeof raw.needs === 'string' ? raw.needs : undefined,
    group,
    aim,
    area: (raw.area as Area | null | undefined) ?? undefined,
    unavailable: (raw.unavailable as string | null | undefined) ?? null,
    ranged: !!raw.ranged,
    choices: Array.isArray(raw.choices) ? (raw.choices as { id: string; name: string }[]) : [],
    variants: Array.isArray(raw.variants) && raw.variants.length ? (raw.variants as { id: string; name: string }[]) : undefined,
    helpful: !!raw.helpful,
    toggle: typeof raw.toggle === 'string' ? raw.toggle : undefined,
    amount: Number(raw.amount ?? 0) || undefined,
    pick: raw.aim && Number(raw.targets ?? 0) > 0 ? { count: Number(raw.targets), perCircle: Number(raw.perCircle ?? 0), level: Number(raw.level ?? 0) } : undefined,
    verb: typeof raw.verb === 'string' ? raw.verb : raw.id === 'spell:misty-step' ? 'Переместиться' : aim === 'cell' ? 'Призвать' : aim === 'area' ? 'Наложить' : aim === 'token' && group !== 'spell' ? 'Атаковать' : VERBS[group] ?? 'Выполнить',
  }
}

/** Что нужно элементам листа помимо данных. */
export interface SheetCtx {
  link: TableLink
  actor: string
  readOnly: boolean
  isMaster: boolean
  heroes: { id: string; name: string }[]
  layout: SheetLayout
  /** Лист предмета для раскрытия строк. */
  item?: SheetLayout
  acts: SheetAct[]
  /** Эффекты на токене героя: по ним видно, что включено. */
  effects?: string[]
  onAct?: (a: SheetAct) => void
  /** Кнопки карточки предмета от стола (лавка открыта рядом — «Продать»). */
  itemActs?: (row: { id: string }) => { label: string; run: () => void }[]
  /** Второй раздел рядом с вещами (у D&D — «Ремесло»). */
  itemTab?: { label: string; body: Snippet }
}
