import type { Character } from '../protocol/Character'
import type { Token } from '../protocol/Token'
import { findSpecies } from '../hero/srd'
import { conditionInfo } from './conditions'

export const automatedAreas = new Set(['fireball', 'burning-hands', 'cone-of-cold', 'lightning-bolt', 'shatter', 'web'])

export function lifeStatus(t: Token) {
  if (t.health === 'Мёртв' || t.health === 'Стабилен' || t.health === 'Без сознания') return t.health
  if (t.hp && t.hp.max > 0 && t.hp.current === 0) return t.character ? 'Без сознания' : 'Мёртв'
  return null
}

export function knownSpells(hero: Character) {
  const s = hero.sheet
  const lineage = findSpecies(s.species)?.lineages.find((l) => l.id === s.lineage)
  return new Set([...s.cantrips, ...s.spells, ...s.backgroundFeat.spells, ...s.feats.flatMap((f) => f.spells), ...(lineage?.cantrips ?? [])])
}

export function tokenConditions(token: Token) {
  return [...new Set([...token.conditions, ...(token.effects ?? []).map((effect) => effect.condition)])]
}

const battleEffects: Record<string, string> = { shield: 'Щит (+5 к КЗ)', 'half-cover': 'Укрытие наполовину (+2 к КЗ и спасброскам Ловкости)', 'three-quarters-cover': 'Укрытие на три четверти (+5 к КЗ и спасброскам Ловкости)' }

export function effectName(id: string) {
  return battleEffects[id] ?? conditionInfo(id)?.name ?? id
}

export const armorEffects = Object.keys(battleEffects)
