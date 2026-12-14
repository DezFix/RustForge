// Слои света: тьма и туман (холсты FogView), оттенок времени суток. Осадки
// рисует слой эффектов доски (BoardFx). Плавные переходы и мерцание огня идут из цикла доски.
import { CanvasSource, Graphics, Sprite, Texture } from 'pixi.js'
import type { Scene } from '../../protocol/Scene'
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
    const shown = walking ? followTokens(vision, walking) : vision
    const now = performance.now()
    const on = this.#view.render({ w, h, grid: scene.grid, lighting, vision: shown, master: isMaster, flicker: now / 1000, visualDarkness: editing ? 0 : this.#tone(now)[4] })
    this.#darkTex = paint(this.dark, this.#view.dark, this.#darkTex, on.dark, w, h)
    this.#fogTex = paint(this.fog, this.#view.fog, this.#fogTex, on.fog, w, h)
  }

  /** Мерцание огня: перерисовываем тьму, пока на сцене есть живой огонь. */
  tickFog(scene: Scene, vision: VisionView, isMaster: boolean, editing: boolean, now: number, walking?: (token: string) => Pt | null) {
    if (now - this.#lastFog < this.#fogGap || editing) return
    const fading = now - this.#changed < 1550
    const moving = walking && vision.lights.some((l) => l.token && walking(l.token))
    if (!fading && !moving && (!vision.lights.some((l) => l.flame) || (!scene.lighting.vision && scene.lighting.darkness <= 0.01))) return
    this.#lastFog = now
    this.renderFog(scene, vision, isMaster, editing, walking)
    // Не тратим на мерцание больше ~15% времени кадра.
    const cost = performance.now() - now
    this.#fogGap = Math.max(70, Math.min(400, cost * 7))
  }
}

/** Свет, который несёт шагающий токен, двигается вместе с ним. */
function followTokens(vision: VisionView, at: (token: string) => Pt | null): VisionView {
  let changed = false
  const lights = vision.lights.map((l) => {
    if (!l.token) return l
    const p = at(l.token)
    if (!p) return l
    const dx = p.x - l.x
    const dy = p.y - l.y
    if (!dx && !dy) return l
    changed = true
    const poly = l.poly.slice()
    for (let i = 0; i + 1 < poly.length; i += 2) {
      poly[i] += dx
      poly[i + 1] += dy
    }
    return { ...l, x: p.x, y: p.y, poly }
  })
  return changed ? { ...vision, lights } : vision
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
