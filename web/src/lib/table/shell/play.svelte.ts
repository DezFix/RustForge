// Игровые действия героя одной кнопкой. Список действий присылает система
// (`derived.actions`): что доступно, какая цель и какая область. Клиент только
// выбирает цель или ставит шаблон, а сервер бросает, тратит ячейки и применяет.
// Общие для листа, окна «Действия» и хотбара.
import { findSpell } from '../../hero/srd'
import type { Character } from '../../hero/character'
import { HeroActions } from '../../hero/heroes'
import type { SheetRoll } from '../../protocol/dnd5e/SheetRoll'
import type { HeroAction } from '../../protocol/dnd5e/HeroAction'
import type { Token } from '../../protocol/Token'
import type { TableLink, TableState } from '../state.svelte'
import { dispositionOf } from '../board/tokens'
import { runMacro, type MacroStep } from './macro'
import type { TableUi } from '../ui.svelte'
import type { Intent } from '../../intent'
import { fill, get, switchedOn, toAct, type SheetAct } from '../../sheet/layout'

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
  /** Макрос: шаги по порядку. Без героя — для токена, выделенного мастером. */
  | { kind: 'macro'; hero: string; name: string; steps: MacroStep[] }

/** Тип данных при перетаскивании действия с листа в хотбар. */
export const ACTION_MIME = 'application/x-rustforge-action'

export function dragSlot(e: DragEvent, slot: HotSlot) {
  e.dataTransfer?.setData(ACTION_MIME, JSON.stringify(slot))
  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy'
}

/** id действия системы для ячейки хотбара. */
export function slotAction(s: HotSlot): string | null {
  switch (s.kind) {
    // «Помощь» раньше была одной строкой, теперь это два разных действия.
    case 'action': return s.action === 'std:help' ? 'help:distract' : s.action
    case 'attack': return `weapon:${s.index}`
    case 'spell': return `spell:${s.spell}`
    case 'item': return `item:${s.item}`
    default: return null
  }
}

/** Заклинания, где с кругом растёт число снарядов, а не целей. */
const DARTS = ['magic-missile', 'scorching-ray', 'eldritch-blast']
const NO_TOKEN = 'Поставьте героя на активную сцену: действие идёт от его токена.'

/** Умение класса или вида из `deeds.rs`. */
const FEAT = (a: SheetAct) => a.id.startsWith('feat:')

export class Play {
  transformation = $state<{ beast: string; choose: (id: string) => void } | null>(null)
  /** Выбор варианта заклинания перед сотворением («Слепота/глухота»). */
  variantPick = $state<{ label: string; options: { id: string; name: string }[]; pick: string; choose: (id: string) => void } | null>(null)
  replacement = $state<{ old: string; next: string; resume: () => void } | null>(null)
  readonly heroes: HeroActions

  constructor(readonly table: TableState, readonly link: TableLink, readonly ui: TableUi) {
    this.heroes = new HeroActions(table, link)
  }

  /** Токен героя на этой сцене (свой, если таких несколько). */
  tokenOf(hero: string): Token | undefined {
    return this.table.tokens.find((t) => t.character === hero && this.table.canMove(t))
      ?? this.table.tokens.find((t) => t.character === hero)
  }

