// Данные D&D на токенах, объектах и в снимке стола. Ядро присылает их как
// JSON системы на одном уровне с полями ядра; формат задаёт система D&D.
import type { SceneObject } from '../protocol/SceneObject'
import type { TableView } from '../protocol/TableView'
import type { Token } from '../protocol/Token'
import type { Chest } from '../protocol/dnd5e/Chest'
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

export function economyOf(table: TableView): { recipes: Recipe[]; economyActive: boolean } {
  const data = table as TableView & { recipes?: Recipe[]; economyActive?: boolean }
  return { recipes: data.recipes ?? [], economyActive: data.economyActive ?? false }
}
