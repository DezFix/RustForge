// Слои сцены: картинки и сундуки, заметки мастера, свет, звуки, двери.
import { tr } from '../../i18n/screen'
import { Circle, Container, Graphics, Sprite, Text, type FederatedPointerEvent } from 'pixi.js'
import { chestOf } from '../../economy/data'
import type { Light } from '../../protocol/Light'
import type { Mechanism } from '../../protocol/Mechanism'
import type { TrapMark } from '../../protocol/TrapMark'
import type { Note } from '../../protocol/Note'
import type { SceneObject } from '../../protocol/SceneObject'
import type { SoundSource } from '../../protocol/SoundSource'
import type { Wall } from '../../protocol/Wall'
import type { Zone } from '../../protocol/Zone'
import { zoneTitle } from '../zones'
import type { Textures } from './textures'
import { BRASS, CYAN, SANS, clear, type BoardCtx } from './views'

export const WALL = 0x66c6dd
export const DOOR = 0xf0d388

export function drawObject(textures: Textures, root: Container, o: SceneObject, isSel: boolean, onHandle?: (e: FederatedPointerEvent, h: Handle) => void) {
  clear(root)
  const chest = chestOf(o)
  root.alpha = chest?.hidden || o.hidden ? 0.58 : 1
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
    root.addChild(g)
    if (onHandle) drawHandles(root, o, onHandle)
  }
}

/** Ручка объекта: угол или край (−1, 0, 1 по осям) либо поворот. */
export type Handle = { hx: number; hy: number } | 'turn'

/** Квадраты на краях и углах меняют размер, кружок над объектом поворачивает. */
function drawHandles(root: Container, o: SceneObject, onHandle: (e: FederatedPointerEvent, h: Handle) => void) {
  const r = Math.max(5, Math.min(12, Math.min(o.w, o.h) / 9))
  const stem = r * 5
  root.addChild(new Graphics().moveTo(o.w / 2, 0).lineTo(o.w / 2, -stem).stroke({ width: 2, color: CYAN }))
  const add = (x: number, y: number, h: Handle, cursor: string) => {
    const g = new Graphics()
    if (h === 'turn') g.circle(0, 0, r)
    else g.rect(-r, -r, 2 * r, 2 * r)
    g.fill({ color: 0x0b1a20 }).stroke({ width: 2, color: CYAN })
    g.position.set(x, y)
    // Попасть легче, чем кажется: у мелкого предмета ручки мелкие.
    g.hitArea = new Circle(0, 0, r * 1.8)
    g.eventMode = 'static'
    g.cursor = cursor
    g.on('pointerdown', (e) => onHandle(e, h))
    root.addChild(g)
  }
  for (const hy of [-1, 0, 1]) {
    for (const hx of [-1, 0, 1]) {
      if (!hx && !hy) continue
      const cursor = !hx ? 'ns-resize' : !hy ? 'ew-resize' : hx === hy ? 'nwse-resize' : 'nesw-resize'
      add((o.w * (hx + 1)) / 2, (o.h * (hy + 1)) / 2, { hx, hy }, cursor)
    }
  }
  add(o.w / 2, -stem, 'turn', 'grab')
}

export type Box = { x: number; y: number; w: number; h: number; rotation: number }

const RAD = Math.PI / 180

/** Объект после перетаскивания ручки к точке `p`. `free` — угол не держит
 *  пропорции, а поворот идёт без шага. */
export function reshape(b: Box, h: Handle, p: { x: number; y: number }, free: boolean): Box {
  const [cx, cy] = [b.x + b.w / 2, b.y + b.h / 2]
  if (h === 'turn') {
    const deg = Math.atan2(p.y - cy, p.x - cx) / RAD + 90
    const step = free ? 1 : 15
    return { ...b, rotation: ((Math.round(deg / step) * step) % 360 + 360) % 360 }
  }
  const [cos, sin] = [Math.cos(b.rotation * RAD), Math.sin(b.rotation * RAD)]
  // Противоположный край остаётся на месте.
  const [lx, ly] = [(-h.hx * b.w) / 2, (-h.hy * b.h) / 2]
  const [ax, ay] = [cx + lx * cos - ly * sin, cy + lx * sin + ly * cos]
  const [dx, dy] = [p.x - ax, p.y - ay]
  let w = h.hx ? (dx * cos + dy * sin) * h.hx : b.w
  let hh = h.hy ? (dy * cos - dx * sin) * h.hy : b.h
  if (h.hx && h.hy && !free) {
    const k = Math.max(w / b.w, hh / b.h)
    w = b.w * k
    hh = b.h * k
  }
  const side = (v: number) => Math.min(20000, Math.max(8, Math.round(v)))
  w = side(w)
  hh = side(hh)
  const [mx, my] = [(h.hx * w) / 2, (h.hy * hh) / 2]
  const [nx, ny] = [ax + mx * cos - my * sin, ay + mx * sin + my * cos]
  return { ...b, x: Math.round(nx - w / 2), y: Math.round(ny - hh / 2), w, h: hh }
}

