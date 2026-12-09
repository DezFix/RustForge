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
