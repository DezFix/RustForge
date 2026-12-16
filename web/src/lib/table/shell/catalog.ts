// Записи каталогов боковой панели и что они уносят при перетаскивании.
import type { Intent } from '../../intent'
import { fill } from '../../sheet/layout'
import { askAmount } from '../../ui/ask.svelte'
import type { TableLink } from '../state.svelte'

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

/** Передать предмет из сумки герою `to`: для стопки сначала спросить, сколько. */
export async function giveBag(bag: BagDrag, to: string, link: TableLink) {
  if (bag.actor === to || bag.give === undefined) return
  const row = bag.row as { name?: string; qty?: number } | undefined
  const quantity = await askAmount(`Передать «${row?.name ?? 'предмет'}»`, Number(row?.qty ?? 1))
  if (quantity) link.send(fill(bag.give, { record: null, row, lang: {}, vars: { actor: bag.actor, to, quantity } }) as Intent)
}

/** Герой как цель для предмета из сумки: портрет в списке игроков, строка отряда. */
export function bagTarget(el: HTMLElement, opts: { to: string | undefined; link: TableLink | undefined }) {
  let now = opts
  const mark = (on: boolean) => el.classList.toggle('bag-over', on)
  const over = (e: DragEvent) => {
    if (!now.to || !now.link || !e.dataTransfer?.types.includes(BAG_MIME)) return
    e.preventDefault()
    e.dataTransfer.dropEffect = 'move'
    mark(true)
  }
  const leave = (e: DragEvent) => {
    if (!el.contains(e.relatedTarget as Node)) mark(false)
  }
  const drop = (e: DragEvent) => {
    mark(false)
    const bag = readBag(e)
    if (!bag || !now.to || !now.link) return
    e.preventDefault()
    void giveBag(bag, now.to, now.link)
  }
  el.addEventListener('dragover', over)
  el.addEventListener('dragleave', leave)
  el.addEventListener('drop', drop)
  return {
    update(next: typeof opts) {
      now = next
    },
  }
}

/** Товар лавки или вещь из сундука: на лист героя — купить или взять.
 *  Несёт готовое намерение системы; героя подставляет `$to`. */
export const TRADE_MIME = 'application/x-rustforge-trade'

export function dragTrade(e: DragEvent, take: unknown) {
  e.dataTransfer?.setData(TRADE_MIME, JSON.stringify(take))
  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy'
}

export function readTrade(e: DragEvent): unknown {
  const raw = e.dataTransfer?.getData(TRADE_MIME)
  if (!raw) return null
  try {
    return JSON.parse(raw)
  } catch {
    return null
  }
}
