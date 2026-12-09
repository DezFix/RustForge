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
import type { Intent } from '../../intent'
import { fill, get, toAct, type SheetAct } from '../../sheet/layout'

/** Ячейка хотбара. `attack`, `spell`, `item` — ячейки, сохранённые до этапа 18. */
export type HotSlot =
  | { kind: 'action'; hero: string; action: string; name: string }
  | { kind: 'roll'; hero: string; roll: SheetRoll; name: string }
  | { kind: 'attack'; hero: string; index: number; name: string }
  | { kind: 'spell'; hero: string; spell: string; name: string }
  | { kind: 'item'; hero: string; item: string; name: string }
  /** Персонаж из каталога: открыть его лист. */
  | { kind: 'sheet'; hero: string; name: string }
  /** Предмет из каталога: открыть его статью. */
  | { kind: 'article'; hero: ''; article: string; name: string }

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

  /** Разметка листа персонажа от системы мира. */
  get layout() {
    return this.table.gameSystem?.sheets?.actor ?? null
  }

  /** Попросить у системы список действий (если она не кладёт его в запись). */
  requestActs(actor: string) {
    const sheets = this.table.gameSystem?.sheets
    const request = sheets?.actor?.actions?.request
    const record = this.table.characters.find((c) => c.id === actor)
    if (request === undefined || sheets?.actor?.actions?.items || !record) return
    this.link.send(fill(request, { record, lang: sheets?.lang ?? {}, vars: { actor } }) as Intent)
  }

  /** Действия персонажа из его записи (если система кладёт их туда). */
  acts(actor: string): SheetAct[] {
    const path = this.layout?.actions?.items
    const record = this.table.characters.find((c) => c.id === actor)
    const list = path && record ? get(record, path) : this.table.systemActions[actor]
    return Array.isArray(list) ? list.map((x) => toAct(x as Record<string, unknown>)) : []
  }

  run(slot: HotSlot) {
    const c = this.table.character(slot.hero)
    if (!c || c.draft) return this.table.flash('Этот герой сейчас недоступен.')
    if (slot.kind === 'roll') return this.heroes.roll(c, slot.roll)
    const id = slotAction(slot)
    const a = this.acts(c.id).find((x) => x.id === id)
    if (!a) return this.table.flash(`«${slot.name}» у героя больше нет.`)
    this.act(c.id, a)
  }

  /** Сделать действие из списка D&D. */
  use(c: Character, a: HeroAction) {
    this.act(c.id, toAct(a as unknown as Record<string, unknown>))
  }

  /** Сделать действие персонажа: без цели — сразу, с целью — по выбранной
   *  или щелчком по токену, с областью — шаблоном на карте. Намерение
   *  собирается по шаблону `use` из разметки системы. */
  act(actor: string, a: SheetAct) {
    const record = this.table.characters.find((c) => c.id === actor)
    const template = this.layout?.actions?.use
    if (!record || template === undefined) return this.table.flash('Система не умеет выполнять действия.')
    if (record.masterControlled && !this.table.me?.isMaster) return this.table.flash('Героем управляет мастер.')
    if (a.unavailable) return this.table.flash(a.unavailable)
    const lang = this.table.gameSystem?.sheets?.lang ?? {}
    if (a.aim === 'none') {
      this.link.send(fill(template, { record, lang, vars: { actor, action: a.id } }) as Intent)
      return
    }
    // Цель и область подставляются позже: оставить их местами в шаблоне.
    const run = fill(template, { record, lang, vars: { actor, action: a.id, target: '$target', placement: '$placement', cell: '$cell', choice: '$choice' } })
    const source = this.tokenOf(actor)
    if (!source) return this.table.flash(NO_TOKEN)
    if (a.aim === 'cell') {
      if (!a.choices.length) return this.table.flash('Призывать некого.')
      this.table.attackPick = null
      this.table.areaTemplate = null
      this.table.summonPick = { hero: actor, label: a.name, choices: a.choices, choice: a.choices[0].id, run }
      return
    }
    if (a.aim === 'area' && a.area) {
      this.table.attackPick = null
      this.table.placedArea = null
      this.table.areaTemplate = { area: a.area, label: a.name, spell: a.id.replace(/^spell:/, ''), hero: actor, run }
      return
    }
    const target = this.target(source)
    if (target) {
      this.link.send(fill(run, { record, lang, vars: { target: target.id } }) as Intent)
      return
    }
    // Цели нет — выбрать её щелчком по карте.
    this.table.areaTemplate = null
    this.table.placedArea = null
    this.table.attackPick = { source: source.id, hero: actor, run }
  }
}
