// Слой «Рисунки»: линии, фигуры и подписи участников.
import { Container, Graphics, Text } from 'pixi.js'
import type { Drawing } from '../../protocol/Drawing'
import type { DrawingShape } from '../../protocol/DrawingShape'
import { SANS, clear } from './views'

const hex = (c: string) => parseInt(c.replace('#', '').slice(0, 6), 16) || 0xffffff

export function drawDrawing(root: Container, d: { shape: DrawingShape; points: [number, number][]; width: number; color: string; text: string }) {
  clear(root)
  const color = hex(d.color)
  const g = new Graphics()
  const pts = d.points
  if (d.shape === 'free' && pts.length > 1) {
    g.moveTo(pts[0][0], pts[0][1])
    for (const [x, y] of pts.slice(1)) g.lineTo(x, y)
    g.stroke({ width: d.width, color, cap: 'round', join: 'round' })
  } else if ((d.shape === 'rect' || d.shape === 'ellipse') && pts.length > 1) {
    const [a, b] = pts
    const x = Math.min(a[0], b[0])
    const y = Math.min(a[1], b[1])
    const w = Math.abs(b[0] - a[0])
    const h = Math.abs(b[1] - a[1])
    if (d.shape === 'rect') g.rect(x, y, w, h)
    else g.ellipse(x + w / 2, y + h / 2, w / 2, h / 2)
    g.fill({ color, alpha: 0.12 }).stroke({ width: d.width, color })
  }
  root.addChild(g)
  if (d.shape === 'text' && pts.length) {
    const label = new Text({
      text: d.text,
      style: { fontFamily: SANS, fontSize: Math.max(14, d.width * 6), fill: color, stroke: { color: 0x000000, width: 4 } },
    })
    label.anchor.set(0, 0.5)
    label.position.set(pts[0][0], pts[0][1])
    root.addChild(label)
  }
}

/** Попадает ли точка в рисунок (для ластика). */
export function hitDrawing(d: Drawing, p: { x: number; y: number }, tol: number): boolean {
  const pts = d.points
  if (d.shape === 'text') return pts.length > 0 && Math.hypot(p.x - pts[0][0], p.y - pts[0][1]) < tol * 3
  if (d.shape === 'free') {
    for (let i = 1; i < pts.length; i++) if (segDist(p, pts[i - 1], pts[i]) < tol + d.width) return true
    return false
  }
  const [a, b] = pts
  if (!a || !b) return false
  const x0 = Math.min(a[0], b[0]) - tol
  const x1 = Math.max(a[0], b[0]) + tol
  const y0 = Math.min(a[1], b[1]) - tol
  const y1 = Math.max(a[1], b[1]) + tol
  return p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1
}

function segDist(p: { x: number; y: number }, a: [number, number], b: [number, number]) {
  const dx = b[0] - a[0]
  const dy = b[1] - a[1]
  const len2 = dx * dx + dy * dy || 1
  const t = Math.max(0, Math.min(1, ((p.x - a[0]) * dx + (p.y - a[1]) * dy) / len2))
  return Math.hypot(p.x - (a[0] + t * dx), p.y - (a[1] + t * dy))
}
