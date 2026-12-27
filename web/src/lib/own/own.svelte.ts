// Своё содержимое мастера: подписи блоков, текст умения для игрока, справочник.
import type { Ability } from '../protocol/dnd5e/Ability'
import type { BonusTo } from '../protocol/dnd5e/BonusTo'
import type { OwnBlock } from '../protocol/dnd5e/OwnBlock'
import type { OwnBonus } from '../protocol/dnd5e/OwnBonus'
import type { OwnContent } from '../protocol/dnd5e/OwnContent'
import type { OwnFeature } from '../protocol/dnd5e/OwnFeature'
import type { OwnKind } from '../protocol/dnd5e/OwnKind'
import type { OwnWhen } from '../protocol/dnd5e/OwnWhen'
import type { Srd } from '../protocol/dnd5e/Srd'
import { CONDITIONS } from '../table/conditions'
import type { Character } from '../hero/character'
import { abilityName, findBackground, findClass, findSpell, registerFeatureSpells, signed, skillName, srd } from '../hero/srd'

export const KINDS: [OwnKind, string][] = [['subclass', 'Подкласс'], ['species', 'Вид'], ['background', 'Предыстория'], ['feat', 'Черта']]
export const WHEN: [OwnWhen, string][] = [['action', 'Действие'], ['bonus', 'Бонусное'], ['reaction', 'Реакция'], ['always', 'Всегда']]
export const DICE = [4, 6, 8, 10, 12]
export const DAMAGE: [string, string][] = [['огн', 'огонь'], ['холод', 'холод'], ['электр', 'электричество'], ['зву', 'звук'], ['кислот', 'кислота'], ['яд', 'яд'], ['силов', 'силовое поле'], ['излучен', 'излучение'], ['некрот', 'некротическая энергия'], ['псих', 'психическая энергия'], ['колющ', 'колющий'], ['дробящ', 'дробящий'], ['рубящ', 'рубящий']]
export const damageName = (k: string) => DAMAGE.find(([id]) => id === k)?.[1] ?? k
/** Сроки состояний и бонусов в раундах. */
export const ROUNDS: [number, string][] = [[1, '1 раунд'], [10, '1 минута'], [100, '10 минут'], [600, '1 час']]
export const ARMOR: [string, string][] = [['light', 'лёгкие доспехи'], ['medium', 'средние доспехи'], ['heavy', 'тяжёлые доспехи'], ['shield', 'щиты']]
const ABILITY_OF: Record<Ability, string> = { str: 'Силы', dex: 'Ловкости', con: 'Телосложения', int: 'Интеллекта', wis: 'Мудрости', cha: 'Харизмы' }

type Kind = OwnBlock['kind']
export const BLOCKS: [Kind, string][] = [['damage', 'Урон'], ['heal', 'Лечение'], ['save', 'Спасбросок'], ['condition', 'Состояние'], ['bonus', 'Бонус к броску'], ['spell', 'Дать заклинание'], ['prof', 'Владение'], ['text', 'Только текст']]
export const blockName = (k: Kind) => BLOCKS.find(([id]) => id === k)?.[1] ?? k
/** «Всегда» не бьёт и не лечит: у него нет момента, когда это случается. */
export const blocksFor = (when: OwnWhen) => (when === 'always' ? BLOCKS.filter(([k]) => ['bonus', 'spell', 'prof', 'text'].includes(k)) : BLOCKS)

const PASSIVE: BonusTo[] = ['ac', 'saves', 'speed', 'skill', 'resist', 'initiative', 'hp', 'darkvision']
const BONUSES: [BonusTo, string][] = [
  ['ac', 'КЗ'], ['saves', 'все спасброски'], ['saveDie', 'кость к спасброскам'], ['saveEdge', 'преимущество на спасброски'],
  ['attackEdge', 'преимущество на атаки'], ['checkEdge', 'преимущество на проверки'], ['weapon', 'атака и урон оружием'], ['weaponDie', 'лишний урон оружием'],
  ['speed', 'скорость'], ['skill', 'навык'], ['resist', 'сопротивление урону'], ['initiative', 'инициатива'], ['hp', 'хиты за уровень'], ['darkvision', 'тёмное зрение'],
]
export const bonusesFor = (when: OwnWhen) =>
  BONUSES.filter(([k]) => (when === 'always' ? PASSIVE.includes(k) : !['initiative', 'hp', 'darkvision'].includes(k)))

