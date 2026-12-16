// Слои света: тьма и туман (холсты FogView), оттенок времени суток. Осадки
// рисует слой эффектов доски (BoardFx). Плавные переходы и мерцание огня идут из цикла доски.
import { CanvasSource, Graphics, Sprite, Texture } from 'pixi.js'
import type { Scene } from '../../protocol/Scene'
import type { Eye } from '../../protocol/Eye'
import type { VisionView } from '../../protocol/VisionView'
import { FogView } from '../fogview'
import { gridExtent, type Pt } from '../grid'

type Tone = [number, number, number, number, number]

export function sceneSize(s: Scene) {
  const g = gridExtent(s.grid)
  return s.map ? { w: Math.max(s.map.width, g.w), h: Math.max(s.map.height, g.h) } : g
}

export class Atmosphere {
  readonly tint = new Graphics()
  readonly dark = new Sprite()
  readonly fog = new Sprite()
  readonly #view = new FogView()
  #darkTex: Texture | null = null
  #fogTex: Texture | null = null
  #from: Tone = [255, 255, 255, 0, 0]
  #to: Tone = this.#from
  #changed = 0
  #toneScene = ''
  #lastTint = 0
  #lastFog = 0
  /** Пауза между кадрами мерцания; растёт, если отрисовка тьмы дорогая (большая карта). */
  #fogGap = 70
  /** В прошлом кадре кто-то шагал: после остановки нужен последний кадр. */
  #walked = false
  /** Глаза токенов сейчас и там, откуда они вышли: в пути видно и то, и другое. */
  #eyes = new Map<string, Eye>()
  #left = new Map<string, Eye>()

  constructor() {
    for (const layer of [this.tint, this.dark, this.fog]) layer.eventMode = 'none'
  }