/** Точка внутри объекта с учётом поворота. */
export function within(o: SceneObject, p: { x: number; y: number }): boolean {
  const a = (o.rotation ?? 0) * RAD
  const [dx, dy] = [p.x - o.x - o.w / 2, p.y - o.y - o.h / 2]
  return Math.abs(dx * Math.cos(a) + dy * Math.sin(a)) <= o.w / 2 && Math.abs(dy * Math.cos(a) - dx * Math.sin(a)) <= o.h / 2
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
    text: tr(n.mechanism?.kind === 'trap' ? `${n.mechanism.armed ? 'Ловушка' : 'Разоружена'}${n.mechanism.found ? ' (найдена)' : ''}${n.title && n.title !== 'Ловушка' ? ` · ${n.title}` : ''}` : n.mechanism?.kind === 'lever' ? `Рычаг · ${n.title}` : n.title),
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
    text: tr(l.name ? `${l.name} · ${state}` : state),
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
      text: tr((m.hidden ? 'скрыт · ' : '') + (m.label.trim() || (m.kind === 'lever' ? 'рычаг' : m.kind === 'button' ? 'кнопка' : 'плита'))),
      style: { fontFamily: SANS, fontSize: Math.max(10, c * 0.16), fill: 0x9fe6f7, stroke: { color: 0x000000, width: 3 } },
    })
    label.anchor.set(0.5, 0)
    label.position.set(0, side / 2 + 2)
    root.addChild(label)
  }
  root.hitArea = { contains: (x: number, y: number) => Math.abs(x) <= side / 2 && Math.abs(y) <= side / 2 }
}

/** Зона: рамка клеток; у перехода — ступени в середине, у мастера — подпись. */
export function drawZone(ctx: BoardCtx, root: Container, z: Zone, isSel: boolean, master: boolean, editing: boolean) {
  clear(root)
  const c = ctx.cell()
  const [w, h] = [z.w * c, z.h * c]
  const passage = z.what.kind === 'passage'
  const color = z.off ? 0x8a7f74 : passage ? 0x7fb7c9 : 0xc58cd4
  if (master) {
    const line = editing ? 1 : 0.45
    root.addChild(new Graphics().rect(0, 0, w, h)
      .fill({ color, alpha: editing ? 0.16 : 0.06 })
      .stroke({ width: isSel ? 4 : 2, color: isSel ? 0xffffff : color, alpha: isSel ? 1 : line, alignment: 1 }))
  }
  if (passage) {
    // Ступени: видно и игроку, куда можно встать.
    const s = c * 0.3
    const g = new Graphics().roundRect(-s * 1.15, -s * 1.15, s * 2.3, s * 2.3, s * 0.35).fill({ color: 0x120d09, alpha: 0.72 })
      .stroke({ width: 1.5, color, alpha: 0.9 })
    g.moveTo(-s * 0.75, -s * 0.6)
    for (let i = 0; i < 3; i++) g.lineTo(-s * 0.25 + i * s * 0.5, -s * 0.6 + i * s * 0.42).lineTo(-s * 0.25 + i * s * 0.5, -s * 0.18 + i * s * 0.42)
    g.stroke({ width: Math.max(2, c * 0.035), color, cap: 'round', join: 'round' })
    g.position.set(w / 2, h / 2)
    g.alpha = z.hidden ? 0.6 : 1
    root.addChild(g)
  }
  if (master && editing) {
    let text = zoneTitle(z) + (z.off ? ' · выкл.' : z.hidden ? ' · скрыто' : '')
    const label = new Text({
      text,
      style: { fontFamily: SANS, fontSize: Math.max(10, c * 0.24), fill: 0xf2e6cf, stroke: { color: 0x000000, width: 3 } },
    })
    // Подпись не выходит за рамку зоны.
    while (label.width > w - 8 && text.length > 1) label.text = `${(text = text.slice(0, -1)).trimEnd()}…`
    // В узком переходе подпись закрыла бы ступени — она над рамкой.
    label.position.set(4, passage ? -label.height - 2 : 3)
    root.addChild(label)
  }
  root.hitArea = { contains: (x: number, y: number) => x >= 0 && y >= 0 && x <= w && y <= h }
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
