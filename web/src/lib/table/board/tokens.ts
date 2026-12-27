// Слой токенов: рисунок фишки и шаги по клеткам.
import { tr } from '../../i18n/screen'
import { Container, Graphics, Sprite, Text, type Texture } from 'pixi.js'
import { shopOf } from '../../economy/data'
import type { Token } from '../../protocol/Token'
import type { Disposition } from '../../protocol/Disposition'
import { conditionInfo } from '../conditions'
import { lifeStatus, tokenConditions } from '../battle'
import type { Pt } from '../grid'
import { ACCENT, BRASS, CYAN, IRON, SANS, SERIF, clear, type BoardCtx, type View } from './views'

export interface TokenLook {
  selected: boolean
  mine: boolean
  turn: boolean
  /** Моя цель. */
  targeted: boolean
  /** Цвет полосы по id ресурса (объявляет система). */
  barColor?: (id: string) => number
  /** Число на значке истощения. */
  weary?: number
  /** «скрыта · 19»: прячется, число знают владелец и мастер. */
  note?: string
  /** Радиус ауры умения класса, футы. */
  aura?: number
}

/** Отношение токена: заданное мастером или по умолчанию (герои и их существа — свои, торговцы — нейтральные). */
export function dispositionOf(t: Pick<Token, 'owner' | 'character' | 'disposition'> & Partial<Token>): Disposition {
  if (t.disposition) return t.disposition
  if (t.owner || t.character) return 'friendly'
  if (shopOf(t as Token)) return 'neutral'
  return 'hostile'
}
const RING: Record<Disposition, number> = { friendly: 0x5fb36a, neutral: BRASS, hostile: IRON }

export function drawPiece(ctx: BoardCtx, root: Container, t: Pick<Token, 'size' | 'name' | 'color' | 'owner'> & Partial<Pick<Token, 'character' | 'disposition'>>, look: TokenLook, art: Promise<Texture | null> | null) {
  clear(root)
  const cell = ctx.cell()
  const r = (t.size * cell) / 2 - Math.max(3, cell * 0.06)
  const ring = RING[dispositionOf({ ...t, character: t.character ?? null })]
  const g = new Graphics()
  if (look.turn) {
    // Чей ход: тёплое свечение и золотое кольцо.
    g.circle(0, 0, r + 14).fill({ color: 0xf0a046, alpha: 0.22 })
    g.circle(0, 0, r + 10).stroke({ width: 2.5, color: 0xf0d388 })
  }
  g.circle(2, 4, r + 2).fill({ color: 0x000000, alpha: 0.55 })
  g.circle(0, 0, r + 2).fill({ color: ring })
  g.circle(0, 0, r - 1.5).fill({ color: 0x0c0907 })
  g.circle(0, 0, r - 3).fill({ color: t.color })
  g.circle(-r * 0.3, -r * 0.35, r * 0.55).fill({ color: 0xffffff, alpha: 0.12 })
  if (look.selected) g.circle(0, 0, r + 7).stroke({ width: 3, color: ctx.editing() ? CYAN : ACCENT })
  if (look.mine && !look.selected) g.circle(0, 0, r + 5).stroke({ width: 1.5, color: 0xf0d388, alpha: 0.6 })
  root.addChild(g)
  const letter = new Text({
    text: (tr(t.name).trim()[0] ?? '?').toUpperCase(),
    style: { fontFamily: SERIF, fontSize: Math.max(10, r * 0.95), fill: 0xffffff, stroke: { color: 0x000000, width: 3 } },
  })
  letter.anchor.set(0.5)
  root.addChild(letter)
  if (art) {
    const inner = r - 3
    const sprite = new Sprite()
    sprite.anchor.set(0.5)
    const mask = new Graphics().circle(0, 0, inner).fill({ color: 0xffffff })
    sprite.mask = mask
    root.addChild(mask, sprite)
    void art.then((tex) => {
      if (sprite.destroyed || !tex) return
      sprite.texture = tex
      sprite.scale.set(inner * 2 / Math.min(tex.width, tex.height))
      letter.visible = false
    }).catch(() => {})
  }
  const plate = new Text({
    text: tr(t.name),
    style: { fontFamily: SANS, fontSize: Math.max(10, cell * 0.22), fill: 0xebe0cb, stroke: { color: 0x000000, width: 3 } },
  })
  plate.anchor.set(0.5, 0)
  plate.position.set(0, r + 6)
  plate.visible = ctx.names()
  root.addChild(plate)
  return { r, cell, plate }
}