/** Какие поля нужны бонусу. */
export const bonusNeeds = (to: BonusTo) => ({
  value: ['ac', 'saves', 'weapon', 'speed', 'skill', 'initiative', 'hp', 'darkvision'].includes(to),
  die: to === 'saveDie' || to === 'weaponDie',
  ability: to === 'saveEdge' || to === 'checkEdge',
  skill: to === 'skill',
  damage: to === 'weaponDie' || to === 'resist',
})

export function bonusValues(to: BonusTo): number[] {
  switch (to) {
    case 'speed': return [-10, 5, 10, 15, 20, 30]
    case 'darkvision': return [30, 60, 90, 120]
    case 'hp': return [1, 2, 3]
    default: return [-2, -1, 1, 2, 3, 4, 5]
  }
}

/** Бонус с понятными начальными значениями: сменился вид — старые числа не годятся. */
export const newBonus = (to: BonusTo): OwnBonus => ({
  to, value: bonusNeeds(to).value ? (to === 'speed' ? 10 : to === 'darkvision' ? 60 : 1) : 0, die: bonusNeeds(to).die ? 4 : 0,
  ability: null, skill: to === 'skill' ? 'perception' : null, type: bonusNeeds(to).damage ? 'огн' : '',
})

export function newBlock(kind: Kind, when: OwnWhen): OwnBlock {
  switch (kind) {
    case 'damage': return { kind, count: 2, die: 8, type: 'излучен', modifier: false }
    case 'heal': return { kind, count: 1, die: 8, modifier: true }
    case 'save': return { kind, ability: 'con', half: true }
    case 'condition': return { kind, id: 'blinded', repeat: false }
    case 'bonus': return { kind, ...newBonus(when === 'always' ? 'skill' : 'ac') }
    case 'spell': return { kind, id: 'light' }
    case 'prof': return { kind, what: { kind: 'skill', skill: 'perception' } }
    case 'text': return { kind, text: '' }
  }
}

export const newFeature = (level: number): OwnFeature => ({
  id: '', name: '', level, text: '', when: 'action', uses: 'prof', short: false, ability: null, aim: 'one', range: 60, radius: 20, rounds: 1, blocks: [],
})

export const newContent = (kind: OwnKind, id: string): OwnContent => ({
  id: `own-${id}`, kind, name: '', text: '', open: false, class: kind === 'subclass' ? 'cleric' : '',
  sizes: ['medium'], speed: 30, darkvision: 0,
  abilities: kind === 'background' ? ['str', 'dex', 'con'] : [], skills: kind === 'background' ? ['athletics', 'perception'] : [],
  feat: kind === 'background' ? 'alert' : '', featList: '', tool: '', general: false, features: [],
})

/** Уровни, на которых класс даёт умения подкласса: как у подкласса SRD. */
export function subclassLevels(classId: string): number[] {
  const srdOwn = findClass(classId)?.subclasses.find((s) => !isOwn(s.id))
  return [...new Set(srdOwn?.features.map((f) => f.level) ?? [])].sort((a, b) => a - b)
}
export const levelsOf = (c: OwnContent) => (c.kind === 'subclass' ? subclassLevels(c.class) : c.kind === 'species' ? [1, 3, 5] : [0])

function bonusText(b: OwnBonus): string {
  const of = b.ability ? ` ${ABILITY_OF[b.ability]}` : ''
  switch (b.to) {
    case 'ac': return `${signed(b.value)} к КЗ`
    case 'saves': return `${signed(b.value)} ко всем спасброскам`
    case 'saveDie': return `1к${b.die} к спасброскам`
    case 'saveEdge': return `преимущество на ${of ? `спасброски${of}` : 'все спасброски'}`
    case 'attackEdge': return 'преимущество на атаки'
    case 'checkEdge': return `преимущество на ${of ? `проверки${of}` : 'все проверки'}`
    case 'weapon': return `${signed(b.value)} к атаке и урону оружием`
    case 'weaponDie': return `ещё 1к${b.die} урона оружием (${damageName(b.type)})`
    case 'speed': return `${signed(b.value)} фт к скорости`
    case 'skill': return `${signed(b.value)} к навыку «${b.skill ? skillName(b.skill) : '—'}»`
    case 'resist': return `сопротивление урону (${damageName(b.type)})`
    case 'initiative': return `${signed(b.value)} к инициативе`
    case 'hp': return `${signed(b.value)} к хитам за каждый уровень`
    case 'darkvision': return `тёмное зрение ${b.value} фт`
  }
}

