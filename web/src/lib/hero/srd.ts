// Контент правил SRD 5.2 — те же файлы `systems/dnd5e/content/srd`, что вшиты в сервер.
// Сервер по ним проверяет выбор и считает лист; интерфейс — показывает варианты.
import meta from '../../../../systems/dnd5e/content/srd/meta.json'
import species from '../../../../systems/dnd5e/content/srd/species.json'
import classes from '../../../../systems/dnd5e/content/srd/classes.json'
import backgrounds from '../../../../systems/dnd5e/content/srd/backgrounds.json'
import feats from '../../../../systems/dnd5e/content/srd/feats.json'
import items from '../../../../systems/dnd5e/content/srd/items.json'
import spells from '../../../../systems/dnd5e/content/srd/spells.json'
import portraits from '../../../../systems/dnd5e/content/portraits.json'
import type { Ability } from '../protocol/dnd5e/Ability'
import type { Skill } from '../protocol/dnd5e/Skill'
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
const speciesById = byId(srd.species)
const classById = byId(srd.classes)
const backgroundById = byId(srd.backgrounds)
const featById = byId(srd.feats)
const itemById = byId(srd.items)
const spellById = byId(srd.spells)

export const findSpecies = (id: string) => speciesById.get(id)
export const findClass = (id: string) => classById.get(id)
export const findBackground = (id: string) => backgroundById.get(id)
export const findFeat = (id: string) => featById.get(id)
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

/** Оружие, свойство мастерства которого класс может освоить (то же правило, что у сервера). */
export function masteryWeapons(classId: string) {
  const cl = findClass(classId)
  if (!cl || !masteryPicks(classId, 1)) return []
  return srd.items.filter((i) => {
    const w = i.weapon
    if (!w) return false
    const prof = w.martial ? cl.weapons.martial || cl.weapons.martialWith.some((p) => w.properties.includes(p)) : cl.weapons.simple
    return prof && !(classId === 'barbarian' && w.ranged)
  })
}

/** Виды общего предмета набора: «Лютня», «Флейта»… для «Музыкального инструмента». */
export const variantsOf = (generic: string) => srd.items.filter((i) => i.variantOf === generic)