/** Аура: круг от края токена; щелчки сквозь неё проходят. */
function drawAura(ctx: BoardCtx, root: Container, t: Token, classAura = 0) {
  if (classAura > 0) {
    // Аура паладина: тонкий круг, чтобы не спорить с аурой мастера.
    const far = (t.size / 2 + classAura / Math.max(1, ctx.feet())) * ctx.cell()
    const ring = new Graphics().circle(0, 0, far).stroke({ width: 1.5, color: 0xc9aa71, alpha: 0.75 })
    ring.eventMode = 'none'
    root.addChildAt(ring, 0)
  }
  if (!t.aura) return
  const cell = ctx.cell()
  const radius = (t.size / 2 + t.aura.feet / Math.max(1, ctx.feet())) * cell
  const g = new Graphics()
  g.eventMode = 'none'
  g.circle(0, 0, radius).fill({ color: t.aura.color, alpha: 0.13 })
  // Своего пунктира у Pixi нет: короткие дуги через одну.
  const n = Math.max(24, Math.round((radius * Math.PI) / 9))
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2
    g.moveTo(Math.cos(a) * radius, Math.sin(a) * radius).arc(0, 0, radius, a, a + (Math.PI / n) * 1.15)
  }
  g.stroke({ width: 2, color: t.aura.color, alpha: 0.9 })
  root.addChildAt(g, 0)
}

/** Куда смотрит токен: клин у края фишки. */
function drawFacing(root: Container, r: number, degrees: number) {
  const k = Math.max(6, r * 0.26)
  const g = new Graphics().poly([0, -r - k * 1.5, k, -r - 1, -k, -r - 1]).fill({ color: ACCENT }).stroke({ width: 1.5, color: 0x000000, alpha: 0.7 })
  g.eventMode = 'none'
  g.rotation = (degrees * Math.PI) / 180
  root.addChild(g)
}

/** «▲ 30 фт» — высота над полом, видна всем, кто видит токен. */
function drawHeight(root: Container, r: number, cell: number, feet: number) {
  const tag = new Container({ eventMode: 'none' })
  const text = new Text({
    text: tr(`▲ ${feet} фт`),
    style: { fontFamily: SANS, fontSize: Math.max(11, cell * 0.2), fontWeight: '600', fill: 0xd9ecff },
  })
  text.anchor.set(0.5)
  const w = text.width + 12
  const h = text.height + 4
  tag.addChild(new Graphics().roundRect(-w / 2, -h / 2, w, h, h / 2).fill({ color: 0x16202c, alpha: 0.94 }).stroke({ width: 1.5, color: 0x7fb2e5 }), text)
  tag.position.set(r * 0.75, -r * 0.95)
  root.addChild(tag)
}