/** Характеристика умения; пусто — по классу. */
export function abilityOf(f: OwnFeature, c: OwnContent): Ability {
  const cl = findClass(c.class)
  return f.ability ?? cl?.spellcasting?.ability ?? cl?.primary[0] ?? 'con'
}

/** Одна строка о блоке: в списке блоков и в тексте для игрока. */
export function blockText(b: OwnBlock, f: OwnFeature, c: OwnContent): string {
  const plus = (on: boolean) => (on ? ` + ${abilityName(abilityOf(f, c))}` : '')
  switch (b.kind) {
    case 'damage': return `${b.count}к${b.die}${plus(b.modifier)} урона (${damageName(b.type)})`
    case 'heal': return `лечит ${b.count}к${b.die}${plus(b.modifier)} хитов`
    case 'save': return `спасбросок ${ABILITY_OF[b.ability]} против СЛ умения, при успехе ${b.half ? 'половина урона' : 'ничего'}`
    case 'condition': {
      const name = CONDITIONS.find((x) => x.id === b.id)?.name ?? b.id
      return `«${name}» на срок: ${ROUNDS.find(([n]) => n === f.rounds)?.[1] ?? `${f.rounds} раундов`}${b.repeat ? ', в конце хода новый спасбросок' : ''}`
    }
    case 'bonus': return `${bonusText(b)}${f.when === 'always' ? '' : ` на срок: ${ROUNDS.find(([n]) => n === f.rounds)?.[1]}`}`
    case 'spell': return `«${findSpell(b.id)?.name ?? b.id}» всегда подготовлено${findSpell(b.id)?.level && !findClass(c.class)?.spellcasting ? ', раз в долгий отдых — без ячейки' : ''}`
    case 'prof': {
      const w = b.what
      return `владение: ${w.kind === 'skill' ? skillName(w.skill) : w.kind === 'save' ? `спасброски ${ABILITY_OF[w.ability]}` : w.kind === 'armor' ? ARMOR.find(([k]) => k === w.armor)?.[1] : w.kind === 'martial' ? 'воинское оружие' : w.name || 'инструмент'}`
    }
    case 'text': return b.text.trim() || 'текст ещё не написан'
  }
}

/** Умение действует на кого-то: спрашиваем цель, дальность и срок. */
export const aims = (f: OwnFeature) => f.when !== 'always' && f.blocks.some((b) => ['damage', 'heal', 'save', 'condition', 'bonus'].includes(b.kind))
export const lasts = (f: OwnFeature) => f.when !== 'always' && f.blocks.some((b) => b.kind === 'condition' || b.kind === 'bonus')
export const usesAbility = (f: OwnFeature) => f.blocks.some((b) => b.kind === 'save' || b.kind === 'spell' || ((b.kind === 'damage' || b.kind === 'heal') && b.modifier))

/** Что прочтёт игрок. */
export function featureText(f: OwnFeature, c: OwnContent): string {
  const out: string[] = []
  const when = { action: 'Действие', bonus: 'Бонусное действие', reaction: 'Реакция', always: '' }[f.when]
  const reach = f.range <= 5 ? 'касанием' : `в пределах ${f.range} фт`
  const aim = { caster: 'на себя', one: `одно существо ${reach}`, three: `до трёх существ ${reach}`, sphere: `все в сфере радиусом ${f.radius} фт ${reach}` }[f.aim]
  if (when) out.push(aims(f) ? `${when}: ${aim}` : when)
  // Сначала спасбросок: от него зависит остальное.
  const order = [...f.blocks].sort((a, b) => Number(b.kind === 'save') - Number(a.kind === 'save'))
  for (const b of order) {
    const t = blockText(b, f, c)
    out.push(t[0].toUpperCase() + t.slice(1).replace(/[.\s]+$/, ''))
  }
  if (!f.blocks.length) out.push('Пока ничего не делает')
  if (f.when !== 'always' && f.uses !== 'free')
    out.push(`Запас: ${{ prof: 'бонус мастерства', one: '1', two: '2' }[f.uses]}, восстанавливает ${f.short ? 'короткий' : 'долгий'} отдых`)
  return `${out.join('. ')}.`
}

