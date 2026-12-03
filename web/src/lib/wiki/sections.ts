import type { IconName } from '../ui/Icon.svelte'
import type { WikiSection } from '../protocol/WikiSection'

export const SECTIONS: { id: WikiSection; name: string; icon: IconName }[] = [
  { id: 'rules', name: 'Правила', icon: 'scroll' },
  { id: 'conditions', name: 'Состояния', icon: 'eye' },
  { id: 'species', name: 'Виды', icon: 'users' },
  { id: 'classes', name: 'Классы', icon: 'swords' },
  { id: 'backgrounds', name: 'Предыстории', icon: 'book' },
  { id: 'feats', name: 'Черты', icon: 'star' },
  { id: 'spells', name: 'Заклинания', icon: 'sparkle' },
  { id: 'equipment', name: 'Снаряжение', icon: 'sword' },
  { id: 'magicItems', name: 'Чудесные предметы', icon: 'flame' },
  { id: 'monsters', name: 'Бестиарий', icon: 'token' },
]

export const WORLD_SECTIONS: { id: WikiSection; name: string; icon: IconName }[] = [
  { id: 'places', name: 'Места', icon: 'map' },
  { id: 'people', name: 'Лица', icon: 'users' },
  { id: 'plot', name: 'Сюжет', icon: 'quill' },
  { id: 'homebrew', name: 'Своё (homebrew)', icon: 'hourglass' },
]

export const sectionName = (id: WikiSection) => [...SECTIONS, ...WORLD_SECTIONS].find((s) => s.id === id)?.name ?? id