export function drawToken(ctx: BoardCtx, root: Container, t: Token, look: TokenLook, art: Promise<Texture | null> | null) {
  const { r, cell } = drawPiece(ctx, root, t, look, art)
  drawAura(ctx, root, t, look.aura)
  if (t.facing !== undefined) drawFacing(root, r, t.facing)
  if (shopOf(t)) {
    const coin = new Graphics()
      .circle(0, 0, r * 0.34).fill(0x342612)
      .circle(0, 0, r * 0.29).stroke({ width: 1.5, color: 0xe7be63 })
      .ellipse(0, 0, r * 0.10, r * 0.17).stroke({ width: 1, color: 0xe7be63 })
    coin.position.set(-r * 0.64, -r * 0.7)
    root.addChild(coin)
  }
  // Полосы ресурсов (до двух; что показывать, выбирает мастер). Первая — кольцо
  // вокруг фишки, вторая — тонкое кольцо снаружи. Точные значения — мастеру
  // и владельцу; остальным сервер ресурсы не присылает.
  t.bars.slice(0, 2).forEach((id, i) => {
    const v = t.resources[id]
    if (!v || v.max <= 0) return
    const bar = new Graphics()
    const rr = r + 5.5 + i * 5
    const width = i === 0 ? 3.5 : 2.5
    const frac = Math.max(0, Math.min(1, v.current / v.max))
    const color = look.barColor?.(id) ?? 0x6fbf7a
    bar.circle(0, 0, rr).stroke({ width, color: 0x2a0f0b })
    if (frac > 0) {
      // Без moveTo дуга продолжает путь из центра — была линия от центра вверх.
      bar.moveTo(0, -rr).arc(0, 0, rr, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * frac).stroke({ width, color, cap: 'round' })
    }
    if (v.temp > 0) bar.circle(0, 0, rr + width).stroke({ width: 1.5, color: 0x8fb7ef, alpha: 0.9 })
    root.addChild(bar)
  })
  // Значки состояний по дуге справа сверху.
  tokenConditions(t).filter((id) => conditionInfo(id)).slice(0, 5).forEach((id, i) => {
    const info = conditionInfo(id)
    if (!info) return
    const a = -Math.PI / 4 + (i * Math.PI) / 5
    const bx = Math.cos(a - Math.PI / 4) * (r + 2)
    const by = Math.sin(a - Math.PI / 4) * (r + 2)
    const br = Math.max(8, cell * 0.15)
    const badge = new Graphics()
    badge.circle(0, 0, br).fill({ color: 0x1a120c }).stroke({ width: 1.5, color: info.color })
    const icon = new Graphics().svg(`<svg viewBox="0 0 24 24"><path d="${info.path}" fill="none" stroke="#${info.color.toString(16).padStart(6, '0')}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>`)
    const k = (br * 1.3) / 24
    icon.scale.set(k)
    icon.position.set(-12 * k, -12 * k)
    badge.addChild(icon)
    if (id === 'exhaustion' && look.weary) {
      const n = new Text({ text: String(look.weary), style: { fontFamily: SANS, fontSize: br * 1.2, fontWeight: '700', fill: info.color, stroke: { color: 0x1a120c, width: 4 } } })
      n.anchor.set(0.5)
      n.position.set(br * 0.8, -br * 0.8)
      badge.addChild(n)
    }
    badge.position.set(bx, by)
    root.addChild(badge)
  })
  const life = lifeStatus(t)
  if (life) {
    const badge = new Text({
      text: tr(life === 'Без сознания' ? 'На колене' : life),
      style: { fontFamily: SANS, fontSize: Math.max(11, cell * 0.2), fill: life === 'Мёртв' ? 0xff9992 : 0xffde9a, stroke: { color: 0x201510, width: 4 } },
    })
    badge.anchor.set(0.5, 0.5)
    badge.position.set(0, r * 0.8)
    root.addChild(badge)
  }
  if (t.elevation) drawHeight(root, r, cell, t.elevation)
  if (look.targeted) {
    // Прицел: четыре уголка снаружи фишки.
    const tg = new Graphics()
    const o = r + 9
    const l = Math.max(6, r * 0.35)
    for (const [sx, sy] of [[-1, -1], [1, -1], [-1, 1], [1, 1]]) {
      tg.moveTo(sx * o, sy * (o - l)).lineTo(sx * o, sy * o).lineTo(sx * (o - l), sy * o)
    }
    tg.stroke({ width: 3, color: ACCENT })
    root.addChild(tg)
  }
  root.alpha = t.hidden ? 0.5 : look.note ? 0.7 : 1
  if (t.hidden || look.note) {
    const tag = new Text({
      text: tr(t.hidden ? 'скрыт' : look.note!),
      style: { fontFamily: SANS, fontSize: t.hidden ? Math.max(9, cell * 0.15) : Math.max(13, cell * 0.2), fill: 0xcbb8ff, stroke: { color: 0x000000, width: 3 } },
    })
    tag.anchor.set(0.5, 1)
    tag.position.set(0, -r - 6)
    root.addChild(tag)
  }
}

/** Ход токена по клеткам: точки пути и время одного шага. */
export interface Walk { path: Pt[]; toCol: number; toRow: number; start: number; step: number }

/** Шаги токенов и падение «на колено»: кадр приходит из общего цикла доски. */
export class TokenMotion {
  readonly walks = new Map<string, Walk>()
  constructor(private readonly views: Map<string, View>) {}

  /** Где токен сейчас на экране, если он идёт. */
  point(id: string): Pt | null {
    if (!this.walks.has(id)) return null
    const v = this.views.get(id)
    return v ? { x: v.root.position.x, y: v.root.position.y } : null
  }

  tick(now: number) {
    for (const v of this.views.values()) {
      if (v.fallStarted === undefined) continue
      const progress = Math.min(1, (now - v.fallStarted) / 260)
      v.root.scale.y = 1 - 0.18 * progress
      if (progress === 1) v.fallStarted = undefined
    }
    for (const [id, w] of this.walks) {
      const v = this.views.get(id)
      if (!v) {
        this.walks.delete(id)
        continue
      }
      // Шаг за шагом: в каждой клетке короткое замедление, как шаг фигуры.
      const steps = w.path.length - 1
      const f = Math.min(steps, (now - w.start) / w.step)
      const i = Math.min(steps - 1, Math.floor(f))
      const k = f - i
      const e = k < 1 ? 1 - (1 - k) ** 2 : 1
      const a = w.path[i]
      const b = w.path[i + 1]
      v.root.position.set(a.x + (b.x - a.x) * e, a.y + (b.y - a.y) * e)
      if (f >= steps) this.walks.delete(id)
    }
  }
}

/** Промежуточные клетки по прямой между двумя (без начальной и конечной). */
export function stepCells(c0: number, r0: number, c1: number, r1: number): [number, number][] {
  const n = Math.max(Math.abs(c1 - c0), Math.abs(r1 - r0))
  if (n > 40) return [] // через всю карту — без шагов, иначе слишком долго
  const out: [number, number][] = []
  for (let i = 1; i < n; i++) out.push([c0 + Math.round(((c1 - c0) * i) / n), r0 + Math.round(((r1 - r0) * i) / n)])
  return out
}
