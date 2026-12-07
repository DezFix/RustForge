import type { Actor } from '../protocol/Actor'
import type { HeroData } from '../protocol/dnd5e/HeroData'
import type { SystemData } from '../protocol/SystemData'

/** Герой D&D: общая запись персонажа ядра с данными системы. */
export type Character = Actor<HeroData>

/**
 * Запись ядра как герой D&D. Ядро присылает данные системы как JSON,
 * их формат задаёт сервер системы D&D, поэтому здесь только приведение типа.
 */
export function asHero(record: Actor<SystemData>): Character {
  return record as unknown as Character
}
