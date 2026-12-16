// X-карта: просьба остановить сцену без имени.
import { confirmAction } from '../../ui/ask.svelte'
import type { TableLink, TableState } from '../state.svelte'

export async function askStop(table: TableState, link: TableLink) {
  if (!(await confirmAction('Попросить остановить сцену? Мастер увидит просьбу, но не узнает, от кого она.', 'Да, остановить'))) return
  link.send({ type: 'xCard' })
  table.flash('Просьба отправлена мастеру без имени.')
}
