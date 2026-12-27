// Контент правил SRD 5.2 — те же файлы `systems/dnd5e/content/srd`, что вшиты в сервер.
// Сервер по ним проверяет выбор и считает лист; интерфейс — показывает варианты.
import meta from '../../../../systems/dnd5e/content/srd/meta.json'
import species from '../../../../systems/dnd5e/content/srd/species.json'
import classes from '../../../../systems/dnd5e/content/srd/classes.json'
import backgrounds from '../../../../systems/dnd5e/content/srd/backgrounds.json'
import feats from '../../../../systems/dnd5e/content/srd/feats.json'
import items from '../../../../systems/dnd5e/content/srd/items.json'
import spells from '../../../../systems/dnd5e/content/srd/spells.json'
import options from '../../../../systems/dnd5e/content/srd/options.json'
import portraits from '../../../../systems/dnd5e/content/portraits.json'
import type { Ability } from '../protocol/dnd5e/Ability'
import type { Skill } from '../protocol/dnd5e/Skill'
import type { OptionGroup } from '../protocol/dnd5e/OptionGroup'
import type { Sheet } from '../protocol/dnd5e/Sheet'
import type { Srd } from '../protocol/dnd5e/Srd'

// В JSON необязательные поля можно не писать (как `#[serde(default)]` в Rust);
// здесь подставляем те же значения по умолчанию, чтобы данные совпадали с типами протокола.
type Raw = Record<string, unknown>
const list = (v: unknown) => (Array.isArray(v) ? (v as Raw[]) : [])
/** Значения по умолчанию ← данные файла ← уже нормализованные вложенные поля. */
function fill<T>(o: Raw, defaults: Raw, nested: Raw = {}): T {
  return { ...defaults, ...o, ...nested } as T
}
const kit = (k: Raw) => fill(k, { gold: 0 }, { items: list(k.items).map((i) => fill(i, { qty: 1 })) })

export const srd: Srd = {
  meta: meta as unknown as Srd['meta'],
  species: (species as Raw[]).map((s) =>
    fill(
      s,
      { text: '', darkvision: 0, lineageLabel: '', skillChoice: null, originFeat: false, hpPerLevel: 0, traits: [] },
      { lineages: list(s.lineages).map((l) => fill(l, { speed: null, darkvision: null, cantrips: [] })) },
    ),
  ),
  classes: (classes as Raw[]).map((c) =>
    fill(
      c,
      { text: '', tools: '', unarmored: null, speedBonus: [], expertise: [], fightingStyle: 0, saveGrants: [], skillBonus: [] },
      {
        multiclass: fill((c.multiclass ?? {}) as Raw, { any: false, martial: false, armor: [], skills: 0, tools: '' }),
        weapons: fill(c.weapons as Raw, { martialWith: [] }),
        skills: fill(c.skills as Raw, { from: [] }),
        equipment: list(c.equipment).map(kit),
        spellcasting: c.spellcasting ? fill(c.spellcasting as Raw, { cantrips: [] }) : null,
        subclasses: list(c.subclasses).map((sc) => fill(sc, { unarmored: null, hpPerLevel: 0, skills: 0 })),
      },
    ),
  ),
  backgrounds: (backgrounds as Raw[]).map((b) => fill(b, { text: '', featList: null }, { equipment: list(b.equipment).map(kit) })),
  feats: (feats as Raw[]).map((f) => fill(f, { text: '', level: 0, repeatable: false, abilities: [], abilityPoints: 0, abilityMax: 20 })),
  items: (items as Raw[]).map((i) =>
    fill(
      i,
      { weight: 0, summary: '', contents: [] },
      {
        weapon: i.weapon ? fill(i.weapon as Raw, { versatile: null, properties: [], range: null }) : null,
        armor: i.armor ? fill(i.armor as Raw, { dexCap: null, strength: 0, stealthDisadvantage: false }) : null,
      },
    ),
  ),
  spells: (spells as Raw[]).map((s) => fill(s, { concentration: false, ritual: false, text: '', attack: false, save: null, damage: null })),
}

/** Встроенная галерея портретов (картинки — `/portraits/<id>.webp`). */
export const gallery = portraits as { id: string; name: string }[]

export const ABILITIES: Ability[] = ['str', 'dex', 'con', 'int', 'wis', 'cha']

const byId = <T extends { id: string }>(list: T[]) => new Map(list.map((x) => [x.id, x]))
const classById = byId(srd.classes)
const itemById = byId(srd.items)
const spellById = byId(srd.spells)

