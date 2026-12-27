// Свойства, которые мастер выбирает для своего предмета, — те же данные, по
// которым их считает сервер (`systems/dnd5e/content/props.json`).
import raw from '../../../../systems/dnd5e/content/props.json'
import type { ItemProp } from '../protocol/dnd5e/ItemProp'

export const PROPS = (raw as { id: string; name: string; values: { id: string; name: string }[] }[])

/** «Сопротивление урону: холод». */
export function propText(p: ItemProp): string {
  const prop = PROPS.find((x) => x.id === p.prop)
  return `${prop?.name ?? p.prop}: ${prop?.values.find((v) => v.id === p.value)?.name ?? p.value}`
}
