import { findSpell } from '../hero/srd'

const illustrations = import.meta.glob<string>('../../../../systems/dnd5e/content/images/*.webp', {
  eager: true,
  query: '?url',
  import: 'default',
})

const galleryPortraits = new Map([
  ['species/dragonborn', 'dragonborn-red'],
  ['species/gnome', 'gnome-tinker'],
  ['species/goliath', 'goliath'],
  ['species/halfling', 'halfling-rogue'],
  ['species/orc', 'orc-barbarian'],
  ['class/barbarian', 'orc-barbarian'],
  ['class/bard', 'bard'],
  ['class/druid', 'druid'],
  ['class/monk', 'monk'],
  ['class/paladin', 'paladin'],
  ['class/ranger', 'hooded-ranger'],
  ['class/sorcerer', 'sorceress'],
  ['class/warlock', 'tiefling-warlock'],
])

const illustration = (name: string): string | undefined =>
  illustrations[`../../../../systems/dnd5e/content/images/${name}.webp`]

export function wikiArtUrl(id: string): string | undefined {
  const exact = illustration(id.replace('/', '__'))
  if (exact) return exact
  const portrait = galleryPortraits.get(id)
  if (portrait) return `/portraits/${portrait}.webp`
  if (id.startsWith('spell/')) {
    const spell = findSpell(id.slice('spell/'.length))
    if (spell) return illustration(`school__${spell.school}`)
  }
}

export function itemArticleId(item: string | null | undefined): string | undefined {
  if (!item) return
  return item.includes('/') ? item : `item/${item}`
}
