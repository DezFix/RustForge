// Личная галочка «Показывать 3D-кубики» и кости одного броска.
import type { RollResult } from '../../protocol/RollResult'

const KEY = 'rustforge.dice3d'

class DiceChoice {
  on = $state(true)
  constructor() {
    try {
      this.on = localStorage.getItem(KEY) !== '0'
    } catch {
      // Хранилище недоступно — кубики включены.
    }
  }
  set(on: boolean) {
    this.on = on
    try {
      localStorage.setItem(KEY, on ? '1' : '0')
    } catch {
      // Настройка проживёт до перезагрузки.
    }
  }
}

export const dice3d = new DiceChoice()

export interface ThrownDie {
  sides: number
  /** Цифры на гранях: первая — выпавшая. */
  faces: string[]
  kept: boolean
}

const MAX_DICE = 14

function labels(sides: number, shown: string, name: (n: number) => string): string[] {
  const rest = Array.from({ length: Math.min(sides, 20) }, (_, i) => name(i + 1)).filter((n) => n !== shown)
  return [shown, ...rest]
}

/** Кости броска; к100 — две десятигранные: десятки и единицы. */
export function diceOf(roll: RollResult): ThrownDie[] {
  const list: ThrownDie[] = []
  for (const term of roll.terms) {
    if (term.kind !== 'dice') continue
    for (const d of term.dice) {
      if (term.sides === 100) {
        const tens = (n: number) => `${n % 10}0`
        const ones = (n: number) => `${n % 10}`
        list.push({ sides: 10, faces: labels(10, tens(Math.floor((d.value % 100) / 10)), tens), kept: d.kept })
        list.push({ sides: 10, faces: labels(10, ones(d.value), ones), kept: d.kept })
      } else {
        list.push({ sides: term.sides, faces: labels(term.sides, `${d.value}`, String), kept: d.kept })
      }
    }
  }
  return list.slice(0, MAX_DICE)
}
