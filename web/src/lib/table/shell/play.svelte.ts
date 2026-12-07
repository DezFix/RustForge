// Игровые действия героя одной кнопкой: атака по выбранной цели, заклинание
// (с областью — шаблон на карту), предмет, бросок с листа. Общие для окна
// «Действия» и хотбара.
import type { Character } from '../../hero/character'
import { HeroActions } from '../../hero/heroes'
import { findSpell } from '../../hero/srd'
import type { SheetRoll } from '../../protocol/dnd5e/SheetRoll'
import type { AttackChoice } from '../../protocol/dnd5e/AttackChoice'
import type { Token } from '../../protocol/Token'
import type { Area } from '../../protocol/Area'
import type { TableLink, TableState } from '../state.svelte'
import type { TableUi } from '../ui.svelte'

/** Ячейка хотбара и строка окна «Действия». */
export type HotSlot =
  | { kind: 'attack'; hero: string; index: number; name: string }
  | { kind: 'spell'; hero: string; spell: string; name: string }
  | { kind: 'item'; hero: string; item: string; name: string }
  | { kind: 'roll'; hero: string; roll: SheetRoll; name: string }

/** Тип данных при перетаскивании действия с листа в хотбар. */
export const ACTION_MIME = 'application/x-rustforge-action'

export function dragSlot(e: DragEvent, slot: HotSlot) {
  e.dataTransfer?.setData(ACTION_MIME, JSON.stringify(slot))
  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy'
}

export class Play {
  readonly heroes: HeroActions
  /** Заклинание с областью ждёт статью из вики (там форма области). */
  pending = $state<{ spell: string; hero: string } | null>(null)

  constructor(readonly table: TableState, readonly link: TableLink, readonly ui: TableUi) {
    this.heroes = new HeroActions(table, link)
  }

  /** Токен героя на этой сцене (свой, если таких несколько). */
  tokenOf(hero: string): Token | undefined {
    return this.table.tokens.find((t) => t.character === hero && this.table.canMove(t))
      ?? this.table.tokens.find((t) => t.character === hero)
  }

  /** Первая выбранная цель, кроме самого героя. */
  #target(source: Token | undefined): Token | undefined {
    for (const id of this.ui.targets) {
      const t = this.table.tokens.find((x) => x.id === id)
      if (t && t.id !== source?.id) return t
    }
    return undefined
  }

  #attack(c: Character, source: Token | undefined, attack: AttackChoice, fallback: SheetRoll[]) {
    if (!source) {
      for (const r of fallback) this.heroes.roll(c, r)
      return
    }
    const target = this.#target(source)
    if (target) {
      this.link.send({ type: 'battle', action: { kind: 'attack', source: source.id, target: target.id, attack } })
      return
    }
    // Цели нет — выбрать её щелчком по карте.
    this.table.areaTemplate = null
    this.table.placedArea = null
    this.table.attackPick = { source: source.id, attack }
  }

  run(slot: HotSlot) {
    const c = this.table.character(slot.hero)
    if (!c || c.draft) return this.table.flash('Этот герой сейчас недоступен.')
    if (c.masterControlled && !this.table.me?.isMaster) return this.table.flash('Героем управляет мастер.')
    const source = this.tokenOf(c.id)
    if (slot.kind === 'roll') return this.heroes.roll(c, slot.roll)
    if (slot.kind === 'item') {
      if (!c.sheet.inventory.some((it) => it.id === slot.item)) return this.table.flash(`«${slot.name}» больше нет в инвентаре.`)
      this.link.send({ type: 'inventory', hero: c.id, action: { kind: 'use', item: slot.item, spell: null, charges: 1 } })
      return
    }
    if (slot.kind === 'attack') {
      if (!c.derived.attacks[slot.index]) return this.table.flash(`Атаки «${slot.name}» больше нет.`)
      return this.#attack(c, source, { kind: 'weapon', id: slot.index }, [{ kind: 'attack', index: slot.index }, { kind: 'damage', index: slot.index }])
    }
    const sp = findSpell(slot.spell)
    if (!sp) return
    const article = this.table.wikiCache[`spell/${sp.id}`]
    if (!article) {
      // Форму области знает только статья — дождаться её.
      this.pending = { spell: sp.id, hero: c.id }
      this.link.send({ type: 'wikiOpen', id: `spell/${sp.id}` })
      return
    }
    this.#spell(c, source, sp.id, article.use.area)
  }

  /** Пришла статья заклинания, которое ждало. */
  resolve() {
    const p = this.pending
    if (!p) return
    const article = this.table.wikiCache[`spell/${p.spell}`]
    if (!article) return
    this.pending = null
    const c = this.table.character(p.hero)
    if (c) this.#spell(c, this.tokenOf(c.id), p.spell, article.use.area)
  }

  #spell(c: Character, source: Token | undefined, id: string, area: Area | null) {
    const sp = findSpell(id)!
    if (area) {
      this.table.attackPick = null
      this.table.placedArea = null
      this.table.areaTemplate = { area, label: sp.name, spell: sp.id }
      return
    }
    if (sp.attack && sp.damage) {
      return this.#attack(c, source, { kind: 'spell', id: sp.id }, [{ kind: 'spellAttack' }, { kind: 'spellEffect', spell: sp.id }])
    }
    if (sp.damage) return this.heroes.roll(c, { kind: 'spellEffect', spell: sp.id })
    this.table.wikiTarget = `spell/${sp.id}`
  }
}