  #tone(now: number): Tone {
    const step = Math.min(1, Math.max(0, (now - this.#changed) / 1450))
    const blend = step * step * (3 - 2 * step)
    return this.#from.map((n, i) => n + (this.#to[i] - n) * blend) as Tone
  }

  /** Новый оттенок и тьма сцены: переход идёт плавно. */
  setTone(scene: Scene, editing: boolean) {
    const tint = scene.atmosphere?.tint ?? '#ffffff'
    const rgb = parseInt(tint.slice(1), 16)
    const target: Tone = [(rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255, tint.toLowerCase() === '#ffffff' ? 0 : 0.22, scene.lighting.darkness]
    const now = performance.now()
    if (this.#toneScene !== scene.id || !this.#to.every((n, i) => n === target[i])) {
      this.#from = this.#toneScene === scene.id ? this.#tone(now) : target
      this.#to = target
      this.#changed = now
      this.#toneScene = scene.id
    }
    this.#paintTint(scene, editing, now)
  }

  #paintTint(scene: Scene, editing: boolean, now: number) {
    const [r, g, b, alpha, darkness] = this.#tone(now)
    const { w, h } = sceneSize(scene)
    this.tint.clear()
    if (!editing && scene.lighting.vision && darkness > 0.001) {
      this.tint.rect(0, 0, w, h).fill({ color: 0x131728, alpha: darkness * 0.19 })
    }
    if (!editing && alpha > 0.001) {
      const color = (Math.round(r) << 16) + (Math.round(g) << 8) + Math.round(b)
      this.tint.rect(0, 0, w, h).fill({ color, alpha })
    }
  }

  /** Плавный переход оттенка (кадр раз в ~40 мс). */
  tickTint(scene: Scene, editing: boolean, now: number) {
    if (now - this.#lastTint < 38 || now - this.#changed > 1550) return
    this.#lastTint = now
    this.#paintTint(scene, editing, now)
  }

  renderFog(scene: Scene, vision: VisionView, isMaster: boolean, editing: boolean, walking?: (token: string) => Pt | null) {
    const { w, h } = sceneSize(scene)
    // В редакторе мастер видит туман, но не тьму: чертить в темноте неудобно.
    const lighting = editing ? { ...scene.lighting, vision: false, darkness: 0 } : scene.lighting
    for (const eye of vision.eyes) {
      const last = eye.token ? this.#eyes.get(eye.token) : undefined
      if (last && (last.x !== eye.x || last.y !== eye.y)) this.#left.set(eye.token!, last)
      if (eye.token) this.#eyes.set(eye.token, eye)
    }
    const shown = walking ? followTokens(vision, walking, this.#left) : vision
    const now = performance.now()
    const on = this.#view.render({ w, h, grid: scene.grid, lighting, vision: shown, master: isMaster, flicker: now / 1000, visualDarkness: editing ? 0 : this.#tone(now)[4] })
    this.#darkTex = paint(this.dark, this.#view.dark, this.#darkTex, on.dark, w, h)
    this.#fogTex = paint(this.fog, this.#view.fog, this.#fogTex, on.fog, w, h)
  }

  /** Мерцание огня: перерисовываем тьму, пока на сцене есть живой огонь. */
  tickFog(scene: Scene, vision: VisionView, isMaster: boolean, editing: boolean, now: number, walking?: (token: string) => Pt | null) {
    const moving = !!walking && [...vision.lights, ...vision.eyes].some((x) => x.token && walking(x.token))
    // За шагающим героем обзор следует чаще, чем мерцает огонь.
    if (now - this.#lastFog < (moving ? this.#fogGap / 2 : this.#fogGap) || editing) return
    const fading = now - this.#changed < 1550
    const stopped = this.#walked && !moving
    this.#walked = moving
    if (!fading && !moving && !stopped && (!vision.lights.some((l) => l.flame) || (!scene.lighting.vision && scene.lighting.darkness <= 0.01))) return
    this.#lastFog = now
    this.renderFog(scene, vision, isMaster, editing, walking)
    // Не тратим на мерцание больше ~15% времени кадра.
    const cost = performance.now() - now
    this.#fogGap = Math.max(70, Math.min(400, cost * 7))
  }
}

/** Обзор и свет шагающего токена двигаются вместе с ним, а не ждут в конце пути. */
function followTokens(vision: VisionView, at: (token: string) => Pt | null, left: Map<string, Eye>): VisionView {
  let changed = false
  const follow = <T extends Pt & { poly: number[] }>(s: T, p: Pt): T =>
    ({ ...s, x: p.x, y: p.y, poly: s.poly.map((n, i) => n + (i % 2 ? p.y - s.y : p.x - s.x)) })
  const lights = vision.lights.map((l) => {
    const p = l.token ? at(l.token) : null
    if (!p || (p.x === l.x && p.y === l.y)) return l
    changed = true
    // При зрении стены отсекает обзор: сам свет в пути — просто круг.
    return vision.eyes.length ? { ...l, x: p.x, y: p.y, poly: circle(p, Math.max(l.bright, l.dim)) } : follow(l, p)
  })
  // Границы обзора считает сервер по стенам, поэтому их не сдвигаем: в пути
  // видно то, что видно из начала и из конца хода.
  const eyes = vision.eyes.flatMap((e) => {
    const p = e.token ? at(e.token) : null
    if (!p || (p.x === e.x && p.y === e.y)) return [e]
    changed = true
    const from = left.get(e.token!)
    const open = (from ? [e.poly, from.poly] : [e.poly]).map((poly) => ({ ...e, x: p.x, y: p.y, poly }))
    // За двумя поворотами героя не видно ни оттуда, ни отсюда — обзор вокруг него.
    return open.some((o) => inside(o.poly, p)) ? open : [...open, follow(e, p)]
  })
  return changed ? { ...vision, lights, eyes } : vision
}

function circle(p: Pt, r: number): number[] {
  return Array.from({ length: 64 }, (_, i) => (i * Math.PI) / 32).flatMap((a) => [p.x + r * Math.cos(a), p.y + r * Math.sin(a)])
}

function inside(poly: number[], p: Pt): boolean {
  let hit = false
  for (let i = 0, j = poly.length - 2; i < poly.length; j = i, i += 2) {
    const [ax, ay, bx, by] = [poly[i], poly[i + 1], poly[j], poly[j + 1]]
    if (ay > p.y !== by > p.y && p.x < ((bx - ax) * (p.y - ay)) / (by - ay) + ax) hit = !hit
  }
  return hit
}

/** Показать холст спрайтом на всю сцену (текстуру пересоздаём при смене размера). */
function paint(sp: Sprite, canvas: HTMLCanvasElement, tex: Texture | null, on: boolean, w: number, h: number): Texture | null {
  sp.visible = on
  if (!on) return tex
  if (!tex || tex.source.pixelWidth !== canvas.width || tex.source.pixelHeight !== canvas.height) {
    tex?.destroy(false)
    tex = new Texture({ source: new CanvasSource({ resource: canvas }) })
    sp.texture = tex
  } else tex.source.update()
  sp.position.set(0, 0)
  sp.width = w
  sp.height = h
  return tex
}