export const findSpecies = (id: string) => srd.species.find((x) => x.id === id)
export const findClass = (id: string) => classById.get(id)
export const findBackground = (id: string) => srd.backgrounds.find((x) => x.id === id)
export const findFeat = (id: string) => srd.feats.find((x) => x.id === id)
export const findItem = (id: string) => itemById.get(id)
export const findSpell = (id: string) => spellById.get(id)

/** Заклинание мастера из конструктора магии: карточка и рецепт. */
export interface Homebrew { spell: Srd['spells'][number]; recipe: Record<string, unknown> }

/** Заклинания мастера приходят с сервером: добавить их в справочник, чтобы
 *  их видели лист героя, вики и списки заклинаний класса. */
export function registerHomebrew(list: Homebrew[]) {
  for (const h of list) {
    const i = srd.spells.findIndex((s) => s.id === h.spell.id)
    if (i >= 0) srd.spells[i] = h.spell
    else srd.spells.push(h.spell)
    spellById.set(h.spell.id, h.spell)
  }
}

/** Умения мастера: в бою у них id заклинания, но в списки заклинаний они не входят. */
let featureSpells: string[] = []
export function registerFeatureSpells(list: { id: string; name: string; text: string }[]) {
  for (const id of featureSpells) spellById.delete(id)
  featureSpells = list.map((f) => f.id)
  for (const f of list) {
    spellById.set(f.id, {
      id: f.id, name: f.name, level: 0, school: 'evocation', classes: [], time: '', range: '', components: '', duration: '',
      concentration: false, ritual: false, summary: f.text, text: f.text, attack: false, save: null, damage: null,
    })
  }
}

export const abilityName = (a: Ability) => srd.meta.abilities.find((x) => x.id === a)?.name ?? a
export const abilityShort = (a: Ability) => srd.meta.abilities.find((x) => x.id === a)?.short ?? a
export const skillName = (s: Skill) => srd.meta.skills.find((x) => x.id === s)?.name ?? s
export const schoolName = (id: string) => srd.meta.schools.find((x) => x.id === id)?.name ?? id

/** «+3», «−1». */
export function signed(v: number): string {
  return v >= 0 ? `+${v}` : `−${-v}`
}

export function modifier(score: number): number {
  return Math.floor((score - 10) / 2)
}

/** Заклинания списка класса на кругах `levels`. */
export function classSpells(classId: string, levels: number[]) {
  return srd.spells.filter((s) => levels.includes(s.level) && s.classes.includes(classId))
}

/** «Оружейное мастерство» (SRD 5.2.1): сколько видов оружия осваивает класс на уровне. */
export function masteryPicks(classId: string, level: number): number {
  switch (classId) {
    case 'fighter': return level >= 16 ? 6 : level >= 10 ? 5 : level >= 4 ? 4 : 3
    case 'barbarian': return level >= 10 ? 4 : level >= 4 ? 3 : 2
    case 'paladin': case 'ranger': case 'rogue': return 2
    default: return 0
  }
}

/** Оружие, свойство мастерства которого герой может освоить (то же правило, что у
 *  сервера): им владеет любой класс, а мастерство даёт один из них. */
export function masteryWeapons(classIds: string[]) {
  const own = classIds.map((id) => findClass(id)).filter((c) => !!c)
  const masters = own.filter((c) => masteryPicks(c.id, 1))
  return srd.items.filter((i) => {
    const w = i.weapon
    if (!w) return false
    const prof = own.some((c, n) => (w.martial
      ? (n ? c.multiclass.martial : c.weapons.martial || c.weapons.martialWith.some((p) => w.properties.includes(p)))
      : !n && c.weapons.simple))
    return prof && masters.some((c) => !(c.id === 'barbarian' && w.ranged))
  })
}

/** Самый высокий круг, на который у класса есть ячейки. */
export function topCircle(classId: string, level: number): number {
  const kind = findClass(classId)?.spellcasting?.kind
  if (!kind) return 0
  return kind === 'half' ? Math.ceil(level / 4) : Math.min(kind === 'pact' ? 5 : 9, Math.ceil(level / 2))
}

/** Выбор внутри умений: метамагия, воззвания, божественный порядок. */
export const optionGroups: OptionGroup[] = (options.groups as Raw[]).map((g) =>
  fill(g, { hint: '', needs: '', swap: '', spells: null }, { options: list(g.options).map((o) => fill(o, { level: 0, needs: '' })) }),
)

/** Кто выбирает: этого достаточно, чтобы знать, что ему положено. */
export type OptionHero = Pick<Sheet, 'class' | 'subclass' | 'level' | 'options' | 'cantrips' | 'spells' | 'multi'>

