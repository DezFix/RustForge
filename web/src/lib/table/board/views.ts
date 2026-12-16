// Общие помощники слоёв: контейнер на каждую сущность, пересоздание по ключу.
import { Container, type FederatedPointerEvent, type Texture } from 'pixi.js'

export interface View {
  root: Container
  key: string
  /** Токен уже стоял на доске: дальше он не появляется, а идёт. */
  seen?: boolean
  /** Клетка, где токен стоял в прошлый раз. */
  cell?: { col: number; row: number }
  art?: Promise<Texture | null> | null
  kneeling?: boolean
  fallStarted?: number
}

export function ensure(map: Map<string, View>, layer: Container, id: string, down: (e: FederatedPointerEvent) => void): View {
  let v = map.get(id)
  if (!v) {
    v = { root: new Container(), key: '' }
    v.root.eventMode = 'static'
    v.root.on('pointerdown', down)
    layer.addChild(v.root)
    map.set(id, v)
  }
  return v
}

export function prune(map: Map<string, View>, seen: Set<string>) {
  for (const [id, v] of map) {
    if (!seen.has(id)) {
      v.root.destroy({ children: true })
      map.delete(id)
    }
  }
}

export function clear(root: Container) {
  root.removeChildren().forEach((c) => c.destroy({ children: true }))
}

/** Размеры и масштаб доски, нужные слоям при рисовании. */
export interface BoardCtx {
  /** Сторона клетки в пикселях сцены. */
  cell(): number
  /** Футов в клетке. */
  feet(): number
  /** Масштаб мира (для толщины линий в экранных пикселях). */
  scale(): number
  editing(): boolean
  /** Параметр ядра «Имена под токенами». */
  names(): boolean
}

export const SERIF = 'Palatino Linotype, Book Antiqua, Georgia, serif'
export const SANS = 'Segoe UI, sans-serif'
export const BRASS = 0xe8c574
export const IRON = 0xa83a2c
export const CYAN = 0x66c6dd
export const ACCENT = 0xff6400
