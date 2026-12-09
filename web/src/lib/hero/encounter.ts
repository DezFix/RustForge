// Конструктор встречи D&D: бюджет опыта SRD 5.2 («Combat Encounters»).
// Бюджет — сумма по персонажам из таблицы уровня; опыт существ — по ПО.
import { srd } from './srd'

export const DIFFICULTIES = ['Низкая', 'Средняя', 'Высокая'] as const

/** Бюджет партии: [низкая, средняя, высокая]. */
export function partyBudget(levels: number[]): [number, number, number] {
  const out: [number, number, number] = [0, 0, 0]
  for (const level of levels) {
    const row = srd.meta.xpBudget[Math.min(20, Math.max(1, level)) - 1]
    if (row) for (let k = 0; k < 3; k++) out[k] += row[k]
  }
  return out
}

/** Опыт существа по показателю опасности. */
export const crXp = (cr: string) => srd.meta.crXp[cr] ?? 0

/** ПО числом («1/2» → 0.5). */
export function crValue(cr: string): number {
  const [a, b] = cr.split('/').map(Number)
  return b ? a / b : a || 0
}

/** ПО из подзаголовка статьи бестиария («Бестиарий · ПО 1/2 · гуманоид»). */
export function crOf(subtitle: string): string | null {
  return /ПО\s+([0-9/]+)/.exec(subtitle)?.[1] ?? null
}

/** Какая сложность у группы с опытом `xp`: −1 — пусто, 3 — больше высокой. */
export function difficulty(xp: number, budget: [number, number, number]): number {
  if (xp <= 0) return -1
  const i = budget.findIndex((b) => xp <= b)
  return i < 0 ? 3 : i
}
