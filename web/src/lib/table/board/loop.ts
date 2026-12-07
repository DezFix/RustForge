// Один общий цикл анимаций доски: все слои (пинги, бой, шаги токенов, мерцание
// огня, погода, HUD) получают кадр отсюда, а не заводят свои таймеры.
import type { Ticker } from 'pixi.js'

export type FrameTask = (now: number) => void

export class BoardLoop {
  #tasks = new Map<string, FrameTask>()
  #ticker: Ticker | null = null
  readonly #frame = () => {
    const now = performance.now()
    for (const task of this.#tasks.values()) task(now)
  }

  add(name: string, task: FrameTask) {
    this.#tasks.set(name, task)
  }

  remove(name: string) {
    this.#tasks.delete(name)
  }

  attach(ticker: Ticker) {
    this.#ticker = ticker
    ticker.add(this.#frame)
  }

  detach() {
    this.#ticker?.remove(this.#frame)
    this.#ticker = null
    this.#tasks.clear()
  }
}
