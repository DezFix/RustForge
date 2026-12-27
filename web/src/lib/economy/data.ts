// Данные D&D на токенах, объектах и в снимке стола. Ядро присылает их как
// JSON системы на одном уровне с полями ядра; формат задаёт система D&D.
import type { Character } from '../hero/character'
import type { Scene } from '../protocol/Scene'
import type { SceneObject } from '../protocol/SceneObject'
import type { TableView } from '../protocol/TableView'
import type { Token } from '../protocol/Token'
import type { Chest } from '../protocol/dnd5e/Chest'
import type { HouseRules } from '../protocol/dnd5e/HouseRules'
import type { Lock } from '../protocol/dnd5e/Lock'
import type { Stash } from '../protocol/dnd5e/Stash'
import type { Wall } from '../protocol/Wall'
import type { Recipe } from '../protocol/dnd5e/Recipe'
import type { Shop } from '../protocol/dnd5e/Shop'
import type { Summon } from '../protocol/dnd5e/Summon'
import { itemArticleId } from '../wiki/art'

/** Магазин на токене. */
export function shopOf(token: Token | null | undefined): Shop | undefined {
  return (token as { shop?: Shop | null } | null | undefined)?.shop ?? undefined
}

/** За сколько лавка выкупает предмет; `undefined` — не выкупает. */
export function payoutFor(shop: Shop | undefined, item: string): number | undefined {
  return shop?.offers.find((o) => o.stock.article === itemArticleId(item))?.payout ?? undefined
}

/** Кто и чем призвал существо на токене. */
export function summonOf(token: Token | null | undefined): Summon | undefined {
  return (token as { summon?: Summon | null } | null | undefined)?.summon ?? undefined
}

/** Сундук на объекте сцены. */
export function chestOf(object: SceneObject | null | undefined): Chest | undefined {
  return (object as { chest?: Chest | null } | null | undefined)?.chest ?? undefined
}

/** Рецепты и экономика из снимка стола. */
/** Домашнее правило мира: уровень повышается только после долгого отдыха. */
export function levelAfterRestOf(table: TableView): boolean {
  return (table as TableView & { levelAfterRest?: boolean }).levelAfterRest ?? false
}

/** Домашнее правило мира: заклинания вместо атаки по возможности. */
export function spellOpportunityOf(table: TableView): boolean {
  return (table as TableView & { spellOpportunity?: boolean }).spellOpportunity ?? false
}

/** Общая сумка группы и домашние правила мира из снимка стола. */
export function stashOf(table: TableView): Stash {
  return (table as TableView & { stash?: Stash }).stash ?? { items: [], coins: { gp: 0, sp: 0, cp: 0 } }
}
export function houseRulesOf(table: TableView): HouseRules {
  return (table as TableView & { houseRules?: HouseRules }).houseRules ?? { pickBreaks: false, failSprings: false, singleClass: false }
}

/** Кто из героев стоит ближе всего к точке карты: он и берётся за сундук или дверь. */
export function nearest(table: { tokens: Token[]; scene?: Scene | null }, heroes: Character[], x: number, y: number): Character | undefined {
  const g = table.scene?.grid
  if (!g) return undefined
  const away = (c: Character) => Math.min(...table.tokens.filter((t) => t.character === c.id).map((t) => {
    const half = (t.size || 1) / 2
    return Math.hypot(g.offsetX + (t.col + half) * g.size - x, g.offsetY + (t.row + half) * g.size - y)
  }))
  const best = heroes.map((c) => ({ c, d: away(c) })).sort((a, b) => a.d - b.d)[0]
  return best && Number.isFinite(best.d) ? best.c : undefined
}

/** Замок двери: у мастера — целиком, у игрока — только найденная ловушка. */
export function lockOf(wall: Wall | null | undefined): Lock | undefined {
  const data = wall as { lock?: Lock; known?: Lock } | null | undefined
  return data?.lock ?? data?.known ?? undefined
}

export function economyOf(table: TableView): { recipes: Recipe[]; economyActive: boolean } {
  const data = table as TableView & { recipes?: Recipe[]; economyActive?: boolean }
  return { recipes: data.recipes ?? [], economyActive: data.economyActive ?? false }
}
