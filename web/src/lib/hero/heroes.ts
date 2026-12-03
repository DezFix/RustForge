// Действия с героями на клиенте: намерения уходят на сервер, лист меняется
// у себя сразу (сервер всё равно пришлёт проверенный и пересчитанный).
import type { Audience } from '../protocol/Audience'
import type { Character } from '../protocol/Character'
import type { Sheet } from '../protocol/Sheet'
import type { SheetRoll } from '../protocol/SheetRoll'
import { newId, type TableLink, type TableState } from '../table/state.svelte'

/** Что показывает стол героев. */
export type HeroView = { screen: 'list' } | { screen: 'builder'; id: string } | { screen: 'sheet'; id: string }

export const STEPS = ['Вид', 'Класс', 'Предыстория', 'Характеристики', 'Навыки', 'Снаряжение', 'Заклинания', 'Облик и история', 'Итог']

export class HeroActions {
  constructor(
    readonly table: TableState,
    readonly link: TableLink,
  ) {}

  /** Изменить лист: `patch` поверх текущего. */
  edit(c: Character, patch: Partial<Sheet>) {
    const sheet = { ...c.sheet, ...patch }
    c.sheet = sheet
    this.link.send({ type: 'updateCharacter', id: c.id, sheet })
  }

  create(start: 'blank' | 'random'): string {
    const id = newId()
    this.link.send({ type: 'createCharacter', id, start: { kind: start } })
    return id
  }

  import(sheet: Sheet): string {
    const id = newId()
    this.link.send({ type: 'createCharacter', id, start: { kind: 'import', sheet } })
    return id
  }

  roll(c: Character, roll: SheetRoll, audience: Audience = { kind: 'public' }) {
    this.link.send({ type: 'sheetRoll', id: c.id, roll, audience })
  }

  /** Скачать лист героя файлом JSON. */
  export(c: Character) {
    const blob = new Blob([JSON.stringify({ format: 'rustforge-hero', version: 1, sheet: c.sheet }, null, 2)], { type: 'application/json' })
    const a = document.createElement('a')
    a.href = URL.createObjectURL(blob)
    a.download = `${c.sheet.name || 'герой'}.json`
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 1000)
  }

  /** Прочитать файл экспорта; `null` — не похоже на героя. */
  static async readFile(file: File): Promise<Sheet | null> {
    try {
      const data = JSON.parse(await file.text())
      const sheet = data?.format === 'rustforge-hero' ? data.sheet : data
      return sheet && typeof sheet === 'object' && 'class' in sheet ? (sheet as Sheet) : null
    } catch {
      return null
    }
  }
}

/** Свободен ли герой для игрока `me` (свой или ничей). */
export function canTake(owner: string | null, me: string | undefined): boolean {
  return !owner || owner === me
}
