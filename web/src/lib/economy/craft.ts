// Чего не хватает герою, чтобы сделать вещь по рецепту: одно и то же в книге
// рецептов и в инвентаре. Окончательно решает сервер.
import type { Character } from '../hero/character'
import { findItem } from '../hero/srd'
import type { Recipe } from '../protocol/dnd5e/Recipe'
import { itemArticleId } from '../wiki/art'
import { copper } from './money'

/** Рабочий день: такую работу начинает мастер, она двигает календарь группы. */
export const WORKDAY = 480

export function countOf(hero: Character, article: string): number {
  return hero.sheet.inventory.reduce((sum, item) => sum + (itemArticleId(item.item) === article ? item.qty : 0), 0)
}

export function lacking(hero: Character, { draft: r }: Recipe, nameOf: (article: string) => string): string {
  const tool = findItem(r.tool.replace(/^item\//, ''))
  if (hero.draft) return 'Завершите создание героя.'
  if (!countOf(hero, r.tool)) return `Нужен инструмент «${nameOf(r.tool)}».`
  if (r.dc == null && tool && !hero.derived.toolProf.toLowerCase().includes(tool.name.toLowerCase())) return `Нужно владение инструментом «${tool.name}».`
  if (copper(hero.sheet.coins) < r.materialCost) return 'Недостаточно монет на материалы.'
  if (r.materials.some((m) => countOf(hero, m.article) < m.quantity)) return 'Недостаточно материалов.'
  return ''
}
