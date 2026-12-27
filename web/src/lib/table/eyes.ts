// «Глазами героя»: стол мастера, который вселился в героя игрока. Сцену (токены,
// туман, свет, двери) берём из присланного сервером вида героя, остальное — из
// обычного состояния. Доска получает такой стол вместо настоящего и рисует
// ровно то, что видел бы герой; переключение обзора — без запросов к серверу.
import { summonOf } from '../economy/data'
import type { Note } from '../protocol/Note'
import type { SceneContent } from '../protocol/SceneContent'
import type { Token } from '../protocol/Token'
import type { TableState } from './state.svelte'

const SCENE = new Set<string | symbol>(['scene', 'tokens', 'objects', 'walls', 'lights', 'vision', 'mechanisms', 'zones', 'traps', 'drawings'])
const NO_NOTES: Note[] = []

/** `hero` — id героя, чьими глазами смотрим сейчас; `null` — обычный обзор. */
export function throughEyes(table: TableState, hero: () => string | null): TableState {
  return new Proxy(table, {
    get(target, key) {
      const id = hero()
      if (id && target.eyes) {
        if (SCENE.has(key)) return target.eyes[key as keyof SceneContent]
        if (key === 'notes') return NO_NOTES
        if (key === 'me') return target.me && { ...target.me, isMaster: false }
        // Двигаем только самого героя и тех, кого он призвал.
        const own = (t: Token) => t.character === id || summonOf(t)?.hero === id
        if (key === 'canMove') return (t: Token) => own(t) && target.canMove(t)
        if (key === 'canWalk') return (t: Token) => own(t) && target.canWalk(t)
      }
      // Поля и методы класса работают только на самом объекте.
      const value: unknown = Reflect.get(target, key, target)
      return typeof value === 'function' ? value.bind(target) : value
    },
    set: (target, key, value) => Reflect.set(target, key, value, target),
  })
}
