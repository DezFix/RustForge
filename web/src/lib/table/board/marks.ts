// Временные пометки на доске: линейки, шаблоны областей, пинги, вспышки боя.
import { tr } from '../../i18n/screen'
import { Container, Graphics, Text } from 'pixi.js'
import type { Grid } from '../../protocol/Grid'
import type { BattleVisual } from '../../protocol/dnd5e/BattleVisual'
import type { MapPing } from '../state.svelte'
import { cellCenter, cellDistance, type Pt } from '../grid'
import { SERIF, type BoardCtx } from './views'

export function drawRuler(ctx: BoardCtx, layer: Container, grid: Grid, p: [number, number, number, number], color: string) {
  const a = cellCenter(grid, p[0], p[1])
  const b = cellCenter(grid, p[2], p[3])
  const g = new Graphics()
  // Не тоньше 3 и не мельче 16 экранных пикселей при любом масштабе.
  const k = ctx.scale()
  const cell = ctx.cell()
  const w = Math.max(cell * 0.05, 3 / k)
  g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: w + 3, color: 0x000000, alpha: 0.6 })
  g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: w, color })
  g.circle(a.x, a.y, w * 1.6).fill({ color })
  g.circle(b.x, b.y, w * 1.6).fill({ color })
  const cells = cellDistance(grid, { col: p[0], row: p[1] }, { col: p[2], row: p[3] })
  const label = new Text({
    text: tr(`${cells * grid.feet} фт`),
    style: { fontFamily: SERIF, fontSize: Math.max(cell * 0.3, 16 / k), fill: 0xf0d388, stroke: { color: 0x000000, width: Math.max(4, 4 / k) } },
  })
  label.anchor.set(0.5, 1.2)
  label.position.set(b.x, b.y - Math.max(cell * 0.3, 10 / k))
  layer.addChild(g, label)
}

/** Маршрут перетаскиваемого токена: клетки, через которые он пройдёт (с его
 *  размером), линия хода и длина у конца; недоступная клетка — красным. */
export function drawPath(ctx: BoardCtx, layer: Container, grid: Grid, path: [number, number][], size: number, feet: number, reachable: boolean, to: [number, number]) {
  const g = new Graphics()
  const k = ctx.scale()
  const cell = ctx.cell()
  const w = Math.max(cell * 0.06, 3 / k)
  const gold = 0xe8c574
  const red = 0xc9473b
  const square = grid.kind === 'square' || grid.kind === 'none'
  const mark = (col: number, row: number, color: number, alpha: number) => {
    if (square) {
      g.rect(grid.offsetX + col * grid.size, grid.offsetY + row * grid.size, grid.size, grid.size)
        .fill({ color, alpha }).stroke({ width: Math.max(1, 1.5 / k), color, alpha: 0.7 })
    } else {
      const c = cellCenter(grid, col, row)
      g.circle(c.x, c.y, grid.size * 0.45).fill({ color, alpha }).stroke({ width: Math.max(1, 1.5 / k), color, alpha: 0.7 })
    }
  }
  const style = { fontFamily: SERIF, fontSize: Math.max(cell * 0.3, 16 / k), stroke: { color: 0x000000, width: Math.max(4, 4 / k) } }
  if (!reachable || path.length < 2) {
    for (let dc = 0; dc < size; dc++) for (let dr = 0; dr < size; dr++) mark(to[0] + dc, to[1] + dr, red, 0.28)
    const end = cellCenter(grid, to[0], to[1], size)
    const label = new Text({ text: tr('Не пройти'), style: { ...style, fill: 0xff9a8a } })
    label.anchor.set(0.5, 1.2)
    label.position.set(end.x, end.y - (size * grid.size) / 2)
    layer.addChild(g, label)
    return
  }
  const seen = new Set<string>()
  for (const [col, row] of path.slice(1)) {
    for (let dc = 0; dc < size; dc++) for (let dr = 0; dr < size; dr++) {
      const key = `${col + dc}:${row + dr}`
      if (seen.has(key)) continue
      seen.add(key)
      mark(col + dc, row + dr, gold, 0.16)
    }
  }
  const pts = path.map(([col, row]) => cellCenter(grid, col, row, size))
  for (const [width, color, alpha] of [[w + 3, 0x000000, 0.6], [w, gold, 1]] as const) {
    g.moveTo(pts[0].x, pts[0].y)
    for (const p of pts.slice(1)) g.lineTo(p.x, p.y)
    g.stroke({ width, color, alpha, join: 'round', cap: 'round' })
  }
  const end = pts[pts.length - 1]
  g.circle(end.x, end.y, w * 1.8).fill({ color: gold })
  const label = new Text({ text: tr(`${feet} фт`), style: { ...style, fill: 0xf0d388 } })
  label.anchor.set(0.5, 1.2)
  label.position.set(end.x, end.y - (size * grid.size) / 2)
  layer.addChild(g, label)
}

