// Зоны карты: переходы и события — общее для доски, окна свойств и карточки игрока.
import type { PassageCard } from '../protocol/PassageCard'
import type { Token } from '../protocol/Token'
import type { Zone } from '../protocol/Zone'
import type { ZoneDraft } from '../protocol/ZoneDraft'

export const zoneTitle = (z: Zone) => z.name.trim() || (z.what.kind === 'passage' ? 'Переход' : 'Событие')

export const zoneDraft = (z: Zone): ZoneDraft =>
  ({ name: z.name, col: z.col, row: z.row, w: z.w, h: z.h, hidden: z.hidden, off: z.off, back: !!z.pair, what: z.what })

/** Стоит ли токен в зоне хотя бы одной клеткой. */
export const stands = (z: Zone, t: Token) =>
  t.col < z.col + z.w && t.col + t.size > z.col && t.row < z.row + z.h && t.row + t.size > z.row

/** Надпись кнопки: лестница вниз — «Спуститься», вверх — «Подняться». */
export function passVerb(title: string): string {
  const t = title.toLowerCase()
  if (/вверх|подъ[её]м/.test(t)) return 'Подняться'
  if (/(^|\s)из\s/.test(t)) return 'Пройти'
  if (/вниз|спуск|люк|погреб|подвал/.test(t)) return 'Спуститься'
  return 'Пройти'
}

/** Карточка ещё к месту: токен стоит на переходе. Мастер мог смотреть другую сцену — тогда не видно ни того, ни другого. */
export function cardHolds(card: PassageCard, tokens: Token[], zones: Zone[]): boolean {
  const token = tokens.find((t) => t.id === card.token)
  const zone = zones.find((z) => z.id === card.zone)
  if (!token && !zone) return true
  return !!token && !!zone && !zone.off && stands(zone, token)
}
