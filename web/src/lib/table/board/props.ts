// Слои сцены: картинки и сундуки, заметки мастера, свет, звуки, двери.
import { Container, Graphics, Sprite, Text } from 'pixi.js'
import { chestOf } from '../../economy/data'
import type { Light } from '../../protocol/Light'
import type { Mechanism } from '../../protocol/Mechanism'
import type { TrapMark } from '../../protocol/TrapMark'
import type { Note } from '../../protocol/Note'
import type { SceneObject } from '../../protocol/SceneObject'
import type { SoundSource } from '../../protocol/SoundSource'
import type { Wall } from '../../protocol/Wall'
import type { Textures } from './textures'
import { BRASS, CYAN, SANS, clear, type BoardCtx } from './views'

export const WALL = 0x66c6dd
export const DOOR = 0xf0d388

export function drawObject(textures: Textures, root: Container, o: SceneObject, isSel: boolean) {
  clear(root)
  const chest = chestOf(o)
  root.alpha = chest?.hidden ? 0.58 : 1
  if (chest) {
    // Сундук — картинка (закрыт/открыт); у запертого — медный замок.
    const { w, h } = o
    const g = new Graphics().rect(0, 0, w, h).fill({ color: 0, alpha: 0.001 })
    g.ellipse(w * .5, h * .86, w * .42, h * .1).fill({ color: 0x000000, alpha: 0.45 })
    root.addChild(g)
    const sprite = new Sprite()
    root.addChild(sprite)
    const url = `/art/objects/${chest.opened ? 'chest-open' : 'chest-closed'}.webp`
    textures.image(url, () => url).then((tex) => {
      if (sprite.destroyed) return
      sprite.texture = tex
      sprite.width = w
      sprite.height = h
    }).catch(() => {})
    const mark = new Graphics()
    if (chest.locked) {
      mark.circle(w * .84, h * .2, Math.max(4, w * .1)).fill(0xda8a60).stroke({ width: 1.5, color: 0x332019 })
      mark.rect(w * .82, h * .17, w * .04, h * .07).fill(0x332019)
    }
    if (isSel) mark.roundRect(0, 0, w, h, w * .08).stroke({ width: 2, color: BRASS })
    root.addChild(mark)
    return
  }
  const sprite = new Sprite()
  sprite.width = o.w
  sprite.height = o.h
  root.addChild(sprite)
  textures.asset(o.asset)
    .then((tex) => {
      if (sprite.destroyed) return
      sprite.texture = tex
      sprite.width = o.w
      sprite.height = o.h
    })
    .catch(() => {})
  if (isSel) {
    const g = new Graphics()
    g.rect(-3, -3, o.w + 6, o.h + 6).stroke({ width: 2, color: CYAN })
    for (const [x, y] of [[0, 0], [o.w, 0], [0, o.h], [o.w, o.h]]) {
      g.rect(x - 5, y - 5, 10, 10).fill({ color: 0x0b1a20 }).stroke({ width: 2, color: CYAN })
    }
    root.addChild(g)
  }
}

export function drawNote(ctx: BoardCtx, root: Container, n: Note, isSel: boolean) {
  clear(root)
  const r = Math.max(10, ctx.cell() * 0.24)
  const g = new Graphics()
  g.circle(1, 3, r).fill({ color: 0x000000, alpha: 0.5 })
  g.circle(0, 0, r).fill({ color: 0x1f1a2c }).stroke({ width: isSel ? 3 : 2, color: isSel ? 0xffffff : 0x9b7fe0 })
  g.circle(0, -r * 0.15, r * 0.32).stroke({ width: 2, color: 0xcbb8ff })
  g.moveTo(0, r * 0.2).lineTo(0, r * 0.55).stroke({ width: 2, color: 0xcbb8ff })
  root.addChild(g)
  const label = new Text({
    text: n.mechanism?.kind === 'trap' ? `${n.mechanism.armed ? 'Ловушка' : 'Разоружена'}${n.mechanism.found ? ' (найдена)' : ''} · ${n.title}` : n.mechanism?.kind === 'lever' ? `Рычаг · ${n.title}` : n.title,
    style: { fontFamily: SANS, fontSize: Math.max(10, ctx.cell() * 0.2), fill: 0xcbb8ff, stroke: { color: 0x000000, width: 3 } },
  })
  label.anchor.set(0.5, 0)
  label.position.set(0, r + 4)
  root.addChild(label)
}

