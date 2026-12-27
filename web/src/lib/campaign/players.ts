import type { TableState } from '../table/state.svelte'

/** Игроки мира с их героями: «Аня · Лира». */
export function playersOf(table: TableState): { id: string; name: string; label: string }[] {
  return table.roster.map((p) => {
    const heroes = table.heroes.filter((h) => h.owner === p.id && !h.draft).map((h) => h.name)
    return { id: p.id, name: p.name, label: [p.name, ...heroes].join(' · ') }
  })
}

/** Кому показано: пусто — всем игрокам. */
export function shownTo(table: TableState, to: string[]): string {
  return to.length ? `Открыто у: ${to.map((id) => table.playerName(id)).join(', ')}.` : 'Открыто у всех игроков.'
}
