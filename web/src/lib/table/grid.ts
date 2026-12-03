// Геометрия сетки: квадрат, гексы рядами/колонками, «без сетки» (= квадрат без линий).
// Клетка задаётся целыми (col, row); координаты — пиксели сцены.
import type { Grid } from '../protocol/Grid'

const SQRT3 = Math.sqrt(3)

export interface Pt { x: number; y: number }

/** Центр клетки. Для больших токенов (size > 1) на квадратной сетке — центр квадрата size×size. */
export function cellCenter(g: Grid, col: number, row: number, size = 1): Pt {
  const s = g.size
  switch (g.kind) {
    case 'hexRows': {
      const r = s / SQRT3
      return { x: g.offsetX + s / 2 + col * s + (row & 1 ? s / 2 : 0), y: g.offsetY + r + row * ((s * SQRT3) / 2) }
    }
    case 'hexCols': {
      const r = s / SQRT3
      return { x: g.offsetX + r + col * ((s * SQRT3) / 2), y: g.offsetY + s / 2 + row * s + (col & 1 ? s / 2 : 0) }
    }
    default:
      return { x: g.offsetX + (col + size / 2) * s, y: g.offsetY + (row + size / 2) * s }
  }
}

/** Клетка под точкой. Для больших токенов на квадрате — левая верхняя клетка, если центр в `p`. */
export function cellAt(g: Grid, p: Pt, size = 1): { col: number; row: number } {
  if (g.kind === 'hexRows' || g.kind === 'hexCols') {
    // Оценка + проверка соседей: ближайший центр и есть нужный гекс.
    const s = g.size
    const step = (s * SQRT3) / 2
    const c0 = g.kind === 'hexRows' ? Math.round((p.x - g.offsetX - s / 2) / s) : Math.round((p.x - g.offsetX - s / SQRT3) / step)
    const r0 = g.kind === 'hexRows' ? Math.round((p.y - g.offsetY - s / SQRT3) / step) : Math.round((p.y - g.offsetY - s / 2) / s)
    let best = { col: c0, row: r0 }
    let bestD = Infinity
    for (let dc = -1; dc <= 1; dc++) {
      for (let dr = -1; dr <= 1; dr++) {
        const c = cellCenter(g, c0 + dc, r0 + dr)
        const d = (c.x - p.x) ** 2 + (c.y - p.y) ** 2
        if (d < bestD) {
          bestD = d
          best = { col: c0 + dc, row: r0 + dr }
        }
      }
    }
    return best
  }
  return {
    col: Math.round((p.x - g.offsetX) / g.size - size / 2),
    row: Math.round((p.y - g.offsetY) / g.size - size / 2),
  }
}

/** Расстояние в клетках (5e: по квадрату диагональ = 1 клетка). */
export function cellDistance(g: Grid, a: { col: number; row: number }, b: { col: number; row: number }): number {
  if (g.kind === 'hexRows' || g.kind === 'hexCols') {
    const ca = toCube(g, a.col, a.row)
    const cb = toCube(g, b.col, b.row)
    return Math.max(Math.abs(ca.x - cb.x), Math.abs(ca.y - cb.y), Math.abs(ca.z - cb.z))
  }
  return Math.max(Math.abs(a.col - b.col), Math.abs(a.row - b.row))
}

function toCube(g: Grid, col: number, row: number) {
  if (g.kind === 'hexRows') {
    const x = col - (row - (row & 1)) / 2
    return { x, z: row, y: -x - row }
  }
  const z = row - (col - (col & 1)) / 2
  return { x: col, z, y: -col - z }
}

/** Размер поля сетки в пикселях. */
export function gridExtent(g: Grid): { w: number; h: number } {
  const s = g.size
  switch (g.kind) {
    case 'hexRows':
      return { w: g.offsetX + g.cols * s + s / 2, h: g.offsetY + (g.rows - 1) * ((s * SQRT3) / 2) + (2 * s) / SQRT3 }
    case 'hexCols':
      return { w: g.offsetX + (g.cols - 1) * ((s * SQRT3) / 2) + (2 * s) / SQRT3, h: g.offsetY + g.rows * s + s / 2 }
    default:
      return { w: g.offsetX + g.cols * s, h: g.offsetY + g.rows * s }
  }
}

/** Вершины гекса вокруг центра (для отрисовки). */
export function hexCorners(g: Grid, c: Pt): Pt[] {
  const r = g.size / SQRT3
  const start = g.kind === 'hexRows' ? -90 : 0
  return Array.from({ length: 6 }, (_, i) => {
    const a = ((start + 60 * i) * Math.PI) / 180
    return { x: c.x + r * Math.cos(a), y: c.y + r * Math.sin(a) }
  })
}

/** Подогнать число клеток под картинку (зеркало `fit_cells` на сервере). */
export function fitCells(g: Grid, w: number, h: number): Grid {
  const step = (g.size * SQRT3) / 2
  const [dx, dy] = g.kind === 'hexRows' ? [g.size, step] : g.kind === 'hexCols' ? [step, g.size] : [g.size, g.size]
  const clamp = (v: number) => Math.min(300, Math.max(1, Math.ceil(v)))
  return { ...g, cols: clamp((w - g.offsetX) / dx), rows: clamp((h - g.offsetY) / dy) }
}
