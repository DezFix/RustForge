// Типы существ D&D 5e (SRD 5.2.1) — те же, что в правилах на сервере.
import type { CreatureType } from '../protocol/dnd5e/CreatureType'

export const CREATURE_TYPES: Record<CreatureType, string> = {
  aberration: 'Аберрация', beast: 'Зверь', celestial: 'Небожитель', construct: 'Конструкт', dragon: 'Дракон',
  elemental: 'Элементаль', fey: 'Фея', fiend: 'Исчадие', giant: 'Великан', humanoid: 'Гуманоид',
  monstrosity: 'Чудовище', ooze: 'Слизь', plant: 'Растение', undead: 'Нежить',
}
export const CREATURE_LIST = Object.entries(CREATURE_TYPES) as [CreatureType, string][]