/** Источник света; `pxPerFoot` — пикселей сцены в футе. */
export function drawLight(ctx: BoardCtx, root: Container, l: Light, isSel: boolean, pxPerFoot: number) {
  clear(root)
  const color = l.disabled ? 0x756e63 : parseInt(l.color.slice(1), 16)
  const g = new Graphics()
  const outer = Math.max(l.bright, l.dim) * pxPerFoot
  if (ctx.editing() && outer > 0) g.circle(0, 0, outer).stroke({ width: 1.5, color: 0x9fe6f7, alpha: 0.46 })
  if (ctx.editing() && l.bright > 0 && l.bright < l.dim) g.circle(0, 0, l.bright * pxPerFoot).stroke({ width: 1.5, color: 0x9fe6f7, alpha: 0.72 })
  const r = Math.max(9, ctx.cell() * 0.18)
  g.circle(0, 0, r).fill({ color: 0x1a120c }).stroke({ width: isSel ? 3 : 2, color: isSel ? 0xffffff : color })
  g.circle(0, 0, r * 0.45).fill({ color })
  root.addChild(g)
  const state = l.disabled ? 'выключен' : l.hidden ? 'скрыт' : `свет ${Math.max(l.bright, l.dim)} / ${l.bright} фт`
  const label = new Text({
    text: l.name ? `${l.name} · ${state}` : state,
    style: { fontFamily: SANS, fontSize: Math.max(10, ctx.cell() * 0.18), fill: 0x9fe6f7, stroke: { color: 0x000000, width: 3 } },
  })
  label.anchor.set(0.5, 0)
  label.position.set(0, r + 4)
  // Подпись — только у выбранного или под курсором: на карте с десятком факелов она мешает.
  label.label = 'light-label'
  label.visible = isSel
  root.addChild(label)
  const hover = root as Container & { hoverLabel?: boolean }
  if (!hover.hoverLabel) {
    hover.hoverLabel = true
    root.on('pointerover', () => { const t = root.getChildByLabel('light-label'); if (t) t.visible = true })
    root.on('pointerout', () => { const t = root.getChildByLabel('light-label'); if (t) t.visible = isSelected(root) })
  }
  ;(root as Container & { selectedLight?: boolean }).selectedLight = isSel
  root.hitArea = { contains: (x: number, y: number) => x * x + y * y <= (r + 4) ** 2 }
}

const isSelected = (root: Container) => !!(root as Container & { selectedLight?: boolean }).selectedLight

export function drawSound(ctx: BoardCtx, root: Container, s: SoundSource) {
  clear(root)
  const r = Math.max(9, ctx.cell() * 0.17)
  const color = !s.enabled ? 0x79716a : s.hidden ? 0xc58cd4 : 0x96d6e2
  const icon = new Graphics().circle(0, 0, r).fill(0x1a120c).stroke({ width: 2, color })
  icon.poly([-5, -2, -2, -2, 2, -5, 2, 5, -2, 2, -5, 2], true).fill(color)
  icon.moveTo(4, -4).quadraticCurveTo(9, 0, 4, 4).stroke({ width: 1.5, color })
  root.addChild(icon)
}

export function drawDoor(ctx: BoardCtx, root: Container, w: Wall) {
  clear(root)
  const g = new Graphics()
  const open = !!w.door?.open
  // Тайную дверь видит только мастер: лиловая.
  const color = open ? 0x6fbf7a : w.door?.secret ? 0xb48cf0 : w.door?.locked ? 0xc77b63 : DOOR
  g.moveTo(w.x1, w.y1).lineTo(w.x2, w.y2).stroke({ width: Math.max(3, ctx.cell() * 0.07), color, alpha: open ? 0.5 : 0.9 })
  const cx = (w.x1 + w.x2) / 2
  const cy = (w.y1 + w.y2) / 2
  const r = Math.max(9, ctx.cell() * 0.18)
  g.circle(cx, cy, r).fill({ color: 0x1a120c }).stroke({ width: 2, color })
  const icon = new Graphics().svg(`<svg viewBox="0 0 24 24"><path d="M6 21V4.5C6 3.7 6.7 3 7.5 3h9c.8 0 1.5.7 1.5 1.5V21M3 21h18" fill="none" stroke="#${color.toString(16)}" stroke-width="2.2"/></svg>`)
  const kk = (r * 1.2) / 24
  icon.scale.set(kk)
  icon.position.set(cx - 12 * kk, cy - 12 * kk)
  root.addChild(g, icon)
  root.hitArea = { contains: (x: number, y: number) => (x - cx) ** 2 + (y - cy) ** 2 <= (r + 4) ** 2 }
}

