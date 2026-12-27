// Набор «Особые стрелы»: в SRD их нет, поэтому это предметы и рецепты мира.
// Мастер добавляет их одной кнопкой и дальше правит как любые свои.
import { newItemTemplate } from '../hero/items'
import type { ItemTemplate } from '../protocol/dnd5e/ItemTemplate'
import type { TableLink, TableState } from '../table/state.svelte'
import type { ItemDraft } from '../wiki/item'

const PARTS: [id: string, name: string, cost: string, text: string][] = [
  ['shaft', 'Древко стрелы', '2 мм', 'Ровный сухой прут, заготовка для стрелы.'],
  ['point', 'Наконечник стрелы', '3 мм', 'Кованый стальной наконечник.'],
  ['feather', 'Оперение стрелы', '1 мм', 'Три подрезанных пера и нить.'],
  ['oil', 'Зажигательная пропитка', '5 зм', 'Густое масло для наконечников: вспыхивает от удара.'],
  ['frost', 'Морозная пыль', '5 зм', 'Иней, который не тает; им натирают наконечник.'],
  ['venom', 'Яд для наконечников', '5 зм', 'Вязкий яд, держится на стали.'],
  ['silver', 'Посеребрение', '5 зм', 'Тонкий слой серебра на десяток наконечников.'],
  ['whistle', 'Костяной свисток', '1 см', 'Просверленная косточка: стрела с ней громко свистит.'],
]

const ARROWS: [id: string, name: string, part: string, text: string, use: Partial<ItemTemplate>][] = [
  ['fire', 'Огненная стрела', 'oil', 'При попадании наносит ещё 1к6 урона огнём и сгорает.', { extra: { damage: '1d6', damageType: 'огонь' } }],
  ['ice', 'Ледяная стрела', 'frost', 'При попадании наносит ещё 1к6 урона холодом и рассыпается.', { extra: { damage: '1d6', damageType: 'холод' } }],
  ['poison', 'Ядовитая стрела', 'venom', 'При попадании наносит ещё 1к6 урона ядом; яда хватает на один раз.', { extra: { damage: '1d6', damageType: 'яд' } }],
  ['silver', 'Серебряная стрела', 'silver', 'Урон обычной стрелы. Серебро важно там, где это сказано в описании существа.', {}],
  ['signal', 'Сигнальная стрела', 'whistle', 'Никого не ранит: в полёте свистит, слышно за 600 футов.', { signal: true }],
]

const partId = (id: string) => `world/arrow-part-${id}`
const arrowId = (id: string) => `world/arrow-${id}`

/** Чего из набора в мире ещё нет. */
export function missingArrows(table: TableState) {
  const have = new Set((table.wikiCatalog ?? []).map((a) => a.id))
  const made = new Set(table.recipes.map((r) => r.draft.output))
  return {
    parts: PARTS.filter(([id]) => !have.has(partId(id))),
    arrows: ARROWS.filter(([id]) => !have.has(arrowId(id))),
    recipes: ARROWS.filter(([id]) => !made.has(arrowId(id))),
  }
}

export function addArrows(table: TableState, link: TableLink) {
  const { parts, arrows, recipes } = missingArrows(table)
  const article = (id: string, title: string, body: string, item: ItemTemplate) => {
    const draft: ItemDraft = { section: 'homebrew', title, summary: body, body, visible: true, pages: [], item }
    link.send({ type: 'wikiSave', id, draft })
  }
  const base = () => ({ ...newItemTemplate(), rarity: 'обычный' })
  for (const [id, name, cost, text] of parts) article(partId(id), name, text, { ...base(), kind: 'Материал', cost })
  for (const [id, name, , text, use] of arrows) {
    article(arrowId(id), name, text, { ...base(), kind: 'Боеприпасы', cost: id === 'signal' ? '2 см' : '1 зм', ammo: 'arrows', ...use })
  }
  for (const [id, name, part] of recipes) {
    link.send({ type: 'economy', action: { kind: 'saveRecipe', id: null, draft: {
      name, tool: 'item/woodcarvers-tools', output: arrowId(id), quantity: 10, minutes: 240, materialCost: 0, dc: 10, ability: 'dex',
      materials: [...['shaft', 'point', 'feather'].map((p) => ({ article: partId(p), quantity: 10 })), { article: partId(part), quantity: 1 }],
    } } })
  }
}
