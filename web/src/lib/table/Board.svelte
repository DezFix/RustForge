<script lang="ts" module>
  /** Инструменты доски. В игре: select/ruler/ping; в редакторе мастера — все. */
  export type Tool = 'select' | 'ruler' | 'ping' | 'token' | 'object' | 'note' | 'calibrate' | 'wall' | 'door' | 'light' | 'fog'
  export type Selection = { kind: 'token' | 'object' | 'note' | 'wall' | 'light'; id: string } | null
  /** Кисть тумана: открыть или закрыть, поперечник в клетках. */
  export interface FogBrush { reveal: boolean; size: number }
  export interface Cell { col: number; row: number }
  /** Тип данных при перетаскивании заготовки из библиотеки на карту. */
  export const TEMPLATE_MIME = 'application/x-rustforge-template'
</script>

<script lang="ts">
  import { onMount } from 'svelte'
  import type { Portrait } from '../protocol/Portrait'
  import type { PlacedArea } from '../protocol/PlacedArea'
  import { conditionInfo } from './conditions'
  import { Application, CanvasSource, Container, FederatedPointerEvent, Graphics, Sprite, Text, Texture } from 'pixi.js'
  import type { Light } from '../protocol/Light'
  import type { Wall } from '../protocol/Wall'
  import type { WallBlocks } from '../protocol/WallBlocks'
  import type { WallDraft } from '../protocol/WallDraft'
  import { FogView } from './fogview'
  import type { Token } from '../protocol/Token'
  import type { Scene } from '../protocol/Scene'
  import type { SceneObject } from '../protocol/SceneObject'
  import type { Note } from '../protocol/Note'
  import type { TableLink, TableState } from './state.svelte'
  import { cellAt, cellCenter, cellDistance, gridExtent, hexCorners, type Pt } from './grid'

  let {
    table,
    link,
    tool,
    editing = false,
    selected = $bindable(null),
    onMoveToken,
    onMoveObject,
    onMoveNote,
    onPlace,
    onDropTemplate,
    onCalibrate,
    fogBrush = { reveal: true, size: 1 },
    wallBlocks = { movement: true, sight: true, light: true, sound: true },
    onWalls,
    onToggleDoor,
    onMoveLight,
    onFog,
  }: {
    table: TableState
    link: TableLink
    tool: Tool
    /** Режим «Редактирование» (мастер): чертёжная сетка, объекты и заметки активны. */
    editing?: boolean
    selected?: Selection
    onMoveToken: (t: Token, to: Cell) => void
    onMoveObject?: (o: SceneObject, x: number, y: number) => void
    onMoveNote?: (n: Note, x: number, y: number) => void
    /** Клик инструментом token/object/note: клетка и точка. */
    onPlace?: (tool: Tool, cell: Cell, at: Pt) => void
    onDropTemplate?: (templateId: string, cell: Cell) => void
    onCalibrate?: (rect: { x: number; y: number; w: number; h: number }) => void
    fogBrush?: FogBrush
    /** Что задерживают новые стены. */
    wallBlocks?: WallBlocks
    /** Нарисована ломаная стен (или дверь). */
    onWalls?: (walls: WallDraft[]) => void
    /** Клик по двери в режиме «Игра» (мастер). */
    onToggleDoor?: (w: Wall) => void
    onMoveLight?: (l: Light, x: number, y: number) => void
    /** Мазок кистью тумана. */
    onFog?: (cells: [number, number][], reveal: boolean) => void
  } = $props()

  const SERIF = 'Palatino Linotype, Book Antiqua, Georgia, serif'
  const BRASS = 0xe8c574
  const IRON = 0xa83a2c
  const CYAN = 0x66c6dd

  let host: HTMLDivElement
  let app: Application | null = $state(null)
  let world: Container
  let mapSprite: Sprite
  let gridG: Graphics
  let objectLayer: Container
  let tokenLayer: Container
  let noteLayer: Container
  let overlay: Container
  let tplLayer: Container
  let pingG: Graphics
  let darkSprite: Sprite
  let fogSprite: Sprite
  let wallG: Graphics
  let doorLayer: Container
  let lightLayer: Container
  let drawG: Graphics
  const fogView = new FogView()
  let darkTex: Texture | null = null
  let fogTex: Texture | null = null
  let mapAsset = ''
  let fitted = false
  let fittedScene = ''
  /** Мастер/игрок сам двигал или масштабировал вид — не вписываем заново. */
  let userMoved = false

  /** Своя линейка (рисуется сразу, остальным уходит с троттлингом). */
  let myRuler = $state<[number, number, number, number] | null>(null)
  let calib = $state<{ a: Pt; b: Pt } | null>(null)
  let dragId = $state<string | null>(null)

  interface View { root: Container; key: string }
  const tokenViews = new Map<string, View>()
  const objectViews = new Map<string, View>()
  const noteViews = new Map<string, View>()
  const doorViews = new Map<string, View>()
  const lightViews = new Map<string, View>()
  const textures = new Map<string, Promise<Texture>>()

  const isMaster = $derived(table.me?.isMaster ?? false)
  const layers = $derived(table.scene?.layers)
  const grid = () => table.scene!.grid
  const cell = () => table.scene?.grid.size ?? 70

  function sceneSize(s: Scene) {
    const g = gridExtent(s.grid)
    return s.map ? { w: Math.max(s.map.width, g.w), h: Math.max(s.map.height, g.h) } : g
  }

  // ---------- инициализация ----------
  onMount(() => {
    let destroyed = false
    const a = new Application()
    a.init({
      resizeTo: host,
      background: 0x050403,
      antialias: true,
      autoDensity: true,
      resolution: Math.min(window.devicePixelRatio || 1, 2),
    }).then(() => {
      if (destroyed) return a.destroy(true)
      host.appendChild(a.canvas)
      world = new Container()
      mapSprite = new Sprite()
      gridG = new Graphics()
      objectLayer = new Container()
      tokenLayer = new Container()
      noteLayer = new Container()
      overlay = new Container()
      tplLayer = new Container()
      pingG = new Graphics()
      darkSprite = new Sprite()
      fogSprite = new Sprite()
      wallG = new Graphics()
      doorLayer = new Container()
      lightLayer = new Container()
      drawG = new Graphics()
      for (const sp of [darkSprite, fogSprite]) sp.eventMode = 'none'
      wallG.eventMode = 'none'
      drawG.eventMode = 'none'
      world.addChild(mapSprite, objectLayer, gridG, darkSprite, fogSprite, wallG, doorLayer, lightLayer, tokenLayer, noteLayer, overlay, tplLayer, drawG, pingG)
      a.stage.addChild(world)
      a.stage.eventMode = 'static'
      a.stage.hitArea = a.screen
      a.stage.on('pointerdown', onStageDown)
      a.stage.on('globalpointermove', onMove)
      a.stage.on('pointerup', onUp)
      a.stage.on('pointerupoutside', onUp)
      a.canvas.addEventListener('wheel', onWheel, { passive: false })
      a.canvas.addEventListener('contextmenu', (e) => e.preventDefault())
      a.ticker.add(drawPings)
      app = a
    })
    // Окно могло быть скрыто при создании (у мастера) — следим за размером сами.
    const ro = new ResizeObserver(() => {
      if (!app) return
      app.resize()
      if ((!fitted || !userMoved) && table.scene) fit(table.scene)
    })
    ro.observe(host)
    return () => {
      ro.disconnect()
      destroyed = true
      if (app) app.destroy(true, { children: true })
      app = null
    }
  })

  // ---------- сцена: карта, сетка, слои ----------
  $effect(() => {
    const s = table.scene
    const ed = editing
    if (!app || !s) return
    if (s.id !== fittedScene) {
      fitted = false
      userMoved = false
    }
    drawGrid(s, ed)
    loadMap(s)
    if (!fitted) fit(s)
  })

  $effect(() => {
    const l = layers
    if (!app || !l) return
    // Видимость слоёв — удобство редактора мастера; игроки видят всё, кроме заметок.
    mapSprite.visible = !isMaster || l.background.visible
    objectLayer.visible = !isMaster || l.objects.visible
    tokenLayer.visible = !isMaster || l.tokens.visible
    noteLayer.visible = isMaster && l.notes.visible
  })

  // ---------- туман и тьма ----------
  $effect(() => {
    const s = table.scene
    const v = table.vision
    const master = isMaster
    const ed = editing
    if (!app || !s) return
    const { w, h } = sceneSize(s)
    // В редакторе мастер видит туман, но не тьму: чертить в темноте неудобно.
    const lighting = ed ? { ...s.lighting, vision: false, darkness: 0 } : s.lighting
    const on = fogView.render({ w, h, grid: s.grid, lighting, vision: v, master })
    darkTex = paint(darkSprite, fogView.dark, darkTex, on.dark, w, h)
    fogTex = paint(fogSprite, fogView.fog, fogTex, on.fog, w, h)
  })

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

  // ---------- стены и двери ----------
  const WALL = 0x66c6dd
  const DOOR = 0xf0d388
  $effect(() => {
    const walls = table.walls
    const ed = editing
    const sel = selected?.kind === 'wall' ? selected.id : null
    const show = isMaster && (layers?.walls.visible ?? true)
    void table.scene?.grid
    if (!app) return
    wallG.clear()
    const k = world.scale.x || 1
    if (show && ed) {
      for (const w of walls) {
        const color = w.door ? DOOR : WALL
        const width = Math.max(3, 4 / k) * (sel === w.id ? 1.8 : 1)
        const alpha = w.blocks.sight ? 1 : 0.55
        wallG.moveTo(w.x1, w.y1).lineTo(w.x2, w.y2).stroke({ width: width + 3 / k, color: 0x000000, alpha: 0.7 })
        wallG.moveTo(w.x1, w.y1).lineTo(w.x2, w.y2).stroke({ width, color: sel === w.id ? 0xffffff : color, alpha })
        if (w.door?.open) wallG.circle((w.x1 + w.x2) / 2, (w.y1 + w.y2) / 2, 6 / k).fill({ color: DOOR })
      }
      for (const w of walls) {
        for (const [x, y] of [[w.x1, w.y1], [w.x2, w.y2]]) wallG.circle(x, y, Math.max(3, 4 / k)).fill({ color: 0x0b1a20 }).stroke({ width: 1.5 / k, color: WALL })
      }
    }
    // Двери в игре: мастер открывает и закрывает их кликом.
    const seen = new Set<string>()
    if (show && !ed) {
      for (const w of walls) {
        if (!w.door) continue
        seen.add(w.id)
        const v = ensure(doorViews, doorLayer, w.id, (e) => onDoorDown(e, w.id))
        const key = [w.door.open, w.door.locked, w.x1, w.y1, w.x2, w.y2, cell()].join('|')
        if (v.key !== key) {
          v.key = key
          drawDoor(v.root, w)
        }
        v.root.cursor = 'pointer'
      }
    }
    prune(doorViews, seen)
  })

  function drawDoor(root: Container, w: Wall) {
    clear(root)
    const g = new Graphics()
    const open = !!w.door?.open
    const color = open ? 0x6fbf7a : DOOR
    g.moveTo(w.x1, w.y1).lineTo(w.x2, w.y2).stroke({ width: Math.max(3, cell() * 0.07), color, alpha: open ? 0.5 : 0.9 })
    const cx = (w.x1 + w.x2) / 2
    const cy = (w.y1 + w.y2) / 2
    const r = Math.max(9, cell() * 0.18)
    g.circle(cx, cy, r).fill({ color: 0x1a120c }).stroke({ width: 2, color })
    const icon = new Graphics().svg(`<svg viewBox="0 0 24 24"><path d="M6 21V4.5C6 3.7 6.7 3 7.5 3h9c.8 0 1.5.7 1.5 1.5V21M3 21h18" fill="none" stroke="#${color.toString(16)}" stroke-width="2.2"/></svg>`)
    const kk = (r * 1.2) / 24
    icon.scale.set(kk)
    icon.position.set(cx - 12 * kk, cy - 12 * kk)
    root.addChild(g, icon)
    root.hitArea = { contains: (x: number, y: number) => (x - cx) ** 2 + (y - cy) ** 2 <= (r + 4) ** 2 }
  }

  function onDoorDown(e: FederatedPointerEvent, id: string) {
    if (table.areaTemplate || e.button !== 0) return
    e.stopPropagation()
    const w = table.walls.find((x) => x.id === id)
    if (w) onToggleDoor?.(w)
  }

  // ---------- источники света (редактор) ----------
  $effect(() => {
    const list = table.lights
    const ed = editing
    const sel = selected?.kind === 'light' ? selected.id : null
    const drag = dragId
    const show = isMaster && ed && (layers?.lights.visible ?? true)
    const locked = !!layers?.lights.locked
    const s = table.scene
    if (!app || !s) return
    const seen = new Set<string>()
    if (show) {
      for (const l of list) {
        seen.add(l.id)
        const v = ensure(lightViews, lightLayer, l.id, (e) => onLightDown(e, l.id))
        const key = [l.bright, l.dim, l.color, sel === l.id, s.grid.size, s.grid.feet].join('|')
        if (v.key !== key) {
          v.key = key
          drawLight(v.root, l, sel === l.id)
        }
        v.root.eventMode = locked ? 'none' : 'static'
        v.root.cursor = 'move'
        if (drag !== l.id) v.root.position.set(l.x, l.y)
      }
    }
    prune(lightViews, seen)
  })

  function drawLight(root: Container, l: Light, isSel: boolean) {
    clear(root)
    const px = grid().size / Math.max(1, grid().feet)
    const color = parseInt(l.color.slice(1), 16) || 0xffcf7a
    const g = new Graphics()
    const outer = Math.max(l.bright, l.dim) * px
    if (outer > 0) g.circle(0, 0, outer).stroke({ width: 1.5, color: 0x9fe6f7, alpha: 0.55 })
    if (l.bright > 0 && l.bright < l.dim) g.circle(0, 0, l.bright * px).stroke({ width: 1.5, color: 0x9fe6f7, alpha: 0.9 })
    const r = Math.max(9, cell() * 0.18)
    g.circle(0, 0, r).fill({ color: 0x1a120c }).stroke({ width: isSel ? 3 : 2, color: isSel ? 0xffffff : color })
    g.circle(0, 0, r * 0.45).fill({ color })
    root.addChild(g)
    const label = new Text({
      text: `свет ${Math.max(l.bright, l.dim)} / ${l.bright} фт`,
      style: { fontFamily: 'Segoe UI, sans-serif', fontSize: Math.max(10, cell() * 0.18), fill: 0x9fe6f7, stroke: { color: 0x000000, width: 3 } },
    })
    label.anchor.set(0.5, 0)
    label.position.set(0, r + 4)
    root.addChild(label)
    root.hitArea = { contains: (x: number, y: number) => x * x + y * y <= (r + 4) ** 2 }
  }

  function onLightDown(e: FederatedPointerEvent, id: string) {
    if (table.areaTemplate || e.button !== 0 || (tool !== 'select' && tool !== 'light')) return
    e.stopPropagation()
    selected = { kind: 'light', id }
    startDrag(e, 'light', id, lightViews.get(id))
  }

  // ---------- рисование стен и кисть тумана ----------
  /** Точки текущей ломаной стен и курсор. */
  let wallPts = $state<Pt[]>([])
  let wallCursor = $state<Pt | null>(null)
  let wallDoor = $state(false)
  let lastClick = { at: 0, x: 0, y: 0 }
  let fogCells = $state<[number, number][]>([])

  /** Привязка к углам клеток (Shift — без привязки). */
  function snap(p: Pt, free: boolean): Pt {
    if (free) return { x: Math.round(p.x), y: Math.round(p.y) }
    const g = grid()
    if (g.kind === 'hexRows' || g.kind === 'hexCols') {
      const c = cellAt(g, p)
      const center = cellCenter(g, c.col, c.row)
      const pts = [center, ...hexCorners(g, center)]
      return pts.reduce((a, b) => ((b.x - p.x) ** 2 + (b.y - p.y) ** 2 < (a.x - p.x) ** 2 + (a.y - p.y) ** 2 ? b : a))
    }
    const s = g.size
    return { x: g.offsetX + Math.round((p.x - g.offsetX) / s) * s, y: g.offsetY + Math.round((p.y - g.offsetY) / s) * s }
  }

  function wallClick(local: Pt, e: FederatedPointerEvent) {
    const p = snap(local, e.shiftKey)
    const now = performance.now()
    const again = now - lastClick.at < 350 && Math.hypot(p.x - lastClick.x, p.y - lastClick.y) < 4
    lastClick = { at: now, x: p.x, y: p.y }
    if (!wallPts.length) wallDoor = tool === 'door' || e.altKey
    const last = wallPts[wallPts.length - 1]
    if (again || (last && Math.hypot(p.x - last.x, p.y - last.y) < 1)) {
      finishWalls()
      return
    }
    wallPts = [...wallPts, p]
    // Дверь — один отрезок.
    if (wallDoor && wallPts.length === 2) finishWalls()
  }

  /** Двойной клик, Enter или правый клик — ломаная готова. */
  export function finishWalls() {
    const pts = wallPts
    wallPts = []
    wallCursor = null
    if (pts.length < 2) return
    const drafts: WallDraft[] = []
    for (let i = 1; i < pts.length; i++) {
      drafts.push({
        x1: pts[i - 1].x, y1: pts[i - 1].y, x2: pts[i].x, y2: pts[i].y,
        blocks: { ...wallBlocks },
        door: wallDoor ? { open: false, locked: false } : null,
      })
    }
    onWalls?.(drafts)
  }

  export function cancelWalls() {
    wallPts = []
    wallCursor = null
  }

  /** Клетки под кистью тумана. */
  function brushCells(p: Pt): [number, number][] {
    const g = grid()
    const c = cellAt(g, p)
    const r = Math.floor((Math.max(1, fogBrush.size) - 1) / 2)
    const out: [number, number][] = []
    for (let dc = -r - 1; dc <= r + 1; dc++) {
      for (let dr = -r - 1; dr <= r + 1; dr++) {
        const cc = { col: c.col + dc, row: c.row + dr }
        if (cc.col < 0 || cc.row < 0 || cc.col >= g.cols || cc.row >= g.rows) continue
        if (cellDistance(g, c, cc) <= r) out.push([cc.col, cc.row])
      }
    }
    return out
  }

  function addFog(p: Pt) {
    const have = new Set(fogCells.map((c) => `${c[0]},${c[1]}`))
    const add = brushCells(p).filter((c) => !have.has(`${c[0]},${c[1]}`))
    if (add.length) fogCells = [...fogCells, ...add]
  }

  $effect(() => {
    const pts = wallPts
    const cur = wallCursor
    const door = wallDoor
    const cells = fogCells
    const reveal = fogBrush.reveal
    if (!app || !table.scene) return
    drawG.clear()
    const k = world.scale.x || 1
    if (pts.length) {
      const color = door ? DOOR : WALL
      drawG.moveTo(pts[0].x, pts[0].y)
      for (const p of pts.slice(1)) drawG.lineTo(p.x, p.y)
      if (cur) drawG.lineTo(cur.x, cur.y)
      drawG.stroke({ width: Math.max(3, 4 / k), color, alpha: 0.9 })
      for (const p of pts) drawG.circle(p.x, p.y, Math.max(3, 5 / k)).fill({ color })
    }
    const g = grid()
    for (const [col, row] of cells) {
      if (g.kind === 'hexRows' || g.kind === 'hexCols') drawG.poly(hexCorners(g, cellCenter(g, col, row)), true)
      else drawG.rect(g.offsetX + col * g.size, g.offsetY + row * g.size, g.size, g.size)
    }
    if (cells.length) drawG.fill({ color: reveal ? 0x9fe6f7 : 0x0e121e, alpha: reveal ? 0.25 : 0.6 })
  })

  /** Ближайшая стена к точке (для выбора в редакторе). */
  function wallAt(p: Pt): Wall | null {
    const tol = 8 / (world.scale.x || 1)
    let best: Wall | null = null
    let bestD = tol
    for (const w of table.walls) {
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


  /** Портрет героя для токена: галерея (SVG → холст) или загруженная картинка. */
  function portraitTexture(p: Portrait): Promise<Texture> {
    if (p.kind === 'upload') return texture(p.asset)
    const key = `gallery:${p.id}`
    let t = textures.get(key)
    if (!t) {
      t = (async () => {
        const img = new Image()
        img.src = `/portraits/${p.id}.svg`
        await img.decode()
        const canvas = document.createElement('canvas')
        canvas.width = canvas.height = 256
        canvas.getContext('2d')!.drawImage(img, 0, 0, 256, 256)
        return Texture.from(canvas)
      })()
      textures.set(key, t)
      t.catch(() => textures.delete(key))
    }
    return t
  }

  function texture(asset: string): Promise<Texture> {
    let t = textures.get(asset)
    if (!t) {
      t = link.mediaUrl(asset).then(async (url) => {
        const img = new Image()
        img.src = url
        await img.decode()
        return Texture.from(img)
      })
      textures.set(asset, t)
      t.catch(() => textures.delete(asset))
    }
    return t
  }

  async function loadMap(s: Scene) {
    const asset = s.map?.asset ?? ''
    if (asset === mapAsset) return
    mapAsset = asset
    if (!s.map) {
      mapSprite.texture = Texture.EMPTY
      return
    }
    try {
      const tex = await texture(asset)
      if (mapAsset !== asset || !table.scene?.map) return
      mapSprite.texture = tex
      mapSprite.width = table.scene.map.width
      mapSprite.height = table.scene.map.height
    } catch {
      table.flash('Не удалось загрузить карту.')
    }
  }

  function drawGrid(s: Scene, ed: boolean) {
    const g = s.grid
    const { w, h } = gridExtent(g)
    gridG.clear()
    if (!s.map) gridG.rect(0, 0, w, h).fill({ color: 0x2a2520 })
    if (g.kind === 'none' && !ed) return
    if (g.kind === 'hexRows' || g.kind === 'hexCols') {
      for (let c = 0; c < g.cols; c++) {
        for (let r = 0; r < g.rows; r++) gridG.poly(hexCorners(g, cellCenter(g, c, r)), true)
      }
    } else {
      for (let c = 0; c <= g.cols; c++) {
        const x = g.offsetX + c * g.size
        gridG.moveTo(x, g.offsetY).lineTo(x, g.offsetY + g.rows * g.size)
      }
      for (let r = 0; r <= g.rows; r++) {
        const y = g.offsetY + r * g.size
        gridG.moveTo(g.offsetX, y).lineTo(g.offsetX + g.cols * g.size, y)
      }
    }
    if (ed) gridG.stroke({ width: 1, color: CYAN, alpha: g.kind === 'none' ? 0.15 : 0.4 })
    else gridG.stroke({ width: 1, color: 0x000000, alpha: 0.45 })
  }

  function fit(s: Scene) {
    if (!app) return
    const { w, h } = sceneSize(s)
    const sw = app.screen.width
    const sh = app.screen.height
    if (sw < 10 || sh < 10) return
    const k = Math.min(sw / (w + 80), sh / (h + 80), 2)
    world.scale.set(k)
    world.position.set((sw - w * k) / 2, (sh - h * k) / 2)
    fitted = true
    fittedScene = s.id
  }

  // ---------- общие помощники для слоёв ----------
  function ensure(map: Map<string, View>, layer: Container, id: string, down: (e: FederatedPointerEvent) => void): View {
    let v = map.get(id)
    if (!v) {
      v = { root: new Container(), key: '' }
      v.root.eventMode = 'static'
      v.root.on('pointerdown', down)
      layer.addChild(v.root)
      map.set(id, v)
    }
    return v
  }

  function prune(map: Map<string, View>, seen: Set<string>) {
    for (const [id, v] of map) {
      if (!seen.has(id)) {
        v.root.destroy({ children: true })
        map.delete(id)
      }
    }
  }

  function clear(root: Container) {
    root.removeChildren().forEach((c) => c.destroy({ children: true }))
  }

  // ---------- токены ----------
  $effect(() => {
    const list = table.tokens
    const sel = selected?.kind === 'token' ? selected.id : null
    const drag = dragId
    const meId = table.me?.id
    const locked = isMaster && !!layers?.tokens.locked
    const ed = editing
    const s = table.scene
    const turn = table.turnToken
    if (!app || !s) return
    const seen = new Set<string>()
    for (const t of list) {
      seen.add(t.id)
      const portrait = table.hero(t.character)?.portrait ?? null
      const pkey = portrait ? (portrait.kind === 'gallery' ? portrait.id : portrait.asset) : ''
      const hpKey = t.hp ? `${t.hp.current}/${t.hp.max}/${t.hp.temp}` : (t.health ?? '')
      const key = [t.name, t.size, t.color, t.owner, t.hidden, sel === t.id, meId, s.grid.size, s.grid.kind, ed, pkey, hpKey, t.conditions.join(','), turn === t.id].join('|')
      const v = ensure(tokenViews, tokenLayer, t.id, (e) => onTokenDown(e, t.id))
      if (v.key !== key) {
        drawToken(v.root, t, sel === t.id, t.owner === meId, portrait, turn === t.id)
        v.key = key
      }
      v.root.eventMode = locked ? 'none' : 'static'
      v.root.cursor = table.canMove(t) ? 'grab' : 'pointer'
      if (drag !== t.id) {
        const p = cellCenter(s.grid, t.col, t.row, t.size)
        v.root.position.set(p.x, p.y)
      }
    }
    prune(tokenViews, seen)
  })

  function drawToken(root: Container, t: Token, isSel: boolean, mine: boolean, portrait: Portrait | null, isTurn: boolean) {
    clear(root)
    const r = (t.size * cell()) / 2 - Math.max(3, cell() * 0.06)
    const ring = t.owner ? BRASS : IRON
    const g = new Graphics()
    if (isTurn) {
      // Чей ход: тёплое свечение и золотое кольцо.
      g.circle(0, 0, r + 14).fill({ color: 0xf0a046, alpha: 0.22 })
      g.circle(0, 0, r + 10).stroke({ width: 2.5, color: 0xf0d388 })
    }
    g.circle(2, 4, r + 2).fill({ color: 0x000000, alpha: 0.55 })
    g.circle(0, 0, r + 2).fill({ color: ring })
    g.circle(0, 0, r - 1.5).fill({ color: 0x0c0907 })
    g.circle(0, 0, r - 3).fill({ color: t.color })
    g.circle(-r * 0.3, -r * 0.35, r * 0.55).fill({ color: 0xffffff, alpha: 0.12 })
    if (isSel) g.circle(0, 0, r + 7).stroke({ width: 2.5, color: editing ? CYAN : 0xf0d388 })
    if (mine && !isSel) g.circle(0, 0, r + 5).stroke({ width: 1.5, color: 0xf0d388, alpha: 0.6 })
    root.addChild(g)
    if (portrait) {
      // Портрет героя внутри медальона.
      const inner = r - 3
      const sprite = new Sprite()
      sprite.anchor.set(0.5)
      const mask = new Graphics().circle(0, 0, inner).fill({ color: 0xffffff })
      sprite.mask = mask
      root.addChild(mask, sprite)
      void portraitTexture(portrait).then((tex) => {
        if (sprite.destroyed) return
        sprite.texture = tex
        sprite.width = sprite.height = inner * 2
      })
    } else {
      const letter = new Text({
        text: (t.name.trim()[0] ?? '?').toUpperCase(),
        style: { fontFamily: SERIF, fontSize: Math.max(10, r * 0.95), fill: 0xffffff, stroke: { color: 0x000000, width: 3 } },
      })
      letter.anchor.set(0.5)
      root.addChild(letter)
    }
    const plate = new Text({
      text: t.name,
      style: { fontFamily: 'Segoe UI, sans-serif', fontSize: Math.max(10, cell() * 0.22), fill: 0xebe0cb, stroke: { color: 0x000000, width: 3 } },
    })
    plate.anchor.set(0.5, 0)
    plate.position.set(0, r + 6)
    root.addChild(plate)
    // Кольцо хитов (точные хиты — мастеру, игроку — у союзников).
    if (t.hp && t.hp.max > 0) {
      const ring = new Graphics()
      const rr = r + 5.5
      const frac = Math.max(0, Math.min(1, t.hp.current / t.hp.max))
      ring.circle(0, 0, rr).stroke({ width: 3.5, color: 0x2a0f0b })
      if (frac > 0) {
        ring.arc(0, 0, rr, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * frac).stroke({ width: 3.5, color: frac > 0.5 ? 0x6fbf7a : frac > 0.25 ? 0xe0a04a : 0xe0604a, cap: 'round' })
      }
      if (t.hp.temp > 0) ring.circle(0, 0, rr + 3.5).stroke({ width: 2, color: 0x8fb7ef, alpha: 0.9 })
      root.addChild(ring)
    }
    // Значки состояний по дуге справа сверху.
    t.conditions.slice(0, 5).forEach((id, i) => {
      const info = conditionInfo(id)
      if (!info) return
      const a = -Math.PI / 4 + (i * Math.PI) / 5
      const bx = Math.cos(a - Math.PI / 4) * (r + 2)
      const by = Math.sin(a - Math.PI / 4) * (r + 2)
      const br = Math.max(8, cell() * 0.15)
      const badge = new Graphics()
      badge.circle(0, 0, br).fill({ color: 0x1a120c }).stroke({ width: 1.5, color: info.color })
      const icon = new Graphics().svg(`<svg viewBox="0 0 24 24"><path d="${info.path}" fill="none" stroke="#${info.color.toString(16).padStart(6, '0')}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>`)
      const k = (br * 1.3) / 24
      icon.scale.set(k)
      icon.position.set(-12 * k, -12 * k)
      badge.addChild(icon)
      badge.position.set(bx, by)
      root.addChild(badge)
    })
    root.alpha = t.hidden ? 0.5 : 1
    if (t.hidden) {
      const tag = new Text({
        text: 'скрыт',
        style: { fontFamily: 'Segoe UI, sans-serif', fontSize: Math.max(9, cell() * 0.15), fill: 0xcbb8ff, stroke: { color: 0x000000, width: 3 } },
      })
      tag.anchor.set(0.5, 1)
      tag.position.set(0, -r - 6)
      root.addChild(tag)
    }
  }

  // ---------- объекты ----------
  $effect(() => {
    const list = table.objects
    const sel = selected?.kind === 'object' ? selected.id : null
    const drag = dragId
    const active = isMaster && editing && !layers?.objects.locked
    if (!app) return
    const seen = new Set<string>()
    for (const o of list) {
      seen.add(o.id)
      const v = ensure(objectViews, objectLayer, o.id, (e) => onObjectDown(e, o.id))
      const key = [o.asset, o.w, o.h, sel === o.id].join('|')
      if (v.key !== key) {
        v.key = key
        drawObject(v.root, o, sel === o.id)
      }
      v.root.eventMode = active ? 'static' : 'none'
      v.root.cursor = 'move'
      if (drag !== o.id) v.root.position.set(o.x, o.y)
    }
    prune(objectViews, seen)
  })

  function drawObject(root: Container, o: SceneObject, isSel: boolean) {
    clear(root)
    const sprite = new Sprite()
    sprite.width = o.w
    sprite.height = o.h
    root.addChild(sprite)
    texture(o.asset)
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

  // ---------- заметки мастера ----------
  $effect(() => {
    const list = table.notes
    const sel = selected?.kind === 'note' ? selected.id : null
    const drag = dragId
    const locked = !!layers?.notes.locked
    const ed = editing
    if (!app) return
    const seen = new Set<string>()
    for (const n of list) {
      seen.add(n.id)
      const v = ensure(noteViews, noteLayer, n.id, (e) => onNoteDown(e, n.id))
      const key = [n.title, sel === n.id, cell()].join('|')
      if (v.key !== key) {
        v.key = key
        drawNote(v.root, n, sel === n.id)
      }
      v.root.eventMode = locked ? 'none' : 'static'
      v.root.cursor = ed ? 'move' : 'pointer'
      if (drag !== n.id) v.root.position.set(n.x, n.y)
    }
    prune(noteViews, seen)
  })

  function drawNote(root: Container, n: Note, isSel: boolean) {
    clear(root)
    const r = Math.max(10, cell() * 0.24)
    const g = new Graphics()
    g.circle(1, 3, r).fill({ color: 0x000000, alpha: 0.5 })
    g.circle(0, 0, r).fill({ color: 0x1f1a2c }).stroke({ width: isSel ? 3 : 2, color: isSel ? 0xffffff : 0x9b7fe0 })
    g.circle(0, -r * 0.15, r * 0.32).stroke({ width: 2, color: 0xcbb8ff })
    g.moveTo(0, r * 0.2).lineTo(0, r * 0.55).stroke({ width: 2, color: 0xcbb8ff })
    root.addChild(g)
    const label = new Text({
      text: n.title,
      style: { fontFamily: 'Segoe UI, sans-serif', fontSize: Math.max(10, cell() * 0.2), fill: 0xcbb8ff, stroke: { color: 0x000000, width: 3 } },
    })
    label.anchor.set(0.5, 0)
    label.position.set(0, r + 4)
    root.addChild(label)
  }

  // ---------- линейки и калибровка ----------
  $effect(() => {
    const others = Object.entries(table.rulers)
    const mine = myRuler
    const c = calib
    const color = table.me?.color ?? '#f0d388'
    void table.scene?.grid
    if (!app || !table.scene) return
    clear(overlay)
    for (const [, r] of others) drawRuler(r.points, r.color)
    if (mine) drawRuler(mine, color)
    if (c) {
      const g = new Graphics()
      const x = Math.min(c.a.x, c.b.x)
      const y = Math.min(c.a.y, c.b.y)
      g.rect(x, y, Math.abs(c.b.x - c.a.x), Math.abs(c.b.y - c.a.y))
        .fill({ color: CYAN, alpha: 0.15 })
        .stroke({ width: 2 / (world.scale.x || 1), color: CYAN })
      overlay.addChild(g)
    }
  })

  function drawRuler(p: [number, number, number, number], color: string) {
    const g0 = grid()
    const a = cellCenter(g0, p[0], p[1])
    const b = cellCenter(g0, p[2], p[3])
    const g = new Graphics()
    // Не тоньше 3 и не мельче 16 экранных пикселей при любом масштабе.
    const k = world.scale.x || 1
    const w = Math.max(cell() * 0.05, 3 / k)
    g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: w + 3, color: 0x000000, alpha: 0.6 })
    g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: w, color })
    g.circle(a.x, a.y, w * 1.6).fill({ color })
    g.circle(b.x, b.y, w * 1.6).fill({ color })
    const cells = cellDistance(g0, { col: p[0], row: p[1] }, { col: p[2], row: p[3] })
    const label = new Text({
      text: `${cells * g0.feet} фт`,
      style: { fontFamily: SERIF, fontSize: Math.max(cell() * 0.3, 16 / k), fill: 0xf0d388, stroke: { color: 0x000000, width: Math.max(4, 4 / k) } },
    })
    label.anchor.set(0.5, 1.2)
    label.position.set(b.x, b.y - Math.max(cell() * 0.3, 10 / k))
    overlay.addChild(g, label)
  }

  // ---------- шаблон области заклинания ----------
  // Сфера, куб, цилиндр — один клик; конус и линия — клик в начале, второй задаёт направление.
  let tplA = $state<Pt | null>(null)
  let tplB = $state<Pt | null>(null)
  let tplDone = $state(false)
  let tplFor: unknown = null
  $effect(() => {
    const t = table.areaTemplate
    if (t !== tplFor) {
      tplFor = t
      tplA = null
      tplDone = false
    }
  })
  const directional = () => {
    const s = table.areaTemplate?.area.shape
    return s === 'cone' || s === 'line'
  }

  function templateClick(local: Pt) {
    if (!tplA || tplDone) {
      tplA = local
      tplB = local
      tplDone = !directional()
    } else {
      tplB = local
      tplDone = true
    }
    if (tplDone) shareTemplate()
  }

  /** Поставленный шаблон видят все на сцене. */
  function shareTemplate() {
    const t = table.areaTemplate
    if (!t || !tplA || !table.scene) return
    const b = tplB ?? tplA
    const area: PlacedArea = { shape: t.area.shape, feet: t.area.feet, label: t.label, x: tplA.x, y: tplA.y, tx: b.x, ty: b.y }
    link.send({ type: 'areaTemplate', sceneId: table.scene.id, template: area })
  }

  // Шаблон убрали — убрать и у остальных.
  let tplShared = false
  $effect(() => {
    const has = !!table.areaTemplate
    if (has) tplShared = true
    else if (tplShared && table.scene) {
      tplShared = false
      link.send({ type: 'areaTemplate', sceneId: table.scene.id, template: null })
    }
  })

  /** Нарисовать область заклинания. */
  function drawArea(layer: Container, shape: string, feet: number, label: string, o: Pt, tgt: Pt | null, color: number) {
    const g0 = grid()
    const k = g0.size / Math.max(1, g0.feet)
    const len = feet * k
    const g = new Graphics()
    const fill = { color, alpha: 0.24 }
    const stroke = { width: Math.max(2, 2 / (world.scale.x || 1)), color }
    let labelAt = o
    if (shape === 'sphere' || shape === 'cylinder') g.circle(o.x, o.y, len).fill(fill).stroke(stroke)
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
    const kk = world.scale.x || 1
    const text = new Text({
      text: `${label} · ${feet} фт`,
      style: { fontFamily: SERIF, fontSize: Math.max(cell() * 0.28, 15 / kk), fill: 0xffe0b0, stroke: { color: 0x000000, width: Math.max(4, 4 / kk) } },
    })
    text.anchor.set(0.5)
    text.position.set(labelAt.x, labelAt.y)
    layer.addChild(g, text)
  }

  $effect(() => {
    const t = table.areaTemplate
    const a = tplA
    const b = tplB
    const others = Object.values(table.areas)
    void tplDone
    void table.scene?.grid
    if (!app || !tplLayer) return
    clear(tplLayer)
    if (!table.scene) return
    for (const o of others) {
      const c = parseInt(o.color.slice(1), 16) || 0xffb24a
      drawArea(tplLayer, o.area.shape, o.area.feet, o.area.label, { x: o.area.x, y: o.area.y }, { x: o.area.tx, y: o.area.ty }, c)
    }
    if (t && (a || b)) drawArea(tplLayer, t.area.shape, t.area.feet, t.label, (a ?? b)!, a ? b : null, 0xffb24a)
  })

  // ---------- пинги ----------
  function drawPings() {
    pingG.clear()
    if (!table.scene) return
    const now = performance.now()
    for (const p of table.pings) {
      const t = (now - p.at) / 1600
      if (t > 1) continue
      const c = cellCenter(grid(), p.x, p.y)
      for (const k of [0, 0.35]) {
        const tt = t - k
        if (tt < 0) continue
        pingG.circle(c.x, c.y, cell() * (0.2 + tt * 1.4)).stroke({ width: 3, color: p.color, alpha: 1 - tt })
      }
      pingG.circle(c.x, c.y, cell() * 0.12).fill({ color: p.color, alpha: 1 - t })
    }
  }

  // ---------- ввод ----------
  type Mode =
    | { kind: 'none' }
    | { kind: 'pan'; sx: number; sy: number; wx: number; wy: number }
    | { kind: 'drag'; what: DragKind; id: string; dx: number; dy: number; moved: boolean }
    | { kind: 'ruler'; start: Cell }
    | { kind: 'calib' }
    | { kind: 'fog' }
  type DragKind = 'token' | 'object' | 'note' | 'light'
  let mode: Mode = { kind: 'none' }
  let rulerSentAt = 0

  const sceneId = () => table.scene?.id ?? ''

  function startDrag(e: FederatedPointerEvent, what: DragKind, id: string, v: View | undefined) {
    if (!v) return
    const p = world.toLocal(e.global)
    mode = { kind: 'drag', what, id, dx: v.root.x - p.x, dy: v.root.y - p.y, moved: false }
    dragId = id
    v.root.parent?.addChild(v.root) // наверх своего слоя
  }

  function onTokenDown(e: FederatedPointerEvent, id: string) {
    // Ставится шаблон области — клик достаётся ему (событие уйдёт сцене).
    if (table.areaTemplate) return
    if (e.button !== 0 || e.altKey || (tool !== 'select' && tool !== 'token')) return
    e.stopPropagation()
    selected = { kind: 'token', id }
    const t = table.tokens.find((x) => x.id === id)
    if (t && table.canMove(t)) startDrag(e, 'token', id, tokenViews.get(id))
  }

  function onObjectDown(e: FederatedPointerEvent, id: string) {
    // Ставится шаблон области — клик достаётся ему (событие уйдёт сцене).
    if (table.areaTemplate) return
    if (e.button !== 0 || e.altKey || tool !== 'select') return
    e.stopPropagation()
    selected = { kind: 'object', id }
    startDrag(e, 'object', id, objectViews.get(id))
  }

  function onNoteDown(e: FederatedPointerEvent, id: string) {
    // Ставится шаблон области — клик достаётся ему (событие уйдёт сцене).
    if (table.areaTemplate) return
    if (e.button !== 0 || e.altKey) return
    e.stopPropagation()
    selected = { kind: 'note', id }
    if (editing && tool === 'select') startDrag(e, 'note', id, noteViews.get(id))
  }

  function onStageDown(e: FederatedPointerEvent) {
    if (!table.scene) return
    const local = world.toLocal(e.global)
    const c = cellAt(grid(), local)
    if (table.areaTemplate) {
      if (e.button === 2) {
        table.areaTemplate = null
        return
      }
      if (e.button === 0 && !e.altKey) {
        templateClick(local)
        return
      }
    }
    // Стены и двери: клик — точка, двойной клик или правый — конец.
    if (tool === 'wall' || tool === 'door') {
      if (e.button === 0) {
        wallClick(local, e)
        return
      }
      if (e.button === 2 && wallPts.length) {
        finishWalls()
        return
      }
    }
    // В редакторе клик по стене выбирает её.
    if (editing && isMaster && tool === 'select' && e.button === 0 && !e.altKey && (layers?.walls.visible ?? true) && !layers?.walls.locked) {
      const w = wallAt(local)
      if (w) {
        selected = { kind: 'wall', id: w.id }
        return
      }
    }
    if (tool === 'fog' && e.button === 0 && isMaster) {
      mode = { kind: 'fog' }
      fogCells = []
      addFog(local)
      return
    }
    if (e.button === 1 || e.button === 2 || (e.button === 0 && tool === 'select' && !e.altKey)) {
      if (e.button === 0) selected = null
      mode = { kind: 'pan', sx: e.global.x, sy: e.global.y, wx: world.x, wy: world.y }
      return
    }
    if (e.button !== 0) return
    if (e.altKey || tool === 'ping') {
      link.send({ type: 'mapPing', sceneId: sceneId(), x: c.col, y: c.row })
      return
    }
    if (tool === 'ruler') {
      mode = { kind: 'ruler', start: c }
      myRuler = [c.col, c.row, c.col, c.row]
      return
    }
    if (tool === 'calibrate') {
      mode = { kind: 'calib' }
      calib = { a: local, b: local }
      return
    }
    onPlace?.(tool, c, local)
  }

  function onMove(e: FederatedPointerEvent) {
    if (table.areaTemplate && !tplDone) tplB = world.toLocal(e.global)
    if (mode.kind === 'pan') {
      userMoved = true
      world.position.set(mode.wx + e.global.x - mode.sx, mode.wy + e.global.y - mode.sy)
    } else if (mode.kind === 'drag') {
      const p = world.toLocal(e.global)
      const views = { token: tokenViews, object: objectViews, note: noteViews, light: lightViews }[mode.what]
      views.get(mode.id)?.root.position.set(p.x + mode.dx, p.y + mode.dy)
      mode.moved = true
    } else if (mode.kind === 'ruler') {
      const c = cellAt(grid(), world.toLocal(e.global))
      const next: [number, number, number, number] = [mode.start.col, mode.start.row, c.col, c.row]
      if (myRuler && next[2] === myRuler[2] && next[3] === myRuler[3]) return
      myRuler = next
      const now = performance.now()
      if (now - rulerSentAt > 50) {
        rulerSentAt = now
        link.send({ type: 'ruler', sceneId: sceneId(), points: next })
      }
    } else if (mode.kind === 'calib' && calib) {
      calib = { a: calib.a, b: world.toLocal(e.global) }
    } else if (mode.kind === 'fog') {
      addFog(world.toLocal(e.global))
    }
    if ((tool === 'wall' || tool === 'door') && wallPts.length) wallCursor = snap(world.toLocal(e.global), e.shiftKey)
  }

  function onUp() {
    if (mode.kind === 'drag') {
      const m = mode
      if (m.what === 'token') {
        const t = table.tokens.find((x) => x.id === m.id)
        const v = tokenViews.get(m.id)
        if (t && v) {
          const to = cellAt(grid(), { x: v.root.x, y: v.root.y }, t.size)
          const p = cellCenter(grid(), to.col, to.row, t.size)
          v.root.position.set(p.x, p.y)
          if (to.col !== t.col || to.row !== t.row) onMoveToken(t, to)
        }
      } else if (m.what === 'object' && m.moved) {
        const o = table.objects.find((x) => x.id === m.id)
        const v = objectViews.get(m.id)
        if (o && v) onMoveObject?.(o, Math.round(v.root.x), Math.round(v.root.y))
      } else if (m.what === 'note' && m.moved) {
        const n = table.notes.find((x) => x.id === m.id)
        const v = noteViews.get(m.id)
        if (n && v) onMoveNote?.(n, Math.round(v.root.x), Math.round(v.root.y))
      } else if (m.what === 'light' && m.moved) {
        const l = table.lights.find((x) => x.id === m.id)
        const v = lightViews.get(m.id)
        if (l && v) onMoveLight?.(l, Math.round(v.root.x), Math.round(v.root.y))
      }
      dragId = null
    } else if (mode.kind === 'ruler') {
      myRuler = null
      link.send({ type: 'ruler', sceneId: sceneId(), points: null })
    } else if (mode.kind === 'calib' && calib) {
      const { a, b } = calib
      calib = null
      const rect = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(b.x - a.x), h: Math.abs(b.y - a.y) }
      if (rect.w > 4 && rect.h > 4) onCalibrate?.(rect)
    } else if (mode.kind === 'fog') {
      const cells = fogCells
      fogCells = []
      if (cells.length) onFog?.(cells, fogBrush.reveal)
    }
    mode = { kind: 'none' }
  }

  function onWheel(e: WheelEvent) {
    e.preventDefault()
    if (!app) return
    userMoved = true
    const rect = app.canvas.getBoundingClientRect()
    const mx = e.clientX - rect.left
    const my = e.clientY - rect.top
    const before = world.toLocal({ x: mx, y: my })
    const k = Math.min(4, Math.max(0.15, world.scale.x * Math.exp(-e.deltaY * 0.0015)))
    world.scale.set(k)
    world.position.set(mx - before.x * k, my - before.y * k)
  }

  // ---------- перетаскивание из библиотеки ----------
  function onDragOver(e: DragEvent) {
    if (e.dataTransfer?.types.includes(TEMPLATE_MIME)) {
      e.preventDefault()
      e.dataTransfer.dropEffect = 'copy'
    }
  }

  function onDrop(e: DragEvent) {
    const id = e.dataTransfer?.getData(TEMPLATE_MIME)
    if (!id || !app || !table.scene) return
    e.preventDefault()
    const rect = app.canvas.getBoundingClientRect()
    const p = world.toLocal({ x: e.clientX - rect.left, y: e.clientY - rect.top })
    onDropTemplate?.(id, cellAt(grid(), p))
  }

  // ---------- для панели ----------
  export function zoomBy(f: number) {
    if (!app) return
    userMoved = true
    const cx = app.screen.width / 2
    const cy = app.screen.height / 2
    const before = world.toLocal({ x: cx, y: cy })
    const k = Math.min(4, Math.max(0.15, world.scale.x * f))
    world.scale.set(k)
    world.position.set(cx - before.x * k, cy - before.y * k)
  }

  export function fitScene() {
    userMoved = false
    if (table.scene) fit(table.scene)
  }

  /** Точка и клетка в центре экрана — куда ставить новое. */
  export function center(): { at: Pt; cell: Cell } {
    if (!app || !table.scene) return { at: { x: 0, y: 0 }, cell: { col: 0, row: 0 } }
    const at = world.toLocal({ x: app.screen.width / 2, y: app.screen.height / 2 })
    return { at, cell: cellAt(grid(), at) }
  }
</script>

<div
  class="board"
  bind:this={host}
  class:cross={tool !== 'select' && tool !== 'ping'}
  class:ping={tool === 'ping'}
  ondragover={onDragOver}
  ondrop={onDrop}
  role="application"
  aria-label="Карта сцены"
></div>

<style>
  .board { position: absolute; inset: 0; overflow: hidden; }
  .board :global(canvas) { display: block; }
  .board.cross { cursor: crosshair; }
  .board.ping { cursor: cell; }
</style>