/** Область заклинания: сфера, куб, цилиндр от точки; конус и линия — с направлением. */
export function drawArea(ctx: BoardCtx, layer: Container, grid: Grid, shape: string, feet: number, label: string, o: Pt, tgt: Pt | null, color: number, more?: [number, number][] | null) {
  // Заклинание из нескольких областей: те же фигуры в других центрах, подпись — у первой.
  for (const [x, y] of more ?? []) {
    const shift = { x: x - o.x, y: y - o.y }
    drawArea(ctx, layer, grid, shape, feet, '', { x, y }, tgt && { x: tgt.x + shift.x, y: tgt.y + shift.y }, color)
  }
  const k = grid.size / Math.max(1, grid.feet)
  const len = feet * k
  const g = new Graphics()
  const fill = { color, alpha: 0.24 }
  const stroke = { width: Math.max(2, 2 / ctx.scale()), color }
  // Оставляем центр свободным для фигур, в том числе на маленьком масштабе.
  const radius = shape === 'cube' ? len / 2 : len
  let labelAt = { x: o.x, y: o.y - radius - 12 / ctx.scale() }
  if (labelAt.y < 12 / ctx.scale()) labelAt.y = o.y + radius + 12 / ctx.scale()
  if (shape === 'sphere' || shape === 'cylinder') g.circle(o.x, o.y, len).fill(fill).stroke(stroke)
  // Стена-кольцо: полоса толщиной в клетку по окружности.
  else if (shape === 'ring') g.circle(o.x, o.y, len).stroke({ width: 5 * k, color, alpha: 0.4 }).circle(o.x, o.y, len).stroke(stroke)
  else if (shape === 'cube') g.rect(o.x - len / 2, o.y - len / 2, len, len).fill(fill).stroke(stroke)
  else {
    const to = tgt && (tgt.x !== o.x || tgt.y !== o.y) ? tgt : { x: o.x + 1, y: o.y }
    const dl = Math.hypot(to.x - o.x, to.y - o.y) || 1
    const dx = (to.x - o.x) / dl
    const dy = (to.y - o.y) / dl
    const half = shape === 'cone' ? len / 2 : (5 * k) / 2
    const ex = o.x + dx * len
    const ey = o.y + dy * len
    if (shape === 'cone') g.poly([o.x, o.y, ex - dy * half, ey + dx * half, ex + dy * half, ey - dx * half]).fill(fill).stroke(stroke)
    else g.poly([o.x - dy * half, o.y + dx * half, ex - dy * half, ey + dx * half, ex + dy * half, ey - dx * half, o.x + dy * half, o.y - dx * half]).fill(fill).stroke(stroke)
    labelAt = { x: o.x + dx * len * 0.5, y: o.y + dy * len * 0.5 }
  }
  const kk = ctx.scale()
  if (!label) {
    layer.addChild(g)
    return
  }
  const text = new Text({
    text: tr(label.endsWith(' фт') ? label : `${label} · ${feet} фт`),
    style: { fontFamily: SERIF, fontSize: Math.max(ctx.cell() * 0.28, 15 / kk), fill: 0xffe0b0, stroke: { color: 0x000000, width: Math.max(4, 4 / kk) } },
  })
  text.anchor.set(0.5)
  text.position.set(labelAt.x, labelAt.y)
  layer.addChild(g, text)
}

