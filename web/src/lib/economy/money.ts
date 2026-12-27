import type { Coins } from '../protocol/dnd5e/Coins'

export function copper(coins: Coins): number {
  return coins.gp * 100 + coins.sp * 10 + coins.cp
}

export function money(value: number): string {
  return [
    [Math.floor(value / 100), 'зм'],
    [Math.floor(value / 10) % 10, 'см'],
    [value % 10, 'мм'],
  ].filter(([number]) => number).map(([number, unit]) => `${number} ${unit}`).join(' ') || '0 мм'
}

/** Цена «15 зм» в медных монетах (как `npc::copper` на сервере). */
export function costCopper(cost: string): number {
  const [n, unit = ''] = cost.trim().split(/\s+/)
  const value = Number((n ?? '').replace(',', '.').replace('\u00a0', '')) || 0
  const rate = unit.startsWith('пм') ? 1000 : unit.startsWith('зм') ? 100 : unit.startsWith('эм') ? 50 : unit.startsWith('см') ? 10 : 1
  return Math.round(value * rate)
}

export function spendTime(minutes: number): string {
  // Работают 8 часов в сутки.
  if (minutes >= 480 && minutes % 480 === 0) return `${minutes / 480} дн.`
  const hours = Math.floor(minutes / 60)
  const remainder = minutes % 60
  return [hours && `${hours} ч`, remainder && `${remainder} мин`].filter(Boolean).join(' ')
}
