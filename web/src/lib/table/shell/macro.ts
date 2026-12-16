// Макрос хотбара: шаги по порядку одним намерением. Права, ресурсы и броски
// проверяет сервер; здесь — только сборка намерений и подсказка «Проверить».
import type { ClientMsg } from '../../protocol/ClientMsg'
import type { Intent } from '../../intent'
import type { Token } from '../../protocol/Token'
import type { NpcSheet } from '../../protocol/dnd5e/NpcSheet'
import { parseRollCommand } from '../audience'
import type { HotSlot, Play } from './play.svelte'

export type MacroStep =
  | { kind: 'action'; id: string; name: string }
  | { kind: 'attack'; id: string; name: string }
  | { kind: 'roll'; text: string }
  | { kind: 'say'; text: string }

export type MacroSlot = Extract<HotSlot, { kind: 'macro' }>

export const MAX_STEPS = 10

export interface Choice { id: string; name: string }

/** Кто выполняет макрос: герой ячейки или токен, выделенный мастером. */
export function actorOf(play: Play, hero: string): { hero: string | null; token?: Token } {
  if (hero) return { hero, token: play.tokenOf(hero) }
  const sel = play.ui.selected
  const token = sel?.kind === 'token' ? play.table.tokens.find((t) => t.id === sel.id) : undefined
  return { hero: token?.character ?? null, token }
}

/** Из чего собирать шаги «Действие» и «Атака». */
export function choices(play: Play, hero: string): { actions: Choice[]; attacks: Choice[] } {
  const who = actorOf(play, hero)
  if (who.hero) {
    const acts = play.acts(who.hero).filter((a) => play.direct(who.hero!, a))
    const pair = (a: { id: string; name: string }) => ({ id: a.id, name: a.name })
    // «Рывок», «Отход» и «Растолкать» лежат рядом с атаками, но ударами не являются.
    const strike = (a: { id: string; group: string; aim: string }) => a.group === 'attack' && a.aim === 'token' && !a.id.startsWith('wake:')
    return { actions: acts.filter((a) => !strike(a)).map(pair), attacks: acts.filter(strike).map(pair) }
  }
  const { table } = play
  const npc = (table.templates.find((t) => t.id === who.token?.template)?.npc?.data as Partial<NpcSheet> | undefined)?.attacks ?? []
  const own = who.token?.stat ? table.wikiCache[`monster/${who.token.stat}`]?.use.token?.attacks ?? [] : []
  const names = new Set([...npc.map((a) => a.name), ...own.filter((a) => !a.area && (a.auto || (a.bonus !== null && a.damage))).map((a) => a.name)])
  return { actions: [], attacks: [...names].map((name) => ({ id: name, name })) }
}

/** Намерение шага или причина, почему его не выполнить. */
export function stepIntent(play: Play, hero: string, s: MacroStep): { msg: Intent } | { error: string } {
  if (s.kind === 'say') return s.text.trim() ? { msg: { type: 'say', text: s.text.trim(), audience: { kind: 'public' } } } : { error: 'Пустое сообщение.' }
  if (s.kind === 'roll') {
    const roll = parseRollCommand(`/r ${s.text}`)
    if (!roll || !/^[\d\sdдkкhl+-]+$/i.test(roll.formula) || !/\d/.test(roll.formula)) return { error: 'Нужна формула: «1d6+3 # огонь».' }
    return { msg: { type: 'roll', formula: roll.formula, label: roll.label, audience: { kind: 'public' } } }
  }
  if (!s.id) return { error: s.kind === 'attack' ? 'Выберите атаку.' : 'Выберите действие.' }
  const who = actorOf(play, hero)
  if (who.hero) return play.intent(who.hero, s.id, s.name)
  if (!who.token) return { error: 'Выделите токен, который действует.' }
  if (s.kind === 'action') return { error: `«${s.name}» — действие героя, а выделено существо.` }
  if (!choices(play, hero).attacks.some((a) => a.id === s.id)) return { error: `У токена «${who.token.name}» нет атаки «${s.name}».` }
  const target = play.target(who.token)
  if (!target) return { error: 'Отметьте цель: значок прицела у токена или клавиша Y.' }
  return { msg: { type: 'battle', action: { kind: 'attack', source: who.token.id, target: target.id, attack: { kind: 'monster', id: s.id } } } }
}

/** Запустить макрос: сервер идёт по шагам и останавливается на первом отказе. */
export function runMacro(play: Play, slot: MacroSlot) {
  const steps: ClientMsg[] = []
  for (const [i, s] of slot.steps.entries()) {
    const r = stepIntent(play, slot.hero, s)
    // Ещё ничего не потрачено: сказать сразу, не начиная.
    if ('error' in r) return play.table.flash(`«${slot.name}», шаг ${i + 1}: ${r.error}`)
    steps.push(r.msg as ClientMsg)
  }
  play.link.send({ type: 'macro', name: slot.name, steps })
}
