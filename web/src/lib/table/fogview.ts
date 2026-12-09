// Туман и тьма поверх карты: два холста, которые доска показывает спрайтами.
// Всё, что видно игрокам, сервер уже посчитал (VisionView); здесь только рисуем.
import type { Grid } from '../protocol/Grid'
import type { Lighting } from '../protocol/Lighting'
import type { LitArea } from '../protocol/LitArea'
import type { VisionView } from '../protocol/VisionView'
import { cellCenter, hexCorners } from './grid'

/** Больше этого холсты не делаем: туман мягкий, детали не нужны. */
const MAX_SIDE = 2048

export interface FogInput {
  /** Размер сцены, пиксели. */
  w: number
  h: number
  grid: Grid
  lighting: Lighting
  vision: VisionView
  /** Мастер видит туман и тьму полупрозрачными. */
  master: boolean
  /** Время для мерцания света, секунды. */
  flicker?: number
  visualDarkness?: number
}

export class FogView {
  /** Тьма и зрение. */
  readonly dark = document.createElement('canvas')
  /** Туман войны. */
  readonly fog = document.createElement('canvas')
  /** Масштаб холстов относительно сцены. */
  scale = 1
  #tmp = document.createElement('canvas')
  #clouds: HTMLCanvasElement | null = null