/** Стены в редакторе: отрезки и узлы. */
export function drawWalls(ctx: BoardCtx, g: Graphics, walls: Wall[], selected: string | null) {
  const k = ctx.scale()
  for (const w of walls) {
    const color = w.door ? DOOR : WALL
    const width = Math.max(3, 4 / k) * (selected === w.id ? 1.8 : 1)
    const alpha = w.blocks.sight ? 1 : 0.55
    g.moveTo(w.x1, w.y1).lineTo(w.x2, w.y2).stroke({ width: width + 3 / k, color: 0x000000, alpha: 0.7 })
    g.moveTo(w.x1, w.y1).lineTo(w.x2, w.y2).stroke({ width, color: selected === w.id ? 0xffffff : color, alpha })
    if (w.door?.open) g.circle((w.x1 + w.x2) / 2, (w.y1 + w.y2) / 2, 6 / k).fill({ color: DOOR })
  }
  for (const w of walls) {
    for (const [x, y] of [[w.x1, w.y1], [w.x2, w.y2]]) g.circle(x, y, Math.max(3, 4 / k)).fill({ color: 0x0b1a20 }).stroke({ width: 1.5 / k, color: WALL })
  }
}

/** Ближайшая стена к точке (для выбора в редакторе). */
export function wallAt(walls: Wall[], p: { x: number; y: number }, scale: number): Wall | null {
  const tol = 8 / (scale || 1)
  let best: Wall | null = null
  let bestD = tol
  for (const w of walls) {
    const dx = w.x2 - w.x1
    const dy = w.y2 - w.y1
    const len2 = dx * dx + dy * dy || 1
    const t = Math.max(0, Math.min(1, ((p.x - w.x1) * dx + (p.y - w.y1) * dy) / len2))
    const d = Math.hypot(p.x - (w.x1 + t * dx), p.y - (w.y1 + t * dy))
    if (d < bestD) {
      bestD = d
      best = w
    }
  }
  return best
}

/** Картинка механизма по виду и положению (web/public/art/mechanisms). */
export function mechanismArt(m: Mechanism): string {
  const name = m.kind === 'lever' ? (m.on ? 'lever-on' : 'lever-off')
    : m.kind === 'button' ? (m.on ? 'button-down' : 'button-up')
      : m.on ? 'plate-down' : 'plate-up'
  return `/art/mechanisms/${name}.webp`
}

/** Механизм в клетке: картинка, у мастера — подпись и метка скрытого. */
export function drawMechanism(ctx: BoardCtx, textures: Textures, root: Container, m: Mechanism, isSel: boolean, master: boolean) {
  clear(root)
  const c = ctx.cell()
  const side = c * (m.kind === 'plate' ? 0.9 : 0.62)
  root.alpha = m.hidden ? 0.6 : 1
  const base = new Graphics().roundRect(-side / 2, -side / 2, side, side, side * 0.12)
    .fill({ color: 0x1a120c, alpha: 0.35 })
  if (isSel) base.stroke({ width: 3, color: 0xffffff })
  else if (m.hidden && master) base.stroke({ width: 2, color: 0xc58cd4, alpha: 0.9 })
  root.addChild(base)
  const sprite = new Sprite()
  sprite.anchor.set(0.5)
  sprite.width = side
  sprite.height = side
  root.addChild(sprite)
  const url = mechanismArt(m)
  textures.image(url, () => url).then((tex) => {
    if (sprite.destroyed) return
    sprite.texture = tex
    sprite.width = side
    sprite.height = side
  }).catch(() => {})
  if (master && ctx.editing()) {
    const label = new Text({
      text: (m.hidden ? 'скрыт · ' : '') + (m.label.trim() || (m.kind === 'lever' ? 'рычаг' : m.kind === 'button' ? 'кнопка' : 'плита')),
      style: { fontFamily: SANS, fontSize: Math.max(10, c * 0.16), fill: 0x9fe6f7, stroke: { color: 0x000000, width: 3 } },
    })
    label.anchor.set(0.5, 0)
    label.position.set(0, side / 2 + 2)
    root.addChild(label)
  }
  root.hitArea = { contains: (x: number, y: number) => Math.abs(x) <= side / 2 && Math.abs(y) <= side / 2 }
}

/** Найденная ловушка у игроков: красный треугольник с восклицательным знаком. */
export function drawTrapMark(ctx: BoardCtx, root: Container, t: TrapMark) {
  clear(root)
  const r = Math.max(10, ctx.cell() * 0.26)
  const color = t.armed ? 0xd2553f : 0x8a7f74
  const g = new Graphics()
    .poly([0, -r, r * 0.95, r * 0.75, -r * 0.95, r * 0.75], true)
    .fill({ color: 0x1a0d0a, alpha: 0.85 })
    .stroke({ width: Math.max(2, r * 0.14), color })
  g.rect(-r * 0.07, -r * 0.45, r * 0.14, r * 0.62).fill(color)
  g.circle(0, r * 0.42, r * 0.09).fill(color)
  root.addChild(g)
  root.alpha = t.armed ? 1 : 0.7
}