/** Классы героя с их уровнями, первый — первым. */
export function classesOf(h: Pick<Sheet, 'class' | 'subclass' | 'level' | 'multi'>) {
  const more = h.multi ?? []
  const own = h.level - more.reduce((n, m) => n + m.level, 0)
  return [{ class: h.class, subclass: h.subclass, level: own }, ...more.map((m) => ({ class: m.class, subclass: m.subclass, level: m.level }))]
}

/** Заклинания класса у героя: первого — в самом листе, других — у них. */
export function spellsOf(s: Sheet, id: string): { cantrips: string[]; spells: string[] } {
  if (s.class === id) return { cantrips: s.cantrips, spells: s.spells }
  const own = s.multi?.find((m) => m.class === id)
  return { cantrips: own?.cantrips ?? [], spells: own?.spells ?? [] }
}

/** Правка листа: заменить заговоры или заклинания класса. */
export function withSpells(s: Sheet, id: string, kind: 'cantrips' | 'spells', list: string[]): Partial<Sheet> {
  if (s.class === id) return { [kind]: list }
  return { multi: s.multi?.map((m) => (m.class === id ? { ...m, [kind]: list } : m)) }
}

/** Уровень класса у героя; 0 — такого класса нет. */
export const classLevel = (h: Pick<Sheet, 'class' | 'subclass' | 'level' | 'multi'>, id: string) =>
  classesOf(h).find((c) => c.class === id)?.level ?? 0

const optionPicks = (h: OptionHero, group: string) => h.options?.[group] ?? []

/** Сколько вариантов положено герою в группе (то же правило, что у сервера). */
export function optionCount(h: OptionHero, g: OptionGroup): number {
  const [group, option] = g.needs.split(':')
  const own = classesOf(h).find((c) => c.class === g.class && (!g.subclass || g.subclass === c.subclass))
  if (!own) return 0
  if (option && !optionPicks(h, group).includes(option)) return 0
  return Math.max(0, ...g.picks.filter((p) => p.level <= own.level).map((p) => p.count))
}

export interface OptionItem { id: string; name: string; text: string; off?: string }

/** Из чего выбирать сейчас; `off` — почему вариант пока закрыт. */
export function optionItems(h: OptionHero, g: OptionGroup): OptionItem[] {
  const rule = g.spells
  const mine = optionPicks(h, g.id)
  if (rule) {
    const top = topCircle(g.class, classLevel(h, g.class))
    const known = new Set([...h.cantrips, ...h.spells, ...(h.multi ?? []).flatMap((m) => [...m.cantrips, ...m.spells])].filter((id) => !mine.includes(id)))
    // Мастерство и фирменные заклинания берут из книги, остальное — новое.
    const fromBook = g.class === 'wizard'
    return srd.spells
      .filter((s) => s.level >= rule.min && s.level <= rule.max && (s.level < 2 || rule.min === rule.max || s.level <= top)
        && (!rule.ritual || s.ritual) && (!rule.classes.length || rule.classes.some((c) => s.classes.includes(c)))
        && (fromBook || !known.has(s.id)))
      .map((s) => ({ id: s.id, name: s.name, text: s.summary }))
  }
  return g.options
    .filter((o) => o.level <= classLevel(h, g.class))
    .map((o) => ({
      id: o.id, name: o.name, text: o.text,
      off: o.needs && !mine.includes(o.needs) ? `нужно: ${g.options.find((x) => x.id === o.needs)?.name}` : undefined,
    }))
}

/** Чего ещё не хватает: группа и сколько осталось выбрать. */
export function optionsMissing(h: OptionHero): { group: OptionGroup; left: number }[] {
  return optionGroups
    .map((group) => ({ group, left: optionCount(h, group) - optionPicks(h, group.id).length }))
    .filter((x) => x.left > 0)
}

/** Сколько прежних вариантов группы можно заменить сейчас. */
export function optionSwaps(sheet: Sheet, g: OptionGroup, levelled: boolean): number {
  if (levelled) return g.swap === 'level' ? 1 : 0
  if ((g.swap !== 'rest' && g.swap !== 'long') || sheet.resourcesSpent[`swapped:${g.id}`]) return 0
  return g.id.startsWith('tome-') ? 99 : 1
}

/** Виды общего предмета набора: «Лютня», «Флейта»… для «Музыкального инструмента». */
export const variantsOf = (generic: string) => srd.items.filter((i) => i.variantOf === generic)
