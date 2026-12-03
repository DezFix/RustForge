// Отмена/повтор правок мастера (Ctrl+Z / Ctrl+Y).
// Каждый шаг — пара списков намерений: «вперёд» и «назад». Сервер сохраняет
// каждое изменение сразу, поэтому отдельной кнопки «сохранить» нет.
import type { ClientMsg } from '../protocol/ClientMsg'
import type { TableLink } from './state.svelte'

interface Step { label: string; forward: ClientMsg[]; backward: ClientMsg[] }

const LIMIT = 200

export class History {
  canUndo = $state(false)
  canRedo = $state(false)
  /** Когда последний раз что-то меняли (для «сохранено · 12:41»). */
  savedAt = $state<number | null>(null)

  #undo: Step[] = []
  #redo: Step[] = []
  #link: TableLink

  constructor(link: TableLink) {
    this.#link = link
  }

  /** Выполнить действие и запомнить, как его отменить. */
  do(label: string, forward: ClientMsg[], backward: ClientMsg[]) {
    this.#run(forward)
    this.#undo.push({ label, forward, backward })
    if (this.#undo.length > LIMIT) this.#undo.shift()
    this.#redo = []
    this.#sync()
  }

  /** Изменение без возможности отмены (например, слои) — только отметка о сохранении. */
  touch() {
    this.savedAt = Date.now()
  }

  undo(): string | null {
    const step = this.#undo.pop()
    if (!step) return null
    this.#run(step.backward)
    this.#redo.push(step)
    this.#sync()
    return step.label
  }

  redo(): string | null {
    const step = this.#redo.pop()
    if (!step) return null
    this.#run(step.forward)
    this.#undo.push(step)
    this.#sync()
    return step.label
  }

  /** Сменили сцену — история прежней сцены больше не применима. */
  clear() {
    this.#undo = []
    this.#redo = []
    this.#sync()
  }

  #run(msgs: ClientMsg[]) {
    for (const m of msgs) this.#link.send(m)
    this.savedAt = Date.now()
  }

  #sync() {
    this.canUndo = this.#undo.length > 0
    this.canRedo = this.#redo.length > 0
  }
}