  render(o: FogInput): { dark: boolean; fog: boolean } {
    const k = Math.min(1, MAX_SIDE / Math.max(o.w, o.h, 1))
    this.scale = k
    const cw = Math.max(1, Math.ceil(o.w * k))
    const ch = Math.max(1, Math.ceil(o.h * k))
    for (const c of [this.dark, this.fog, this.#tmp]) {
      if (c.width !== cw || c.height !== ch) {
        c.width = cw
        c.height = ch
      }
    }
    const dark = this.#renderDark(o, k)
    const fog = o.lighting.fog && this.#renderFog(o, k)
    return { dark, fog }
  }

  #renderDark(o: FogInput, k: number): boolean {
    const ctx = this.dark.getContext('2d')!
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.globalCompositeOperation = 'source-over'
    ctx.filter = 'none'
    ctx.clearRect(0, 0, this.dark.width, this.dark.height)
    const { vision, darkness } = o.lighting
    // Насколько темно там, где не видно: игрокам — почти черно, мастеру — полупрозрачно.
    const visualDarkness = o.visualDarkness ?? darkness
    if (!vision && visualDarkness <= 0.01) return false
    const alpha = vision ? (o.master ? 0.4 : 0.86) : visualDarkness * (o.master ? 0.55 : 0.92)
    ctx.fillStyle = `rgba(5, 4, 10, ${alpha})`
    ctx.fillRect(0, 0, this.dark.width, this.dark.height)
    ctx.globalCompositeOperation = 'destination-out'
    const explored = o.vision.explored ?? []
    if (vision && !o.master && explored.length > 0) {
      // Память тумана: где уже были, карта видна сквозь полумрак, но без токенов.
      ctx.setTransform(k, 0, 0, k, 0, 0)
      ctx.filter = `blur(${Math.max(1, o.grid.size * k * 0.12)}px)`
      ctx.globalAlpha = 0.45
      ctx.fillStyle = '#fff'
      ctx.beginPath()
      for (const [col, row] of explored) cellPath(ctx, o.grid, col, row)
      ctx.fill()
      ctx.globalAlpha = 1
      ctx.filter = 'none'
      ctx.setTransform(1, 0, 0, 1, 0, 0)
    }
    if (vision) {
      const isDark = darkness >= 0.5
      for (const eye of o.vision.eyes) {
        // Что видит этот глаз: в темноте — свет и тёмное зрение, иначе всё до стен.
        const t = this.#tmp.getContext('2d')!
        t.setTransform(1, 0, 0, 1, 0, 0)
        t.globalCompositeOperation = 'source-over'
        t.clearRect(0, 0, this.#tmp.width, this.#tmp.height)
        t.setTransform(k, 0, 0, k, 0, 0)
        if (isDark) {
          if (eye.darkvision > 0) {
            t.fillStyle = 'rgba(255,255,255,0.8)'
            t.beginPath()
            t.arc(eye.x, eye.y, eye.darkvision, 0, Math.PI * 2)
            t.fill()
          }
          for (const l of o.vision.lights) fillLight(t, l, o.flicker ?? 0)
        } else {
          t.fillStyle = '#fff'
          t.fillRect(0, 0, o.w, o.h)
        }
        t.globalCompositeOperation = 'destination-in'
        t.fillStyle = '#fff'
        polyPath(t, eye.poly)
        t.fill()
        ctx.drawImage(this.#tmp, 0, 0)
        if (eye.truesight > 0) {
          ctx.fillStyle = '#fff'
          ctx.beginPath()
          ctx.arc(eye.x * k, eye.y * k, eye.truesight * k, 0, 2 * Math.PI)
          ctx.fill()
        }
      }
    } else {
      ctx.setTransform(k, 0, 0, k, 0, 0)
      for (const l of o.vision.lights) fillLight(ctx, l, o.flicker ?? 0)
    }
    // Тёплый оттенок света — только там, где видно (под тьмой его не разглядеть).
    ctx.filter = 'none'
    ctx.setTransform(k, 0, 0, k, 0, 0)
    ctx.globalCompositeOperation = 'destination-over'
    for (const l of o.vision.lights) {
      ctx.globalAlpha = 0.1
      ctx.fillStyle = l.color
      polyPath(ctx, l.poly)
      ctx.fill()
    }
    ctx.globalAlpha = 1
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    return true
  }

  #renderFog(o: FogInput, k: number): boolean {
    const ctx = this.fog.getContext('2d')!
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.globalCompositeOperation = 'source-over'
    ctx.filter = 'none'
    ctx.clearRect(0, 0, this.fog.width, this.fog.height)
    ctx.fillStyle = o.master ? 'rgba(14, 18, 30, 0.55)' : '#08070b'
    ctx.fillRect(0, 0, this.fog.width, this.fog.height)
    if (!o.master) {
      // «Дымный» туман игрока.
      ctx.globalAlpha = 0.45
      ctx.drawImage(this.#cloudTexture(), 0, 0, this.fog.width, this.fog.height)
      ctx.globalAlpha = 1
    }
    ctx.globalCompositeOperation = 'destination-out'
    ctx.filter = `blur(${Math.max(1, o.grid.size * k * 0.18)}px)`
    ctx.setTransform(k, 0, 0, k, 0, 0)
    ctx.fillStyle = '#fff'
    ctx.beginPath()
    for (const [col, row] of o.vision.revealed) cellPath(ctx, o.grid, col, row)
    ctx.fill()
    ctx.filter = 'none'
    ctx.globalCompositeOperation = 'source-over'
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    return true
  }

  /** Облака для тумана: случайные мягкие пятна, один раз. */
  #cloudTexture(): HTMLCanvasElement {
    if (this.#clouds) return this.#clouds
    const c = document.createElement('canvas')
    c.width = c.height = 512
    const ctx = c.getContext('2d')!
    let seed = 7
    const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647)
    for (let i = 0; i < 140; i++) {
      const x = rnd() * 512
      const y = rnd() * 512
      const r = 30 + rnd() * 90
      const g = ctx.createRadialGradient(x, y, 0, x, y, r)
      const v = 40 + Math.floor(rnd() * 40)
      g.addColorStop(0, `rgba(${v}, ${v}, ${v + 12}, 0.5)`)
      g.addColorStop(1, 'rgba(0,0,0,0)')
      ctx.fillStyle = g
      ctx.fillRect(x - r, y - r, r * 2, r * 2)
    }
    this.#clouds = c
    return c
  }
}

/** Свет: ярко до `bright`, дальше тускнеет до `dim`; только внутри многоугольника до стен. */
function fillLight(ctx: CanvasRenderingContext2D, l: LitArea, flicker: number) {
  // Живой огонь: радиус и яркость чуть «дышат», у каждого источника свой ритм.
  // Магия и фонарь светят ровно.
  const phase = flicker * 5.3 + (l.x + l.y) * 0.013
  const wave = l.flame ? 0.95 + 0.05 * (0.6 * Math.sin(phase) + 0.4 * Math.sin(phase * 2.3 + 1.7)) : 1
  const outer = Math.max(l.dim, l.bright, 1) * wave
  const g = ctx.createRadialGradient(l.x, l.y, 0, l.x, l.y, outer)
  const b = Math.min(0.999, (l.bright * wave) / outer)
  g.addColorStop(0, 'rgba(255,255,255,1)')
  if (b > 0) g.addColorStop(b, 'rgba(255,255,255,1)')
  g.addColorStop(Math.min(1, b + (1 - b) * 0.85), 'rgba(255,255,255,0.55)')
  g.addColorStop(1, 'rgba(255,255,255,0)')
  ctx.fillStyle = g
  polyPath(ctx, l.poly)
  ctx.fill()
}

function polyPath(ctx: CanvasRenderingContext2D, poly: number[]) {
  ctx.beginPath()
  for (let i = 0; i + 1 < poly.length; i += 2) {
    if (i === 0) ctx.moveTo(poly[i], poly[i + 1])
    else ctx.lineTo(poly[i], poly[i + 1])
  }
  ctx.closePath()
}

/** Контур клетки (квадрат или гекс) — к текущему пути. */
export function cellPath(ctx: CanvasRenderingContext2D, g: Grid, col: number, row: number) {
  if (g.kind === 'hexRows' || g.kind === 'hexCols') {
    const pts = hexCorners(g, cellCenter(g, col, row))
    ctx.moveTo(pts[0].x, pts[0].y)
    for (const p of pts.slice(1)) ctx.lineTo(p.x, p.y)
    ctx.closePath()
  } else {
    ctx.rect(g.offsetX + col * g.size, g.offsetY + row * g.size, g.size, g.size)
  }
}
