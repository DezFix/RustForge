// Слои света и погоды: тьма и туман (холсты FogView), оттенок времени суток,
// осадки. Плавные переходы и мерцание огня идут из общего цикла доски.
import { CanvasSource, Graphics, Sprite, Texture } from 'pixi.js'
import type { Scene } from '../../protocol/Scene'
import type { VisionView } from '../../protocol/VisionView'
import { FogView } from '../fogview'
import { cellCenter, gridExtent, hexCorners } from '../grid'
import { paintWeather } from '../weather'

type Tone = [number, number, number, number, number]

export function sceneSize(s: Scene) {
  const g = gridExtent(s.grid)
  return s.map ? { w: Math.max(s.map.width, g.w), h: Math.max(s.map.height, g.h) } : g
}

export class Atmosphere {
  readonly tint = new Graphics()
  readonly weather = new Graphics()
  readonly weatherMask = new Graphics()
  readonly dark = new Sprite()
  readonly fog = new Sprite()
  readonly #view = new FogView()
  #darkTex: Texture | null = null
  #fogTex: Texture | null = null
  #from: Tone = [255, 255, 255, 0, 0]
  #to: Tone = this.#from
  #changed = 0
  #toneScene = ''
  #lastWeather = 0
  #lastFog = 0
  /** Пауза между кадрами мерцания; растёт, если отрисовка тьмы дорогая (большая карта). */
  #fogGap = 70

  constructor() {
    for (const layer of [this.tint, this.weather, this.weatherMask, this.dark, this.fog]) layer.eventMode = 'none'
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

  /** Погода у игрока — только в открытых клетках. */
  maskWeather(scene: Scene, cells: [number, number][], isMaster: boolean) {
    const mask = this.weatherMask
    mask.clear()
    this.weather.mask = !isMaster && scene.lighting.fog ? mask : null
    if (!this.weather.mask) return
    const grid = scene.grid
    for (const [col, row] of cells) {
      const center = cellCenter(grid, col, row)
      if (grid.kind === 'hexRows' || grid.kind === 'hexCols') mask.poly(hexCorners(grid, center), true)
      else mask.rect(center.x - grid.size / 2, center.y - grid.size / 2, grid.size, grid.size)
    }
    mask.fill(0xffffff)
    if (cells.length === 0) this.weather.clear()
  }

  tickWeather(scene: Scene, vision: VisionView, isMaster: boolean, editing: boolean, now: number) {
    if (now - this.#lastWeather < 38) return
    this.#lastWeather = now
    const { atmosphere, lighting } = scene
    this.#paintTint(scene, editing, now)
    if (!atmosphere || editing || (!isMaster && lighting.fog && !vision.revealed.length)) {
      this.weather.clear()
      return
    }
    const { w, h } = sceneSize(scene)
    paintWeather(this.weather, atmosphere, w, h, now)
  }

  renderFog(scene: Scene, vision: VisionView, isMaster: boolean, editing: boolean) {
    const { w, h } = sceneSize(scene)
    // В редакторе мастер видит туман, но не тьму: чертить в темноте неудобно.
    const lighting = editing ? { ...scene.lighting, vision: false, darkness: 0 } : scene.lighting
    const now = performance.now()
    const on = this.#view.render({ w, h, grid: scene.grid, lighting, vision, master: isMaster, flicker: now / 1000, visualDarkness: editing ? 0 : this.#tone(now)[4] })
    this.#darkTex = paint(this.dark, this.#view.dark, this.#darkTex, on.dark, w, h)
    this.#fogTex = paint(this.fog, this.#view.fog, this.#fogTex, on.fog, w, h)
  }

  /** Мерцание огня: перерисовываем тьму, пока на сцене есть живой огонь. */
  tickFog(scene: Scene, vision: VisionView, isMaster: boolean, editing: boolean, now: number) {
    if (now - this.#lastFog < this.#fogGap || editing) return
    const fading = now - this.#changed < 1550
    if (!fading && (!vision.lights.some((l) => l.flame) || (!scene.lighting.vision && scene.lighting.darkness <= 0.01))) return
    this.#lastFog = now
    this.renderFog(scene, vision, isMaster, editing)
    // Не тратим на мерцание больше ~15% времени кадра.
    const cost = performance.now() - now
    this.#fogGap = Math.max(70, Math.min(400, cost * 7))
  }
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
