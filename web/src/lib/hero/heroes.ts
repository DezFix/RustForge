// Действия с героями на клиенте: намерения уходят на сервер, лист меняется
// у себя сразу (сервер всё равно пришлёт проверенный и пересчитанный).
import type { Audience } from '../protocol/Audience'
import type { Character } from './character'
import type { Sheet } from '../protocol/dnd5e/Sheet'
import type { SheetRoll } from '../protocol/dnd5e/SheetRoll'
import { newId, type TableLink, type TableState } from '../table/state.svelte'

/** Что показывает стол героев. */
/** `npc` — НПЦ мастера (заготовка токена с неполным листом). */
export type HeroView = { screen: 'list' } | { screen: 'builder'; id: string } | { screen: 'sheet'; id: string; levelUp?: boolean } | { screen: 'npc'; id: string }

export const STEPS = ['Вид', 'Класс', 'Предыстория', 'Характеристики', 'Навыки', 'Снаряжение', 'Заклинания', 'Облик и история', 'Итог']

export class HeroActions {
  constructor(
    readonly table: TableState,
    readonly link: TableLink,
  ) {}

  /** Изменить лист: `patch` поверх текущего. */
  edit(c: Character, patch: Partial<Sheet>) {
    if (c.masterControlled && !this.table.me?.isMaster) return
    const sheet = { ...c.sheet, ...patch }
    c.sheet = sheet
    this.link.send({ type: 'updateCharacter', id: c.id, sheet })
  }

  /** Начальный уровень героя в конструкторе (1–20). */
  startLevel(c: Character, level: number) {
    if (c.masterControlled && !this.table.me?.isMaster) return
    this.link.send({ type: 'setStartLevel', id: c.id, level })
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
    if (c.masterControlled && !this.table.me?.isMaster) return
    this.link.send({ type: 'sheetRoll', id: c.id, roll, audience })
  }

  /** Скачать лист героя и его загруженные картинки одним JSON. */
  async export(c: Character) {
    const sheet = JSON.parse(JSON.stringify(c.sheet)) as Sheet
    const images: Record<string, string> = {}
    let missed = 0
    for (const asset of imageNames(sheet)) {
      try {
        const response = await fetch(await this.link.mediaUrl(asset))
        if (!response.ok) throw new Error('Картинка недоступна.')
        const data = await response.blob()
        if (data.size > IMAGE_LIMIT) throw new Error('Картинка слишком большая.')
        images[asset] = await encodeImage(data)
      } catch {
        missed++
      }
    }
    if (missed) this.table.flash(`Картинки, которых нет в экспорте: ${missed}.`)
    const blob = new Blob([JSON.stringify({ format: 'rustforge-hero', version: 2, sheet, images }, null, 2)], { type: 'application/json' })
    const a = document.createElement('a')
    a.href = URL.createObjectURL(blob)
    a.download = `${sheet.name || 'герой'}.json`
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 1000)
  }

  /** Прочитать файл экспорта; `null` — не похоже на героя. */
  async readFile(file: File): Promise<Sheet | null> {
    try {
      if (file.size > 300 * 1024 * 1024) return null
      const data = JSON.parse(await file.text())
      const sheet = data?.format === 'rustforge-hero' ? data.sheet : data
      if (!sheet || typeof sheet !== 'object' || !('class' in sheet)) return null
      const images = data?.format === 'rustforge-hero' ? data.images : null
      if (images && typeof images === 'object' && Array.isArray(sheet.inventory)) {
        let missed = 0
        const restored = new Map<string, string>()
        for (const asset of imageNames(sheet)) {
          const encoded = Object.hasOwn(images, asset) ? images[asset] : null
          if (encoded === null) continue
          try {
            const ext = asset.split('.').at(-1)?.toLowerCase()
            if (!ext || !['png', 'jpg', 'jpeg', 'webp'].includes(ext)
              || typeof encoded !== 'string' || encoded.length > 4 * Math.ceil(IMAGE_LIMIT / 3)) {
              throw new Error('Недопустимая картинка.')
            }
            const bytes = Uint8Array.from(atob(encoded), (char) => char.charCodeAt(0))
            if (bytes.length > IMAGE_LIMIT) throw new Error('Картинка слишком большая.')
            const mapped = await this.link.uploadImage(new Blob([bytes]), ext)
            if (!mapped) throw new Error('Не удалось загрузить картинку.')
            restored.set(asset, mapped)
          } catch {
            missed++
          }
        }
        if (sheet.portrait?.kind === 'upload') sheet.portrait.asset = restored.get(sheet.portrait.asset) ?? sheet.portrait.asset
        for (const item of sheet.inventory) {
          if (!item) continue
          if (item.image) item.image = restored.get(item.image) ?? item.image
          const template = item.instance?.template
          if (template?.image) template.image = restored.get(template.image) ?? template.image
        }
        if (missed) this.table.flash(`Картинки, которые не удалось загрузить: ${missed}.`)
      }
      return sheet as Sheet
    } catch {
      return null
    }
  }
}

const IMAGE_LIMIT = 2 * 1024 * 1024

function imageNames(sheet: Sheet) {
  const references = sheet.inventory.slice(0, 100).flatMap((item) => [item?.image, item?.instance?.template?.image])
  if (sheet.portrait?.kind === 'upload') references.push(sheet.portrait.asset)
  return new Set(references.filter((asset): asset is string => typeof asset === 'string' && /^[a-z0-9.]+$/i.test(asset)))
}

function encodeImage(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onerror = reject
    reader.onload = () => resolve(String(reader.result).split(',')[1])
    reader.readAsDataURL(blob)
  })
}
