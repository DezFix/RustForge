import { findItem } from './srd'
import type { ItemTemplate } from '../protocol/dnd5e/ItemTemplate'
import type { TableLink, TableState } from '../table/state.svelte'

export function newItemTemplate(): ItemTemplate {
  return {
    kind: 'Чудесный предмет', rarity: 'необычный', attunement: false, maxCharges: 0,
    initialCharges: null, consumable: false, formula: null, effect: null, image: null,
    weightTenths: 0, cost: '', damage: null, armor: null,
  }
}

export async function uploadItemImage(file: File, link: TableLink, table: TableState) {
  const extensions: Record<string, string> = { 'image/png': 'png', 'image/jpeg': 'jpg', 'image/webp': 'webp' }
  const ext = extensions[file.type]
  if (!ext || file.size > 2 * 1024 * 1024) {
    table.flash('Выберите PNG, JPEG или WebP до 2 МБ.')
    return null
  }
  try {
    return await link.uploadImage(file, ext)
  } catch {
    table.flash('Не удалось загрузить картинку.')
    return null
  }
}

const equipmentSubjects = [
  [/священн.*символ|holy-symbol/, 'holy-symbol'],
  [/зель|эликсир|флакон|potion/, 'potion'],
  [/свит|книг|scroll|book|tome/, 'scroll'],
  [/кольц|\bring\b/, 'ring'],
  [/сапог|башмак|ботин|boots/, 'boots'],
  [/щит|shield/, 'shield'],
  [/арбалет|лук(?: |$)|crossbow|shortbow|longbow/, 'bow'],
  [/стрел|болт|колчан|arrow|quiver|ammunition/, 'ammo'],
  [/амулет|кулон|ожерель|amulet|pendant|necklace/, 'amulet'],
  [/жезл|посох|палочк|\b(?:staff|wand|rod)\b/, 'staff'],
  [/рюкзак|сумк|кошел|backpack|pouch/, 'pack'],
  [/фонар|вер[её]в|lantern|rope/, 'gear'],
] as const

const equipmentKinds = [
  [/оруж|weapon/, 'weapon'],
  [/доспех|броня|armor/, 'armor'],
  [/инструмент|tool/, 'tools'],
  [/боеприпас|ammo/, 'ammo'],
  [/фокус|focus/, 'focus'],
  [/набор|pack/, 'pack'],
] as const

/** Иллюстрация типа предмета для записей без собственного арта. */
export function equipmentArtUrl(seed: string, kind: string, name: string): string {
  const subject = `${seed} ${name}`.toLowerCase()
  const item = seed.startsWith('item/') ? findItem(seed.slice('item/'.length)) : undefined
  const type = `${item?.kind ?? ''} ${kind}`.toLowerCase()
  const image = equipmentSubjects.find(([pattern]) => pattern.test(subject))?.[1]
    ?? equipmentKinds.find(([pattern]) => pattern.test(type))?.[1]
    ?? (/^magic\/|чудесный предмет/.test(`${seed} ${type}`) ? 'amulet' : 'gear')
  return `/art/items/${image}.webp`
}