export function drawPings(ctx: BoardCtx, g: Graphics, grid: Grid, pings: MapPing[], now: number) {
  g.clear()
  for (const p of pings) {
    const t = (now - p.at) / 1600
    if (t > 1) continue
    const c = cellCenter(grid, p.x, p.y)
    for (const k of [0, 0.35]) {
      const tt = t - k
      if (tt < 0) continue
      g.circle(c.x, c.y, ctx.cell() * (0.2 + tt * 1.4)).stroke({ width: 3, color: p.color, alpha: 1 - tt })
    }
    g.circle(c.x, c.y, ctx.cell() * 0.12).fill({ color: p.color, alpha: 1 - t })
  }
}

/** Полёт снарядов, вспышки областей и отметки попаданий. */
export class BattleEffects {
  readonly #areas = new Map<number, Container>()
  constructor(private readonly ctx: BoardCtx, private readonly layer: Container, private readonly g: Graphics) {}

  tick(grid: Grid, visuals: { id: number; at: number; visual: BattleVisual }[], now: number) {
    const cell = this.ctx.cell()
    const recent = visuals.filter((item) => now - item.at < 1050)
    for (const [id, layer] of this.#areas) {
      if (!recent.some((item) => item.id === id)) {
        layer.destroy({ children: true })
        this.#areas.delete(id)
      }
    }
    const g = this.g
    g.clear()
    for (const { id, at, visual } of recent) {
      const ms = now - at
      const { from, to, area, marks } = visual
      const flight = area ? 210 : 310
      const color = area ? 0xff9146 : 0xffcf78
      if (ms < flight) {
        const p = ms / flight
        const tail = Math.max(0, p - 0.23)
        const [dx, dy] = [to[0] - from[0], to[1] - from[1]]
        const x = from[0] + dx * p
        const y = from[1] + dy * p
        g.moveTo(from[0] + dx * tail, from[1] + dy * tail).lineTo(x, y)
          .stroke({ width: Math.max(2, cell * 0.09), color, alpha: 0.8 })
        g.circle(x, y, Math.max(4, cell * 0.12)).fill(0xffeac8)
        continue
      }
      const p = (ms - flight) / (1050 - flight)
      if (visual.blocked) {
        const radius = Math.max(9, cell * (0.23 + p * 0.29))
        const [x, y] = to
        g.moveTo(x, y - radius).lineTo(x + radius, y).lineTo(x, y + radius).lineTo(x - radius, y).closePath()
          .fill({ color: 0x90cffa, alpha: (1 - p) * 0.28 })
          .stroke({ color: 0xc4ecff, width: 3, alpha: 1 - p })
        continue
      }
      if (area) {
        let layer = this.#areas.get(id)
        if (!layer) {
          layer = new Container()
          drawArea(this.ctx, layer, grid, area.shape, area.feet, area.label, { x: area.x, y: area.y }, { x: area.tx, y: area.ty }, color, area.more)
          this.layer.addChildAt(layer, 0)
          this.#areas.set(id, layer)
        }
        layer.alpha = (1 - p) * (0.75 + 0.25 * Math.cos(p * Math.PI * 4))
      }
      for (const mark of marks) {
        const [x, y] = mark.point
        const radius = cell * (0.25 + 0.48 * p)
        if (!mark.hit && !area) {
          g.moveTo(x - radius, y - radius).lineTo(x + radius, y + radius)
            .moveTo(x + radius, y - radius).lineTo(x - radius, y + radius)
            .stroke({ color: 0xbec9d6, width: 2, alpha: 1 - p })
          continue
        }
        g.circle(x, y, radius).stroke({ width: Math.max(2, cell * 0.06), color: mark.hit ? 0xff6b55 : 0x87dfba, alpha: 1 - p })
        if (mark.hit && p < 0.35) g.circle(x, y, radius * 0.55).fill({ color: 0xffc18a, alpha: (0.35 - p) * 1.5 })
      }
    }
  }
}
