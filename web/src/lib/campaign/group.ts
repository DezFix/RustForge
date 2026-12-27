import type { MonsterToken } from '../protocol/MonsterToken'
import type { TokenDraft } from '../protocol/TokenDraft'

/** Группа существ квадратом вокруг клетки; скрыта от игроков. */
export function gathered(group: MonsterToken[], col: number, row: number): TokenDraft[] {
  const step = Math.max(1, ...group.map((t) => t.size))
  const side = Math.ceil(Math.sqrt(group.length))
  return group.map((t, i) => ({
    name: t.name, size: t.size, color: t.color, owner: null, hidden: true, character: null,
    col: col + ((i % side) - Math.floor(side / 2)) * step,
    row: row + (Math.floor(i / side) - Math.floor(side / 2)) * step,
    resources: { hp: { current: t.hp, max: t.hp, temp: 0 } }, bars: ['hp'], conditions: [], stat: t.stat,
  }))
}