  /** Выбранные цели на этой сцене, по порядку отметки. */
  #marked(): Token[] {
    return this.ui.targets.flatMap((id) => this.table.tokens.find((t) => t.id === id) ?? [])
  }

  /** Цель удара: первая отмеченная, кроме самого героя; враг важнее союзника. */
  target(source: Token | undefined): Token | undefined {
    const others = this.#marked().filter((t) => t.id !== source?.id)
    return others.find((t) => dispositionOf(t) === 'hostile') ?? others[0]
  }

  /** Отмеченная цель действия. Лечение и защита не ложатся на врага,
   *  отмеченного для удара: им подходит союзник или сам герой. */
  #aimed(source: Token, a: SheetAct): Token | undefined {
    return a.helpful ? this.#marked().find((t) => t.id === source.id || dispositionOf(t) !== 'hostile') : this.target(source)
  }

  /** Разметка листа персонажа от системы мира. */
  get layout() {
    return this.table.gameSystem?.sheets?.actor ?? null
  }

  /** Эффекты на токене героя: по ним видно, какие переключатели включены. */
  effects(hero: string): string[] {
    return (this.tokenOf(hero)?.effects ?? []).map((e) => e.condition)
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
    if (slot.kind === 'macro') return runMacro(this, slot)
    const c = this.table.character(slot.hero)
    if (!c || c.draft) return this.table.flash('Этот герой сейчас недоступен.')
    if (slot.kind === 'roll') return this.heroes.roll(c, slot.roll)
    const id = slotAction(slot)
    const a = this.acts(c.id).find((x) => x.id === id)
    if (!a) return this.table.flash(`«${slot.name}» у героя больше нет.`)
    this.act(c.id, a)
  }

  /** Заклинание, на котором герой сосредоточен и которое это действие прервёт. */
  #breaks(actor: string, a: SheetAct): string | null {
    if (!a.id.startsWith('spell:') || this.table.gameSystem?.id !== 'dnd5e') return null
    // Концентрация у героя одна, на каком бы его токене она ни держалась.
    const current = this.table.tokens.find((t) => t.character === actor && t.concentration)?.concentration?.spell
    const next = findSpell(a.id.slice(6))
    const circle = Number(a.slot?.split('|')[0] || a.choices[0]?.id || next?.level)
    const sustained = next?.concentration && !(next.id === 'bestow-curse' && circle >= 5 || next.id === 'major-image' && circle >= 4)
    // Повтор того же заклинания («Духовное оружие» бьёт снова) концентрацию не меняет.
    return current && current !== a.name && sustained ? current : null
  }

  /** Сколько целей у заклинания на выбранном круге (1 — одна цель). */
  #targets(actor: string, a: SheetAct): { max: number; circle: number | null } {
    const selected = (a.slot ?? '').split('|')[0] || a.choices[0]?.id
    const circle = selected === undefined ? null : Number(selected)
    if (FEAT(a)) return { max: a.pick?.count ?? 1, circle: null }
    const record = this.table.characters.find((c) => c.id === actor)
    if (!record || !a.id.startsWith('spell:') || this.table.gameSystem?.id !== 'dnd5e') return { max: 1, circle }
    const level = record.sheet.level
    // Без ячейки (дар, бесплатное сотворение) — круг самого заклинания, как на сервере.
    // «Удвоенное заклинание» считает цели на круг выше; снарядов оно не добавляет.
    const twin = this.effects(actor).includes('meta:twinned') && !DARTS.includes(a.id.slice(6))
    const n = (circle || Number(/(\d+) круг/.exec(a.detail)?.[1] ?? 1)) + (twin ? 1 : 0)
    const limits: Record<string, number> = {
      'magic-missile': n + 2, 'scorching-ray': n + 1,
      'eldritch-blast': 1 + [5, 11, 17].filter((v) => level >= v).length,
      bless: n + 2, bane: n + 2, 'mass-healing-word': 6, 'chain-lightning': n - 2,
      'hold-person': n - 1, 'hold-monster': n - 4, invisibility: n - 1,
      heroism: n, longstrider: n,
      'mass-cure-wounds': 6, slow: 6, sleep: 9, 'prayer-of-healing': 5,
    }
    // Конструктор магии: сколько существ даёт рецепт на этом круге.
    return { max: limits[a.id.slice(6)] ?? (a.pick ? a.pick.count + a.pick.perCircle * Math.max(0, n - a.pick.level) : 1), circle }
  }

  /** Умение с вариантами, из которых ещё не выбрали («Лечить» или «Излучение»). */
  #asks(a: SheetAct) {
    return FEAT(a) && a.aim !== 'cell' && !a.slot && a.choices.length > 1
  }

  /** Действие без вопросов: ни области, ни вариантов, ни нескольких целей. */
  direct(actor: string, a: SheetAct): boolean {
    return (a.aim === 'none' || a.aim === 'token') && (!a.variants?.length || !!a.amount) && !this.#asks(a) && a.id !== 'spell:polymorph' && a.id !== 'std:ready' && (a.id !== 'help:check' || !!a.slot) && this.#targets(actor, a).max <= 1
  }

  /** Намерение действия для макроса: цель — выбранная. Ничего не отправляет. */
  intent(actor: string, id: string, name: string): { msg: Intent } | { error: string } {
    const record = this.table.characters.find((c) => c.id === actor)
    const template = this.layout?.actions?.use
    if (!record || template === undefined) return { error: 'Этот герой сейчас недоступен.' }
    if (record.masterControlled && !this.table.me?.isMaster) return { error: 'Героем управляет мастер.' }
    const a = this.acts(actor).find((x) => x.id === id)
    if (!a) return { error: `«${name}» у героя больше нет.` }
    if (!this.direct(actor, a)) return { error: `«${name}» требует выбора на карте — запустите отдельно.` }
    const current = this.#breaks(actor, a)
    if (current) return { error: `«${name}» прервёт концентрацию на «${current}» — сотворите отдельно.` }
    const lang = this.table.gameSystem?.sheets?.lang ?? {}
    if (a.aim === 'none') return { msg: fill(template, { record, lang, vars: { actor, action: a.id, choice: a.slot } }) as Intent }
    const source = this.tokenOf(actor)
    if (!source) return { error: NO_TOKEN }
    // В макросе помощь без отмеченного союзника получает сам герой.
    const target = this.#aimed(source, a) ?? (a.helpful ? source : undefined)
    if (!target) return { error: 'Отметьте цель: значок прицела у токена или клавиша Y.' }
    return { msg: fill(template, { record, lang, vars: { actor, action: a.id, target: target.id, choice: a.slot } }) as Intent }
  }

  /** Сделать действие из списка D&D. */
  use(c: Character, a: HeroAction) {
    this.act(c.id, toAct(a as unknown as Record<string, unknown>))
  }

  /** Сделать действие персонажа: без цели — сразу, с целью — по выбранной
   *  или щелчком по токену, с областью — шаблоном на карте. Намерение
   *  собирается по шаблону `use` из разметки системы. */
  act(actor: string, a: SheetAct, accepted?: string): void {
    const record = this.table.characters.find((c) => c.id === actor)
    const template = this.layout?.actions?.use
    if (!record || template === undefined) return this.table.flash('Система не умеет выполнять действия.')
    if (record.masterControlled && !this.table.me?.isMaster) return this.table.flash('Героем управляет мастер.')
    if (a.unavailable) return this.table.flash(a.unavailable)
    if (a.id === 'std:ready') {
      this.table.readyFor = this.tokenOf(actor)?.id ?? null
      if (!this.table.readyFor) this.table.flash(NO_TOKEN)
      return
    }
    // «Помощь» из хотбара: навык выбирают перед тем, как указать союзника.
    if (a.id === 'help:check' && !a.slot && a.choices.length) {
      this.variantPick = { label: a.name, options: a.choices, pick: a.choices[0].id, choose: (id) => this.act(actor, { ...a, slot: id }, accepted) }
      return
    }
    if (this.#asks(a)) {
      // Включённый переключатель хотбара выключается тем же вариантом.
      const on = switchedOn(a, this.effects(actor))
      if (on) return this.act(actor, { ...a, slot: on }, accepted)
      this.variantPick = { label: a.name, options: a.choices, pick: a.choices[0].id, choose: (id) => this.act(actor, { ...a, slot: id }, accepted) }
      return
    }
    if (FEAT(a) && a.aim !== 'cell' && !a.slot && a.choices.length) a = { ...a, slot: a.choices[0].id }
    const current = this.#breaks(actor, a)
    if (current && current !== accepted) {
      this.replacement = { old: current, next: a.name, resume: () => this.act(actor, a, current) }
      return
    }
    if (a.id === 'spell:polymorph' && !a.slot?.includes('|')) {
      if (!this.table.wikiCatalog) this.link.send({type:'wikiCatalog'})
      this.transformation = { beast: 'wolf', choose: (id) => this.act(actor, { ...a, slot: (a.slot ?? a.choices[0]?.id ?? '4') + '|' + id }, accepted) }
      return
    }
    if (a.variants?.length && !a.amount && !a.slot?.includes('|')) {
      const options = a.variants
      this.variantPick = { label: a.name, options, pick: options[0].id, choose: (id) => this.act(actor, { ...a, slot: (a.slot ?? '') + '|' + id }, accepted) }
      return
    }
    const lang = this.table.gameSystem?.sheets?.lang ?? {}
    if (a.aim === 'none') {
      this.link.send(fill(template, { record, lang, vars: { actor, action: a.id, choice: a.slot } }) as Intent)
      return
    }
    // Цель и область подставляются позже: оставить их местами в шаблоне.
    const run = fill(template, { record, lang, vars: { actor, action: a.id, target: '$target', placement: '$placement', cell: '$cell', choice: a.slot ?? '$choice' } })
    const source = this.tokenOf(actor)
    if (!source) return this.table.flash(NO_TOKEN)
    if (a.aim === 'cell') {
      if (a.id === 'spell:mage-hand') {
        this.table.attackPick = this.table.areaTemplate = null
        this.table.summonPick = { hero: actor, label: a.name, choices: [], choice: '', hand: { guide: false }, run }
        return
      }
      if (a.id === 'spell:misty-step' || a.id === 'spell:knock' || a.verb === 'Переместиться') {
        this.table.attackPick = this.table.areaTemplate = null
        this.table.summonPick = { hero: actor, label: a.name, choices: [], choice: a.slot ?? a.choices[0]?.id, knock: a.id === 'spell:knock', run }
        return
      }
      if (!a.choices.length) return this.table.flash('Призывать некого.')
      this.table.attackPick = null
      this.table.areaTemplate = null
      this.table.summonPick = { hero: actor, label: a.name, choices: a.choices, choice: a.choices[0].id, run }
      return
    }
    if (a.aim === 'area' && a.area) {
      this.table.attackPick = null
      this.table.placedArea = null
      const variant = a.slot?.split('|')[1] ?? ''
      const area = a.id === 'spell:fog-cloud' ? { ...a.area, feet: 20 * Math.max(1, Number(a.slot ?? a.choices[0]?.id ?? 1)) }
        // Стена кольцом: вариант «ring:радиус».
        : variant.startsWith('ring:') ? { ...a.area, shape: 'ring' as const, feet: Number(variant.slice(5)) || a.area.feet }
        : a.area
      this.table.areaTemplate = { area, label: a.name, spell: a.id.replace(/^spell:/, ''), hero: actor, run }
      return
    }
    if (a.id.startsWith('spell:') && this.table.gameSystem?.id === 'dnd5e') {
      const spell = a.id.slice(6)
      const variant = (a.slot ?? '').split('|')[1]
      const { max, circle } = this.#targets(actor, a)
      if (max > 1) {
        this.table.areaTemplate = this.table.placedArea = this.table.summonPick = null
        const repeat = DARTS.includes(spell)
        this.table.attackPick = { source: source.id, hero: actor, group: {
          hero: actor, spell, label: a.name, circle, max, repeat, ids: [], center: null, variant: variant || undefined,
          area: ({ 'mass-cure-wounds': 'сфера радиусом 30 фт', sleep: 'сфера радиусом 5 фт', slow: 'куб со стороной 40 фт' } as Record<string, string>)[spell],
        } }
        return
      }
    }
    const several = FEAT(a) ? this.#targets(actor, a).max : 1
    if (several > 1) {
      this.table.areaTemplate = this.table.placedArea = this.table.summonPick = null
      this.table.attackPick = { source: source.id, hero: actor, group: { hero: actor, spell: a.id, label: a.name, circle: null, max: several, repeat: false, ids: [], center: null } }
      return
    }
    const target = this.#aimed(source, a)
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
