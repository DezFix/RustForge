// Набор кубиков кнопками: формулу для сервера собирает приложение, человек
// видит и нажимает кости. Общий для лотка кубов и шага «Бросок» в макросе.

export const DICE = [4, 6, 8, 10, 12, 20, 100]
export const MAX_POOL = 20
export const MAX_MOD = 30

export interface DicePool {
  /** Сколько кубиков каждой грани. */
  dice: Record<number, number>
  mod: number
  /** Преимущество и помеха — только у одиночного к20. */
  edge: 'none' | 'adv' | 'dis'
}

export const emptyPool = (): DicePool => ({ dice: {}, mod: 0, edge: 'none' })
export const poolSize = (p: DicePool) => DICE.reduce((n, d) => n + (p.dice[d] ?? 0), 0)
export const canEdge = (p: DicePool) => p.dice[20] === 1

/** Что уйдёт на сервер: «2d6+1d20+3», у d20 с преимуществом — «2d20kh1». */
export function formulaOf(p: DicePool): string {
  const parts = DICE.filter((d) => p.dice[d]).map((d) =>
    d === 20 && canEdge(p) && p.edge !== 'none' ? `2d20${p.edge === 'adv' ? 'kh1' : 'kl1'}` : `${p.dice[d]}d${d}`,
  )
  if (!parts.length) return ''
  return parts.join('+') + (p.mod ? (p.mod > 0 ? `+${p.mod}` : `${p.mod}`) : '')
}

/** То же словами для игрока: «2к6 + к20 (преим.) + 3». */
export function summaryOf(p: DicePool): string {
  const parts = DICE.filter((d) => p.dice[d]).map((d) => {
    const n = p.dice[d] ?? 0
    const name = `${n > 1 ? n : ''}к${d}`
    return d === 20 && canEdge(p) && p.edge !== 'none' ? `${name} (${p.edge === 'adv' ? 'преим.' : 'помеха'})` : name
  })
  const sum = parts.join(' + ')
  return p.mod ? `${sum} ${p.mod > 0 ? '+' : '−'} ${Math.abs(p.mod)}`.trim() : sum
}

/** Набор из сохранённой формулы; `null` — кнопками такую не собрать. */
export function poolOf(formula: string): DicePool | null {
  const p = emptyPool()
  const text = formula.toLowerCase().replaceAll(/\s/g, '').replaceAll(/[кд]/g, 'd')
  if (!text) return p
  const terms = text.match(/[+-]?[^+-]+/g) ?? []
  if (terms.join('') !== text) return null
  for (const term of terms) {
    const minus = term.startsWith('-')
    const body = term.replace(/^[+-]/, '')
    if (/^\d+$/.test(body)) {
      p.mod += minus ? -Number(body) : Number(body)
      continue
    }
    const m = /^(\d*)d(\d+)(k[hl]?1?)?$/.exec(body)
    if (!m || minus) return null
    const [count, sides] = [Number(m[1] || 1), Number(m[2])]
    if (!DICE.includes(sides) || !count) return null
    if (m[3]) {
      if (sides !== 20 || count !== 2 || p.dice[20]) return null
      p.dice[20] = 1
      p.edge = m[3].startsWith('kl') ? 'dis' : 'adv'
    } else {
      if (sides === 20 && p.edge !== 'none') return null
      p.dice[sides] = (p.dice[sides] ?? 0) + count
    }
  }
  return poolSize(p) <= MAX_POOL && Math.abs(p.mod) <= MAX_MOD ? p : null
}
