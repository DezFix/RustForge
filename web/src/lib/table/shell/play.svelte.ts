// Игровые действия героя одной кнопкой. Список действий присылает система
// (`derived.actions`): что доступно, какая цель и какая область. Клиент только
// выбирает цель или ставит шаблон, а сервер бросает, тратит ячейки и применяет.
// Общие для листа, окна «Действия» и хотбара.
import type { Character } from '../../hero/character'
import { HeroActions } from '../../hero/heroes'
import type { SheetRoll } from '../../protocol/dnd5e/SheetRoll'
import type { HeroAction } from '../../protocol/dnd5e/HeroAction'
import type { Token } from '../../protocol/Token'
import type { TableLink, TableState } from '../state.svelte'
import type { TableUi } from '../ui.svelte'

/** Ячейка хотбара. `attack`, `spell`, `item` — ячейки, сохранённые до этапа 18. */
export type HotSlot =
  | { kind: 'action'; hero: string; action: string; name: string }
  | { kind: 'roll'; hero: string; roll: SheetRoll; name: string }
  | { kind: 'attack'; hero: string; index: number; name: string }
  | { kind: 'spell'; hero: string; spell: string; name: string }
  | { kind: 'item'; hero: string; item: string; name: string }

/** Тип данных при перетаскивании действия с листа в хотбар. */
export const ACTION_MIME = 'application/x-rustforge-action'

export function dragSlot(e: DragEvent, slot: HotSlot) {
  e.dataTransfer?.setData(ACTION_MIME, JSON.stringify(slot))
  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy'
}

/** id действия системы для ячейки хотбара. */
export function slotAction(s: HotSlot): string | null {
  switch (s.kind) {
    case 'action': return s.action
    case 'attack': return `weapon:${s.index}`
    case 'spell': return `spell:${s.spell}`
    case 'item': return `item:${s.item}`
    default: return null
  }
}

const NO_TOKEN = 'Поставьте героя на активную сцену: действие идёт от его токена.'

export class Play {
  readonly heroes: HeroActions

  constructor(readonly table: TableState, readonly link: TableLink, readonly ui: TableUi) {
    this.heroes = new HeroActions(table, link)
  }

  /** Токен героя на этой сцене (свой, если таких несколько). */
  tokenOf(hero: string): Token | undefined {
    return this.table.tokens.find((t) => t.character === hero && this.table.canMove(t))
      ?? this.table.tokens.find((t) => t.character === hero)
  }

  /** Первая выбранная цель, кроме самого героя. */
  target(source: Token | undefined): Token | undefined {
    for (const id of this.ui.targets) {
      const t = this.table.tokens.find((x) => x.id === id)
      if (t && t.id !== source?.id) return t
    }
    return undefined
  }

  run(slot: HotSlot) {
    const c = this.table.character(slot.hero)
    if (!c || c.draft) return this.table.flash('Этот герой сейчас недоступен.')
    if (slot.kind === 'roll') return this.heroes.roll(c, slot.roll)
    const id = slotAction(slot)
    const a = c.derived.actions?.find((x) => x.id === id)
    if (!a) return this.table.flash(`«${slot.name}» у героя больше нет.`)
    this.use(c, a)
  }

  /** Сделать действие: без цели — сразу, с целью — по выбранной или щелчком
   *  по токену, с областью — шаблоном на карте. */
  use(c: Character, a: HeroAction) {
    if (c.masterControlled && !this.table.me?.isMaster) return this.table.flash('Героем управляет мастер.')
    if (a.unavailable) return this.table.flash(a.unavailable)
    if (a.aim === 'none') {
      this.link.send({ type: 'useAction', hero: c.id, action: a.id })
      return
    }
    const source = this.tokenOf(c.id)
    if (!source) return this.table.flash(NO_TOKEN)
    if (a.aim === 'area' && a.area) {
      this.table.attackPick = null
      this.table.placedArea = null
      this.table.areaTemplate = { area: a.area, label: a.name, spell: a.id.replace(/^spell:/, ''), hero: c.id, action: a.id }
      return
    }
    const target = this.target(source)
    if (target) {
      this.link.send({ type: 'useAction', hero: c.id, action: a.id, target: target.id })
      return
    }
    // Цели нет — выбрать её щелчком по карте.
    this.table.areaTemplate = null
    this.table.placedArea = null
    this.table.attackPick = { source: source.id, hero: c.id, action: a.id }
  }
}
