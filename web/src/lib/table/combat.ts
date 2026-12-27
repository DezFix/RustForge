// Действия боя D&D 2024, общие для окна «Действия», карточки токена и карты:
// истощение по уровням, засада, захват, подготовленное действие. Всё это
// система держит в своих данных на токене, сервер шлёт лишнее только мастеру.
import type { LegendaryAct } from '../protocol/dnd5e/LegendaryAct'
import type { ReadyWhat } from '../protocol/dnd5e/ReadyWhat'
import type { ReadyWhen } from '../protocol/dnd5e/ReadyWhen'
import type { Token } from '../protocol/Token'
import { confirmAction } from '../ui/ask.svelte'
import type { TableLink, TableState } from './state.svelte'

interface Marks {
  exhaustion?: number
  /** Итог Скрытности: приходит только мастеру. */
  stealth?: number
  grappler?: string
  hold?: { dc: number }
  ready?: { label: string; what: ReadyWhat; when: ReadyWhen }
  /** Потраченные умения существа: приходит тому, кто им управляет. */
  spent?: Record<string, number>
  /** Легендарные действия и логово: приходит только мастеру. */
  legendary?: { pending?: { name: string; strikes: string[] } }
  lair?: boolean
}
const marks = (t: Token) => t as Token & Marks

/** Меняется вместе со счётчиками умений: повод спросить остаток заново. */
export const spentMark = (t: Token) => JSON.stringify([marks(t).spent, marks(t).legendary, marks(t).lair])

/** Легендарное действие с карточки: сразу или после выбора цели, клетки, области. */
export function legendary(table: TableState, link: TableLink, token: string, act: LegendaryAct, attack?: string) {
  const action = { kind: 'legendary', token, name: act.name, ...(attack && { attack }) } as const
  const run = (at: object) => ({ type: 'battle', action: { ...action, ...at } })
  stopPicking(table)
  if (act.aim === 'now') link.send({ type: 'battle', action })
  else if (act.aim === 'target') table.attackPick = { source: token, run: run({ target: '$target' }) }
  else if (act.aim === 'cell') table.summonPick = { hero: '', label: act.name, choices: [], choice: '', hint: `${act.brief}: щёлкните по видимой свободной клетке.`, run: run({ cell: '$cell' }) }
  else if (act.area) table.areaTemplate = { area: act.area, label: act.name, ability: { source: token, name: act.name, legendary: true } }
}

/** Начатое легендарное действие: осталось подвигаться и, может быть, ударить. */
export const legendaryPending = (t: Token) => marks(t).legendary?.pending

/** Снять незаконченный выбор на карте. */
export function stopPicking(table: TableState) {
  table.areaTemplate = table.placedArea = table.summonPick = table.attackPick = null
}

export const EXHAUSTION = 'exhaustion'
export const exhaustionOf = (t: Token) => (t.conditions.includes(EXHAUSTION) ? marks(t).exhaustion ?? 1 : 0)
export const exhaustionText = (n: number) => (n >= 6 ? 'смерть' : n ? `−${n * 2} к броскам к20 · −${n * 5} фт скорости` : 'нет')

/** Поставить уровень; перед шестым — смертью — мастера спрашивают один раз. */
export async function setExhaustion(link: TableLink, t: Token, level: number) {
  if (level < 0 || level > 6 || level === exhaustionOf(t)) return
  if (level === 6 && !(await confirmAction(`Шестой уровень истощения — смерть. ${t.name} умрёт сразу.`, 'Шестой уровень'))) return
  link.send({ type: 'battle', action: { kind: 'exhaustion', token: t.id, level } })
}

/** Прячется «Засадой», а не заклинанием. */
export const hiding = (t: Token) => !!t.effects?.some((e) => e.condition === 'invisible' && e.spell === 'hide')

/** Итог Скрытности: мастеру — с токена, владельцу — из его листа. */
export function stealthOf(table: TableState, t: Token): number | undefined {
  if (!hiding(t)) return undefined
  return marks(t).stealth ?? (table.canMove(t) ? table.character(t.character)?.sheet.resourcesSpent.stealth : undefined)
}

/** Кто держит схваченного и СЛ, чтобы вырваться. */
export function grappledBy(table: TableState, t: Token) {
  if (!t.conditions.includes('grappled') && !t.effects?.some((e) => e.condition === 'grappled')) return undefined
  const m = marks(t)
  const holder = table.tokens.find((x) => x.id === m.grappler)?.name
  return { holder, text: `Атлетика или Акробатика${m.hold ? ` против СЛ ${m.hold.dc}` : ''}${holder ? ` · держит ${holder}` : ''}` }
}

export const heldBy = (table: TableState, holder: string) =>
  table.tokens.filter((t) => t.conditions.includes('grappled') && marks(t).grappler === holder)

export const WHEN: Record<ReadyWhen['kind'], string> = {
  reach: 'войдёт в досягаемость',
  appear: 'покажется',
  ally: 'атакует союзника',
  cast: 'начнёт колдовать',
  other: 'другое — решу сам',
}

/** Подготовленное действие токена: что и когда. */
export function readyOf(t: Token) {
  const plan = marks(t).ready
  return plan && { ...plan, text: plan.when.kind === 'other' ? `«${plan.when.text}»` : `когда враг ${WHEN[plan.when.kind]}` }
}

/** «Сработало»: движение — сразу, остальное — по отмеченной цели или щелчком. */
export function fireReady(table: TableState, link: TableLink, t: Token, target?: string) {
  const action = { kind: 'fire', token: t.id } as const
  if (marks(t).ready?.what.kind === 'move') return link.send({ type: 'battle', action })
  if (target) return link.send({ type: 'battle', action: { ...action, target } })
  table.areaTemplate = table.placedArea = table.summonPick = null
  table.attackPick = { source: t.id, run: { type: 'battle', action: { ...action, target: '$target' } } }
}
