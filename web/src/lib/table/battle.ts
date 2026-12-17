import type { Character } from '../hero/character'
import type { Token } from '../protocol/Token'
import type { TurnResource } from '../protocol/TurnResource'
import { findSpecies, findSpell } from '../hero/srd'
import { TOKEN_STATES, conditionInfo } from './conditions'

export const automatedAreas = new Set([
  'fireball', 'burning-hands', 'cone-of-cold', 'lightning-bolt', 'shatter', 'web', 'darkness', 'fog-cloud', 'silence', 'spike-growth', 'minor-illusion', 'silent-image', 'major-image',
  'acid-splash', 'circle-of-death', 'freezing-sphere', 'vitriolic-sphere', 'sunburst', 'ice-storm', 'flame-strike',
  'thunderwave', 'sunbeam', 'call-lightning', 'cloudkill', 'moonbeam', 'insect-plague', 'incendiary-cloud', 'spirit-guardians',
  'sleet-storm', 'stinking-cloud', 'black-tentacles', 'entangle', 'color-spray', 'fear', 'hypnotic-pattern', 'faerie-fire',
])

export function lifeStatus(t: Token) {
  if (t.health === 'Мёртв' || t.health === 'Стабилен' || t.health === 'Без сознания') return t.health
  const main = barValue(t)
  if (main && main.current === 0) return t.character ? 'Без сознания' : 'Мёртв'
  return null
}

export function knownSpells(hero: Character) {
  const s = hero.sheet
  const lineage = findSpecies(s.species)?.lineages.find((l) => l.id === s.lineage)
  return new Set([...s.cantrips, ...s.spells, ...s.backgroundFeat.spells, ...s.feats.flatMap((f) => f.spells), ...(lineage?.cantrips ?? [])])
}

/** Служебная отметка сервера «зона уже действовала в этом ходу». */
export const ZONE_MARK = 'zone-mark'

/** Эффекты, которые видны людям: без служебных отметок. */
export function shownEffects(token: Token) {
  return (token.effects ?? []).filter((e) => e.condition !== ZONE_MARK)
}

export function tokenConditions(token: Token) {
  return [...new Set([...token.conditions, ...shownEffects(token).map((effect) => effect.condition)])]
}

/** Приказы одноимённого заклинания и отметка, что цель его исполняет. */
const orders: Record<string, string> = {
  'command:approach': 'Приказ: подойди', 'command:drop': 'Приказ: брось', 'command:flee': 'Приказ: беги',
  'command:grovel': 'Приказ: падай', 'command:halt': 'Приказ: стой', commanded: 'Исполняет приказ',
}

/** Эффекты заклинаний, которые мастер может наложить сам. */
const grantable = ['bless', 'bane', 'shield-of-faith', 'haste', 'slow', 'longstrider', 'barkskin', 'stoneskin', 'blur', 'darkvision', 'see-invisibility', 'protection-from-poison', 'divine-favor']

const battleEffects: Record<string, string> = { shield: 'Щит (+5 к КЗ)', 'half-cover': 'Укрытие наполовину (+2 к КЗ и спасброскам Ловкости)', 'three-quarters-cover': 'Укрытие на три четверти (+5 к КЗ и спасброскам Ловкости)' }

export function effectName(id: string) {
  if (id.startsWith('image:')) return 'Образ'
  if (id.startsWith('polymorph:')) return 'Превращение'
  return battleEffects[id] ?? orders[id] ?? conditionInfo(id)?.name ?? findSpell(id)?.name ?? findSpell(id.split(':')[0])?.name ?? id
}

export function remainingTime(until: number, round = 1) {
  if (until === 4294967295) return 'до успешного спасброска'
  const n = Math.max(0, until - round)
  const hours = Math.floor(n / 600), minutes = Math.floor(n % 600 / 10)
  return [hours && hours + ' ч', minutes && minutes + ' мин', n % 10 && (n % 10) * 6 + ' с'].filter(Boolean).join(' ') || '0 с'
}

/** Что мастер накладывает на несколько раундов. */
export const timedEffects = [...new Set([...Object.keys(battleEffects), ...TOKEN_STATES.map((c) => c.id), ...grantable])]

/** Значение ресурса полосы `index` (0 — первая); `null`, если полосы нет или ресурс скрыт. */
export function barValue(t: Token, index = 0) {
  const id = t.bars[index]
  const v = id ? t.resources[id] : undefined
  return v && v.max > 0 ? v : null
}

/** Что осталось в ходу: «действие, бонусное действие, 25 фт». */
export function turnLeft(list: TurnResource[]) {
  return list
    .filter((r) => r.left > 0)
    .map((r) => (r.unit ? `${r.left} ${r.unit}` : r.max > 1 ? `${r.label} ×${r.left}` : r.label))
    .join(', ')
}

/** Перевести игроков на сцену; если идёт бой на другой — спросить, завершить его или оставить. */
export async function movePlayers(table: { combat: { sceneId: string } | null; library: { scenes: { id: string; name: string }[] } | null }, link: { send: (m: never) => void }, sceneId: string) {
  const c = table.combat
  if (c && c.sceneId !== sceneId) {
    const { askChoice } = await import('../ui/ask.svelte')
    const name = table.library?.scenes.find((s) => s.id === c.sceneId)?.name ?? 'прежней сцене'
    const answer = await askChoice(`На сцене «${name}» идёт бой. Завершить его при переходе или оставить (вернуться к нему позже)?`, 'Завершить бой и перевести', 'Оставить бой и перевести')
    if (!answer) return
    if (answer === 1) link.send({ type: 'endCombat' } as never)
  }
  link.send({ type: 'setActiveScene', sceneId } as never)
}
