// Записи каталогов боковой панели и что они уносят при перетаскивании.

/** Запись каталога: `folder` — папка мастера, `group` — неподвижная папка справочника. */
export interface CatalogEntry {
  id: string
  name: string
  sub?: string
  folder?: string | null
  group?: string
}

/** Персонаж из каталога: на карту (токен), в хотбар (открыть лист). */
export const ACTOR_MIME = 'application/x-rustforge-actor'
/** Предмет из каталога: в лист (в инвентарь), в хотбар (открыть статью). */
export const ITEM_MIME = 'application/x-rustforge-item'
/** Существо бестиария (id без `monster/`): на карту — токеном нужного размера с хитами. */
export const MONSTER_MIME = 'application/x-rustforge-monster'

export function dragActor(e: DragEvent, id: string) {
  e.dataTransfer?.setData(ACTOR_MIME, id)
}

export function dragItem(e: DragEvent, id: string) {
  e.dataTransfer?.setData(ITEM_MIME, id)
}

/** Предмет из сумки героя: на токен другого героя — передать, на карту — положить на землю.
 *  Несёт уже готовые шаблоны намерений системы; цель подставляет `$to`. */
export const BAG_MIME = 'application/x-rustforge-bag'

export interface BagDrag {
  /** Герой, из чьей сумки предмет. */
  actor: string
  row: unknown
  give?: unknown
  ground?: unknown
}

export function dragBag(e: DragEvent, drag: BagDrag) {
  e.dataTransfer?.setData(BAG_MIME, JSON.stringify(drag))
  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move'
}

export function readBag(e: DragEvent): BagDrag | null {
  const raw = e.dataTransfer?.getData(BAG_MIME)
  if (!raw) return null
  try {
    return JSON.parse(raw) as BagDrag
  } catch {
    return null
  }
}