/** Короткая подпись умения в списке. */
export const featureNote = (f: OwnFeature) =>
  [WHEN.find(([k]) => k === f.when)?.[1].toLowerCase(), ...new Set(f.blocks.map((b) => blockName(b.kind).toLowerCase()))].join(', ') || 'ещё не заполнено'

// --- Справочник ---

export const isOwn = (id: string) => id.startsWith('own-')
/** Живой: открыли запись — она сразу появляется в открытом мастере героя. */
let known = $state.raw(new Map<string, OwnContent>())
/** Готовое и открытое предлагают всем; черновик остаётся только у тех, кто его уже взял. */
export const offered = (id: string, current?: string) => !isOwn(id) || id === current || !!known.get(id)?.open

/** Список с сервера заменяет прежний: справочник снова SRD плюс своё. */
export function registerOwn(list: OwnContent[]) {
  known = new Map(list.map((c) => [c.id, c]))
  const of = (kind: OwnKind) => list.filter((c) => c.kind === kind)
  const swap = <T extends { id: string }>(all: T[], own: T[]) => {
    const kept = all.filter((x) => !isOwn(x.id))
    all.splice(0, all.length, ...kept, ...own)
  }
  const features = (c: OwnContent) => c.features.map(({ level, name, text }) => ({ level, name, text }))
  for (const cl of srd.classes) {
    swap(cl.subclasses, of('subclass').filter((c) => c.class === cl.id)
      .map((c) => ({ id: c.id, name: c.name, summary: c.text, features: features(c), unarmored: null, hpPerLevel: 0, skills: 0 })))
  }
  swap(srd.species, of('species').map((c): Srd['species'][number] => ({
    id: c.id, name: c.name, summary: c.text, text: '', sizes: c.sizes, speed: c.speed, darkvision: c.darkvision,
    traits: features(c).map((f) => ({ name: f.name, text: f.level > 1 ? `С ${f.level} уровня. ${f.text}` : f.text, resist: [] })),
    lineageLabel: '', lineages: [], skillChoice: null, originFeat: false, hpPerLevel: 0,
  })))
  swap(srd.backgrounds, of('background').map((c): Srd['backgrounds'][number] => ({
    id: c.id, name: c.name, summary: c.text, text: '', abilities: c.abilities, feat: c.feat, featList: c.featList || null,
    skills: c.skills, tool: c.tool, equipment: [{ label: 'А', items: [], gold: 50 }],
  })))
  swap(srd.feats, of('feat').map((c): Srd['feats'][number] => ({
    id: c.id, name: c.name, category: c.general ? 'general' : 'origin', summary: [c.text, ...c.features.map((f) => `${f.name}. ${f.text}`)].join(' ').trim(), text: '',
    level: c.general ? 4 : 0, repeatable: false, abilities: c.abilities, abilityPoints: c.abilities.length ? 1 : 0, abilityMax: 20,
  })))
  // Названия эффектов на токенах: умение в бою живёт под своим id.
  registerFeatureSpells(list.flatMap((c) => c.features.map((f) => ({ id: `${c.id}-${f.id}`, name: f.name, text: f.text }))))
}

/** Герои, у которых есть эта запись. */
export function usersOf(id: string, heroes: Character[]): Character[] {
  return heroes.filter((h) => {
    const s = h.sheet
    return !!s && [s.subclass, s.species, s.background, findBackground(s.background)?.feat, ...(s.multi ?? []).map((m) => m.subclass), ...s.feats.map((f) => f.feat)].includes(id)
  })
}
