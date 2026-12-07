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

export function spendTime(minutes: number): string {
  const hours = Math.floor(minutes / 60)
  const remainder = minutes % 60
  return [hours && `${hours} ч`, remainder && `${remainder} мин`].filter(Boolean).join(' ')
}
