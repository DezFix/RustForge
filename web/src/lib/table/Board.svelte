<script lang="ts" module>
  /** Инструменты доски. В игре: select/target/ruler/ping/рисунки; в слоях правки мастера — остальные. */
  export type Tool = 'select' | 'target' | 'ruler' | 'ping' | 'token' | 'object' | 'chest' | 'note' | 'calibrate' | 'wall' | 'door' | 'light' | 'mechanism' | 'zone' | 'point' | 'sound' | 'fog' | 'surface' | 'erase'
    | 'drawFree' | 'drawRect' | 'drawEllipse' | 'drawText' | 'drawErase'
  export type Selection = { kind: 'token' | 'object' | 'note' | 'wall' | 'light' | 'mechanism' | 'zone'; id: string } | null
  /** Кисть тумана: открыть или закрыть, поперечник в клетках. */
  export interface FogBrush { reveal: boolean; size: number }
  export interface Cell { col: number; row: number }
  /** Прямоугольник токена на экране (для HUD), пиксели окна. */
  export interface ScreenRect { x: number; y: number; w: number; h: number }
  /** Тип данных при перетаскивании заготовки из библиотеки на карту. */
  export const TEMPLATE_MIME = 'application/x-rustforge-template'
</script>

<!-- Доска: собирает слои из ./board (токены, сцена, свет и туман, пометки, рисунки)
     и ведёт ввод. Все анимации идут через один общий цикл BoardLoop. -->
<script lang="ts">
  import { fill } from '../sheet/layout'
  import { ACTOR_MIME, BAG_MIME, MONSTER_MIME, giveBag, readBag } from './shell/catalog'
  import { MEDIA_MIME } from './media/media'
  import type { Intent } from '../intent'
  import { chestOf, shopOf } from '../economy/data'
  import { onMount } from 'svelte'
  import type { PlacedArea } from '../protocol/PlacedArea'
  import { automatedAreas, lifeStatus, OUT, tokenConditions } from './battle'
  import { wikiArtUrl } from '../wiki/art'
  import { Application, Circle, Container, FederatedPointerEvent, Graphics, Sprite, Texture } from 'pixi.js'
  import type { Light } from '../protocol/Light'
  import type { Mechanism } from '../protocol/Mechanism'
  import type { Zone } from '../protocol/Zone'
  import type { Wall } from '../protocol/Wall'
  import type { WallBlocks } from '../protocol/WallBlocks'
  import type { WallDraft } from '../protocol/WallDraft'
  import type { SurfaceKind } from '../protocol/SurfaceKind'
  import type { DrawingDraft } from '../protocol/DrawingDraft'
  import type { Token } from '../protocol/Token'
  import type { Scene } from '../protocol/Scene'
  import type { SceneObject } from '../protocol/SceneObject'
  import type { Note } from '../protocol/Note'
  import type { TableLink, TableState } from './state.svelte'
  import { cellAt, cellCenter, cellDistance, gridExtent, hexCorners, type Pt } from './grid'
  import { BoardLoop } from './board/loop'
  import { pinchZoom } from './board/pinch'
  import { Textures } from './board/textures'
  import { CYAN, clear, ensure, prune, type BoardCtx, type View } from './board/views'
  import { exhaustionOf, stealthOf } from './combat'
  import { TokenMotion, drawPiece, drawToken, stepCells } from './board/tokens'
  import { DOOR, WALL, drawDoor, drawLight, drawMechanism, drawZone, drawNote, drawTrapMark, drawObject, drawSound, drawWalls, reshape, wallAt, within, type Box, type Handle } from './board/props'
  import type { Grid } from '../protocol/Grid'
  import { Atmosphere, sceneSize } from './board/atmosphere'
  import { BattleEffects, drawArea, drawPath, drawPings, drawRuler } from './board/marks'
  import { drawDrawing, hitDrawing } from './board/drawings'

  let {
    table,
    link,
    tool,
    editing = false,
    selected = $bindable(null),
    targets = [],
    hudToken = null,
    onHudRect,
    onTarget,
    onMoveToken,
    onGuideHand,
    onShapeObject,
    gridPreview = null,
    onMoveNote,
    onPlace,
    onDropTemplate,
    onDropActor,
    onDropMonster,
    onDropMedia,
    onCalibrate,
    fogBrush = { reveal: true, size: 1 },
    wallBlocks = { movement: true, sight: true, light: true, sound: true },
    onWalls,
    onToggleDoor,
    onToggleLight,
    onSelectSound,
    onMoveLight,
    onUseMechanism,
    onZone,
    onMoveZone,
    onZoneClick,
    onFog,
    surfaceKind = null,
    onSurface,
    onDelete,
    onDraw,
    onEraseDrawing,
    onText,
    focus = null,
    multi = $bindable([]),
    onOpenToken,
    onRestart,
    drawColor = '',
    drawWidth = 0.1,
  }: {
    table: TableState
    link: TableLink
    tool: Tool
    /** Слой правки сцены (мастер): чертёжная сетка, объекты и заметки активны. */
    editing?: boolean
    selected?: Selection
    /** Мои цели (метка прицела). */
    targets?: string[]
    /** Токен, над которым открыт HUD: его прямоугольник уходит в `onHudRect` каждый кадр. */
    hudToken?: string | null
    onHudRect?: (rect: ScreenRect | null) => void
    onTarget?: (id: string) => void
    /** `quiet` — с Alt: зоны молчат (мастер). */
    onMoveToken: (t: Token, to: Cell, quiet?: boolean) => void
    onGuideHand: (caster: Token, to: Cell, moved: boolean) => void
    /** Объект передвинули, растянули или повернули. */
    onShapeObject?: (o: SceneObject, box: Partial<Box>) => void
    /** Сетка из окна сцены, ещё не применённая. */
    gridPreview?: Grid | null
    onMoveNote?: (n: Note, x: number, y: number) => void
    /** Щелчок инструментом token/object/note/…: клетка и точка. */
    onPlace?: (tool: Tool, cell: Cell, at: Pt) => void
    onDropTemplate?: (templateId: string, cell: Cell) => void
    /** Персонаж из каталога брошен на карту (мастер ставит его токен). */
    onDropActor?: (actorId: string, cell: Cell) => void
    /** Существо бестиария брошено на карту (`stat` — id без `monster/`). */
    onDropMonster?: (stat: string, cell: Cell) => void
    /** Картинка из медиатеки — в точку сцены. */
    onDropMedia?: (asset: string, at: { x: number; y: number }) => void
    onCalibrate?: (rect: { x: number; y: number; w: number; h: number }) => void
    fogBrush?: FogBrush
    /** Что задерживают новые стены. */
    wallBlocks?: WallBlocks
    /** Нарисована ломаная стен (или дверь). */
    onWalls?: (walls: WallDraft[]) => void
    /** Щелчок по двери в игре. */
    onToggleDoor?: (w: Wall) => void
    onToggleLight?: (l: Light) => void
    onSelectSound?: (id: string) => void
    onMoveLight?: (l: Light, x: number, y: number) => void
    /** Щелчок по механизму в игре. */
    onUseMechanism?: (m: Mechanism) => void
    /** Нарисована новая зона: прямоугольник клеток. */
    onZone?: (box: { col: number; row: number; w: number; h: number }) => void
    onMoveZone?: (z: Zone, col: number, row: number) => void
    /** Щелчок по переходу в игре; `true` — щелчок принят, `false` — уходит карте. */
    onZoneClick?: (z: Zone) => boolean
    /** Мазок кистью тумана. */
    onFog?: (cells: [number, number][], reveal: boolean) => void
    /** Что рисует кисть поверхности (`null` — стереть). */
    surfaceKind?: SurfaceKind | null
    onSurface?: (cells: [number, number][], kind: SurfaceKind | null) => void
    /** Ластик: удалить объект под курсором. */
    onDelete?: (sel: NonNullable<Selection>) => void
    /** Готов рисунок (линия или фигура). */
    onDraw?: (draft: DrawingDraft) => void
    onEraseDrawing?: (id: string) => void
    /** Подпись: где поставить (точка сцены и экрана). */
    onText?: (at: Pt, screen: Pt) => void
    /** Слой левого меню: в правке видны только его стены или свет, чтобы было понятно, что редактируется. */
    focus?: string | null
    /** Несколько выделенных токенов (рамка с Shift или Shift-щелчок, у мастера). */
    multi?: string[]
    /** Видеокарта сбросила картинку (окно свернули, сменился режим питания): пересоздать доску. */
    onRestart?: () => void
    /** Двойной щелчок по токену: окно героя или существа. */
    onOpenToken?: (t: Token) => void
    /** Цвет новых рисунков (`''` — цвет игрока). */
    drawColor?: string
    /** Толщина линии рисунка, доля клетки. */
    drawWidth?: number
  } = $props()

  let host: HTMLDivElement
  let app: Application | null = $state(null)
  let world: Container
  let mapSprite: Sprite
  let gridG: Graphics
  let floorG: Graphics
  let movementG: Graphics
  let objectLayer: Container
  let chestLayer: Container
  /** Крыши и кроны: выше токенов и тумана. */
  let roofLayer: Container
  let battleLayer: Container
  let soundLayer: Container
  let handLayer: Container
  let tokenLayer: Container
  let noteLayer: Container
  let overlay: Container
  let tplLayer: Container
  let drawingLayer: Container
  let pingG: Graphics
  let wallG: Graphics
  let doorLayer: Container
  let lightLayer: Container
  let mechanismLayer: Container
  let zoneLayer: Container
  let linkG: Graphics
  let drawG: Graphics
  let effects: BattleEffects
  const atmo = new Atmosphere()
  const loop = new BoardLoop()
  const textures = new Textures((asset) => link.mediaUrl(asset))
  let mapAsset = ''
  let fitted = false
  let fittedScene = ''
  /** Мастер или игрок сам двигал или масштабировал вид — не вписываем заново. */
  let userMoved = false
  let stopPinch: (() => void) | undefined

  /** Своя линейка (рисуется сразу, остальным уходит с троттлингом). */
  let myRuler = $state<[number, number, number, number] | null>(null)
  /** Клетка, куда сейчас тянут токен (для предпросмотра маршрута). */
  let dragTarget = $state<{ id: string; size: number; to: [number, number] } | null>(null)
  let previewSentAt = 0
  let previewTimer: ReturnType<typeof setTimeout> | undefined
  function sendPreview() {
    previewTimer = undefined
    const t = dragTarget
    if (!t) return
    previewSentAt = performance.now()
    link.send({ type: 'previewPath', id: t.id, col: t.to[0], row: t.to[1] })
  }
  let calib = $state<{ a: Pt; b: Pt } | null>(null)
  /** Рамка новой зоны (клетки) или зона, которую двигают. */
  let zoneBox = $state<{ from: Cell; to: Cell } | null>(null)
  let zoneShift = $state<{ id: string; dc: number; dr: number } | null>(null)
  /** Рамка выделения нескольких токенов. */
  let box = $state<{ a: Pt; b: Pt } | null>(null)
  let dragId = $state<string | null>(null)
  /** Рисунок, который ведут сейчас. */
  let sketch = $state<[number, number][] | null>(null)

  const handViews = new Map<string, View>()
  const tokenViews = new Map<string, View>()
  const objectViews = new Map<string, View>()
  const noteViews = new Map<string, View>()
  const doorViews = new Map<string, View>()
  const lightViews = new Map<string, View>()
  const mechanismViews = new Map<string, View>()
  const zoneViews = new Map<string, View>()
  const trapViews = new Map<string, View>()
  const soundViews = new Map<string, View>()
  const drawingViews = new Map<string, View>()
  const motion = new TokenMotion(tokenViews)

  const isMaster = $derived(table.me?.isMaster ?? false)
  const layers = $derived(table.scene?.layers)
  const grid = () => table.scene!.grid
  const cell = () => table.scene?.grid.size ?? 70
  const ctx: BoardCtx = { cell, feet: () => table.scene?.grid.feet ?? 5, scale: () => world?.scale.x || 1, editing: () => editing, names: () => table.setting('core', 'tokenNames', true) }
  const drawTool = $derived(tool === 'drawFree' || tool === 'drawRect' || tool === 'drawEllipse')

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
      floorG = new Graphics()
      movementG = new Graphics()
      objectLayer = new Container()
      chestLayer = new Container()
      roofLayer = new Container()
      objectLayer.sortableChildren = roofLayer.sortableChildren = true
      battleLayer = new Container()
      const battleG = new Graphics()
      battleLayer.eventMode = 'none'
      battleLayer.addChild(battleG)
      effects = new BattleEffects(ctx, battleLayer, battleG)
      soundLayer = new Container()
      tokenLayer = new Container()
      handLayer = new Container()
      noteLayer = new Container()
      overlay = new Container()
      // Области и подписи рисуются поверх карты, но не участвуют в выборе фигур.
      tplLayer = new Container({ eventMode: 'none' })
      drawingLayer = new Container()
      drawingLayer.eventMode = 'none'
      pingG = new Graphics()
      wallG = new Graphics()
      doorLayer = new Container()
      lightLayer = new Container()
      mechanismLayer = new Container()
      zoneLayer = new Container()
      linkG = new Graphics()
      linkG.eventMode = 'none'
      drawG = new Graphics()
      wallG.eventMode = 'none'
      drawG.eventMode = 'none'
      movementG.eventMode = 'none'
      world.addChild(floorG, mapSprite, objectLayer, gridG, atmo.tint, atmo.dark, drawingLayer, atmo.fog, movementG, zoneLayer, mechanismLayer, wallG, linkG, doorLayer, lightLayer, chestLayer, soundLayer, tplLayer, tokenLayer, handLayer, roofLayer, noteLayer, overlay, battleLayer, drawG, pingG)
      a.stage.addChild(world)
      a.stage.eventMode = 'static'
      a.stage.hitArea = a.screen
      a.stage.on('pointerdown', onStageDown)
      a.stage.on('globalpointermove', onMove)
      a.stage.on('pointerup', onUp)
      a.stage.on('pointerupoutside', (e: FederatedPointerEvent) => onUp(e, true))
      a.canvas.addEventListener('pointercancel', (e) => {
        if (mode.kind === 'tokenDrag' && mode.pointer === e.pointerId) cancelTokenDrag()
      })
      a.canvas.addEventListener('wheel', onWheel, { passive: false })
      stopPinch = pinchZoom(host, a.canvas, { start: dropGesture, move: pinch })
      a.canvas.addEventListener('contextmenu', (e) => e.preventDefault())
      // Свернули окно — видеокарта может сбросить контекст WebGL, и доска
      // остаётся пустой. Тогда она пересоздаётся сама, без перезагрузки страницы.
      a.canvas.addEventListener('webglcontextlost', (e) => {
        e.preventDefault()
        contextLost = true
      })
      a.canvas.addEventListener('webglcontextrestored', () => {
        if (contextLost) onRestart?.()
      })
      // Один общий цикл: каждый слой получает кадр отсюда.
      loop.add('pings', (now) => table.scene && drawPings(ctx, pingG, grid(), table.pings, now))
      loop.add('battle', (now) => table.scene && effects.tick(grid(), table.battleVisuals, now))
      loop.add('walks', (now) => motion.tick(now))
      loop.add('fog', (now) => table.scene && atmo.tickFog(table.scene, table.vision, isMaster, editing, now, (id) => motion.point(id)))
      loop.add('tint', (now) => table.scene && atmo.tickTint(table.scene, editing, now))
      loop.add('hud', () => reportHud())
      loop.attach(a.ticker)
      app = a
    })
    const wake = () => {
      if (document.visibilityState !== 'visible' || !app) return
      const gl = (app.renderer as unknown as { gl?: WebGLRenderingContext }).gl
      if (contextLost || gl?.isContextLost?.()) {
        onRestart?.()
        return
      }
      app.resize()
      app.render()
    }
    document.addEventListener('visibilitychange', wake)
    window.addEventListener('focus', wake)
    // Окно могло быть скрыто при создании (у мастера) — следим за размером сами.
    const ro = new ResizeObserver(() => {
      if (!app) return
      app.resize()
      if ((!fitted || !userMoved) && table.scene) fit(table.scene)
    })
    ro.observe(host)
    return () => {
      document.removeEventListener('visibilitychange', wake)
      window.removeEventListener('focus', wake)
      ro.disconnect()
      destroyed = true
      loop.detach()
      textures.stop()
      stopPinch?.()
      if (app) app.destroy(true, { children: true })
      app = null
    }
  })

  // ---------- HUD токена: положение на экране каждый кадр ----------
  let lastHud = ''
  function reportHud() {
    if (!onHudRect) return
    const v = hudToken ? tokenViews.get(hudToken) : undefined
    const t = hudToken ? table.tokens.find((x) => x.id === hudToken) : undefined
    if (!v || !t || !app) {
      if (lastHud) {
        lastHud = ''
        onHudRect(null)
      }
      return
    }
    const rect = app.canvas.getBoundingClientRect()
    const k = world.scale.x
    const size = t.size * cell() * k
    const x = rect.left + world.x + v.root.x * k - size / 2
    const y = rect.top + world.y + v.root.y * k - size / 2
    const key = `${Math.round(x)}|${Math.round(y)}|${Math.round(size)}`
    if (key === lastHud) return
    lastHud = key
    onHudRect({ x, y, w: size, h: size })
  }

  // ---------- сцена: карта, сетка, слои ----------
  $effect(() => {
    const s = table.scene
    const ed = editing
    const draft = gridPreview
    if (!app || !s) return
    if (s.id !== fittedScene) {
      fitted = false
      userMoved = false
    }
    drawGrid(draft ? { ...s, grid: draft } : s, ed || !!draft)
    loadMap(s)
    if (!fitted) fit(s)
  })

  $effect(() => {
    const l = layers
    if (!app || !l) return
    // Видимость слоёв — удобство мастера; игроки видят всё, кроме заметок.
    mapSprite.visible = !isMaster || l.background.visible
    objectLayer.visible = !isMaster || l.objects.visible
    roofLayer.visible = chestLayer.visible = objectLayer.visible
    handLayer.visible = tokenLayer.visible = !isMaster || l.tokens.visible
    noteLayer.visible = isMaster && l.notes.visible
  })

  $effect(() => {
    const move = table.turnMovement
    const scene = table.scene
    if (!app) return
    movementG.clear()
    if (editing || !move || !scene || tool !== 'select') return
    const g = scene.grid
    for (const [col, row] of [...move.cells, move.origin]) {
      const origin = col === move.origin[0] && row === move.origin[1]
      const p = cellCenter(g, col, row)
      if (g.kind === 'hexRows' || g.kind === 'hexCols') {
        const corners = hexCorners(g, p).map((q) => ({ x: p.x + (q.x - p.x) * 0.96, y: p.y + (q.y - p.y) * 0.96 }))
        movementG.poly(corners, true)
      } else {
        const inset = Math.min(2, g.size / 8)
        movementG.rect(p.x - g.size / 2 + inset, p.y - g.size / 2 + inset, g.size - 2 * inset, g.size - 2 * inset)
      }
      movementG.fill({ color: 0xe8c574, alpha: origin ? 0.34 : 0.12 })
        .stroke({ color: 0xe8c574, alpha: origin ? 0.92 : 0.45, width: origin ? 2.5 : 1 })
    }
  })

  // ---------- свет, туман, погода ----------
  $effect(() => {
    const scene = table.scene
    if (!app || !scene) return
    void scene.atmosphere
    void scene.lighting
    atmo.setTone(scene, editing)
  })

  // ---------- стены и двери ----------
  $effect(() => {
    const walls = isMaster ? table.walls : (table.vision.doors ?? [])
    const ed = editing
    const sel = selected?.kind === 'wall' ? selected.id : null
    const show = isMaster && (layers?.walls.visible ?? true)
    const mine = !ed || !focus || focus === 'walls'
    void table.scene?.grid
    if (!app) return
    wallG.clear()
    if (show && ed && mine) drawWalls(ctx, wallG, walls, sel)
    // Двери в игре: щелчок открывает и закрывает.
    const seen = new Set<string>()
    if ((show || !isMaster) && !ed) {
      for (const w of walls) {
        if (!w.door) continue
        seen.add(w.id)
        const v = ensure(doorViews, doorLayer, w.id, (e) => onDoorDown(e, w.id))
        const key = [w.door.open, w.door.locked, w.door.secret, w.x1, w.y1, w.x2, w.y2, cell()].join('|')
        if (v.key !== key) {
          v.key = key
          drawDoor(ctx, v.root, w)
        }
        v.root.cursor = 'pointer'
      }
    }
    prune(doorViews, seen)
  })

  function knock(e: FederatedPointerEvent, target: string) {
    const pick = table.summonPick
    if (!pick?.knock || e.button !== 0 || e.altKey) return false
    e.stopPropagation()
    link.send({ type: 'useAction', hero: pick.hero, action: 'spell:knock', target, choice: pick.choice })
    table.summonPick = null
    return true
  }

  function onDoorDown(e: FederatedPointerEvent, id: string) {
    if (knock(e, 'door:' + id)) return
    if (table.summonPick?.hand) return
    if (table.areaTemplate || tool !== 'select' || e.button !== 0) return
    e.stopPropagation()
    const w = (isMaster ? table.walls : table.vision.doors).find((x) => x.id === id)
    if (w) onToggleDoor?.(w)
  }

  // ---------- источники света ----------
  $effect(() => {
    const list = table.lights
    const ed = editing
    const sel = selected?.kind === 'light' ? selected.id : null
    const drag = dragId
    const show = isMaster && (layers?.lights.visible ?? true) && (!ed || !focus || focus === 'lights')
    const locked = !!layers?.lights.locked
    const s = table.scene
    if (!app || !s) return
    const seen = new Set<string>()
    if (show) {
      for (const l of list) {
        seen.add(l.id)
        const v = ensure(lightViews, lightLayer, l.id, (e) => onLightDown(e, l.id))
        const key = [l.bright, l.dim, l.color, l.hidden, l.disabled, l.name, ed, sel === l.id, s.grid.size, s.grid.feet].join('|')
        if (v.key !== key) {
          v.key = key
          drawLight(ctx, v.root, l, sel === l.id, s.grid.size / Math.max(1, s.grid.feet))
        }
        v.root.eventMode = locked && ed ? 'none' : 'static'
        v.root.cursor = ed ? 'move' : 'pointer'
        if (drag !== l.id) v.root.position.set(l.x, l.y)
      }
    }
    prune(lightViews, seen)
  })

  function onLightDown(e: FederatedPointerEvent, id: string) {
    if (table.summonPick?.hand) return
    if (table.areaTemplate) return
    if (removable(e, { kind: 'light', id })) return
    if (e.button !== 0 || (tool !== 'select' && tool !== 'light')) return
    e.stopPropagation()
    if (!editing) {
      const light = table.lights.find((l) => l.id === id)
      if (light) onToggleLight?.(light)
      return
    }
    selected = { kind: 'light', id }
    startDrag(e, 'light', id, lightViews.get(id))
  }

  // ---------- механизмы ----------
  $effect(() => {
    const list = table.mechanisms
    const ed = editing
    const sel = selected?.kind === 'mechanism' ? selected.id : null
    const master = isMaster
    const show = !master || (layers?.walls.visible ?? true)
    const s = table.scene
    if (!app || !s) return
    const seen = new Set<string>()
    if (show) {
      for (const m of list) {
        seen.add(m.id)
        const v = ensure(mechanismViews, mechanismLayer, m.id, (e) => onMechanismDown(e, m.id))
        const key = [m.kind, m.on, m.hidden, m.label, ed, sel === m.id, s.grid.size].join('|')
        if (v.key !== key) {
          v.key = key
          drawMechanism(ctx, textures, v.root, m, sel === m.id, master)
        }
        // Плиту в игре не нажимают: щелчок уходит карте и токенам.
        v.root.eventMode = !ed && m.kind === 'plate' ? 'none' : 'static'
        v.root.cursor = 'pointer'
        const c = cellCenter(s.grid, m.col, m.row)
        v.root.position.set(c.x, c.y)
      }
    }
    prune(mechanismViews, seen)
    // Связи выбранного механизма — линии к дверям и свету (только мастеру).
    linkG.clear()
    const m = sel ? list.find((x) => x.id === sel) : undefined
    if (master && m) {
      const from = cellCenter(s.grid, m.col, m.row)
      for (const l of m.links) {
        const to = l.target.kind === 'door'
          ? table.walls.filter((w) => w.id === l.target.id).map((w) => ({ x: (w.x1 + w.x2) / 2, y: (w.y1 + w.y2) / 2 }))[0]
          : table.lights.filter((x) => x.id === l.target.id).map((x) => ({ x: x.x, y: x.y }))[0]
        if (!to) continue
        linkG.moveTo(from.x, from.y).lineTo(to.x, to.y).stroke({ width: 2 / (world?.scale.x || 1), color: 0xe8c574, alpha: 0.85 })
        linkG.circle(to.x, to.y, Math.max(6, s.grid.size * 0.12)).stroke({ width: 2, color: 0xe8c574 })
      }
    }
  })

  // ---------- зоны ----------
  $effect(() => {
    const list = table.zones
    // Зоны правятся в своей группе инструментов и не мешают щелчкам в других.
    const ed = editing && focus === 'zones'
    const play = !editing
    const sel = selected?.kind === 'zone' ? selected.id : null
    const master = isMaster
    const shift = zoneShift
    const s = table.scene
    if (!app || !s) return
    const seen = new Set<string>()
    for (const z of list) {
      // Открытое событие игроку показывать нечем: у него нет вида.
      if (!master && z.what.kind !== 'passage') continue
      seen.add(z.id)
      const v = ensure(zoneViews, zoneLayer, z.id, (e) => onZoneDown(e, z.id))
      const key = [z.name, z.w, z.h, z.hidden, z.off, z.what.kind, ed, sel === z.id, master, s.grid.size].join('|')
      if (v.key !== key) {
        v.key = key
        drawZone(ctx, v.root, z, sel === z.id, master, ed)
      }
      v.root.eventMode = ed || (play && z.what.kind === 'passage') ? 'static' : 'none'
      v.root.cursor = ed ? 'move' : 'pointer'
      const [dc, dr] = shift?.id === z.id ? [shift.dc, shift.dr] : [0, 0]
      v.root.position.set(s.grid.offsetX + (z.col + dc) * s.grid.size, s.grid.offsetY + (z.row + dr) * s.grid.size)
    }
    prune(zoneViews, seen)
  })

  function onZoneDown(e: FederatedPointerEvent, id: string) {
    if (table.summonPick || table.areaTemplate || table.attackPick || drawTool) return
    if (removable(e, { kind: 'zone', id })) return
    if (e.button !== 0 || e.altKey || tool !== 'select') return
    const z = table.zones.find((x) => x.id === id)
    if (!z) return
    if (editing) {
      e.stopPropagation()
      selected = { kind: 'zone', id }
      mode = { kind: 'zoneDrag', id, start: cellAt(grid(), world.toLocal(e.global)) }
    } else if (onZoneClick?.(z)) e.stopPropagation()
  }

  // Найденные ловушки — метки у игроков (мастер видит заметки-ловушки).
  $effect(() => {
    const list = isMaster ? [] : table.traps
    void table.scene?.grid
    if (!app) return
    const seen = new Set<string>()
    for (const t of list) {
      seen.add(t.id)
      const v = ensure(trapViews, mechanismLayer, `trap:${t.id}`, () => {})
      v.root.eventMode = 'none'
      const key = [t.armed, cell()].join('|')
      if (v.key !== key) {
        v.key = key
        drawTrapMark(ctx, v.root, t)
      }
      v.root.position.set(t.x, t.y)
    }
    prune(trapViews, new Set([...seen].map((id) => `trap:${id}`)))
  })

  function onMechanismDown(e: FederatedPointerEvent, id: string) {
    if (table.summonPick?.hand) return
    if (table.areaTemplate || drawTool) return
    if (removable(e, { kind: 'mechanism', id })) return
    if (e.button !== 0 || e.altKey || tool !== 'select') return
    e.stopPropagation()
    if (editing) {
      selected = { kind: 'mechanism', id }
      return
    }
    const m = table.mechanisms.find((x) => x.id === id)
    if (m) onUseMechanism?.(m)
  }

  // ---------- звуки на карте ----------
  let lastSoundClick = { id: '', at: 0 }
  $effect(() => {
    const sources = isMaster ? table.scene?.audio?.sources ?? [] : []
    if (!app) return
    const ids = new Set<string>()
    for (const s of sources) {
      const id = s.track.id
      ids.add(id)
      const v = ensure(soundViews, soundLayer, id, (event) => {
        if (event.button !== 0) return
        // Щелчок инструментом «Выбор» или двойной щелчок любым — открыть редактор звука.
        const now = performance.now()
        const double = lastSoundClick.id === id && now - lastSoundClick.at < 400
        lastSoundClick = { id, at: now }
        if (tool !== 'select' && !double) return
        event.stopPropagation()
        onSelectSound?.(id)
      })
      const key = `${s.enabled}|${s.hidden}|${cell()}`
      if (v.key !== key) {
        v.key = key
        drawSound(ctx, v.root, s)
      }
      v.root.position.set(s.x, s.y)
      v.root.cursor = 'pointer'
    }
    prune(soundViews, ids)
  })

  // ---------- рисунки ----------
  $effect(() => {
    const list = table.drawings
    if (!app) return
    const seen = new Set<string>()
    for (const d of list) {
      seen.add(d.id)
      const v = ensure(drawingViews, drawingLayer, d.id, () => {})
      v.root.eventMode = 'none'
      const key = [d.shape, d.color, d.width, d.text, d.points.length, d.points[0], d.points.at(-1)].join('|')
      if (v.key !== key) {
        v.key = key
        drawDrawing(v.root, d)
      }
    }
    prune(drawingViews, seen)
  })

  $effect(() => {
    const pts = sketch
    const shape = tool
    const color = drawColor || (table.me?.color ?? '#ffffff')
    void drawWidth
    if (!app) return
    const preview = overlay.getChildByLabel('sketch') as Container | null
    preview?.destroy({ children: true })
    if (!pts || pts.length < 2) return
    const c = new Container({ label: 'sketch' })
    drawDrawing(c, { shape: shape === 'drawRect' ? 'rect' : shape === 'drawEllipse' ? 'ellipse' : 'free', points: shape === 'drawFree' ? pts : [pts[0], pts.at(-1)!], width: sketchWidth(), color, text: '' })
    overlay.addChild(c)
  })

  const sketchWidth = () => Math.min(60, Math.max(2, Math.round(cell() * drawWidth)))

  // ---------- рисование стен и кисть тумана ----------
  /** Точки текущей ломаной стен и курсор. */
  let wallPts = $state<Pt[]>([])
  let wallCursor = $state<Pt | null>(null)
  let wallDoor = $state(false)
  let lastClick = { at: 0, x: 0, y: 0 }
  let fogCells = $state<[number, number][]>([])
  let surfaceCells = $state<[number, number][]>([])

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

  /** Двойной щелчок, Enter или правый щелчок — ломаная готова. */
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
        door: wallDoor ? { open: false, locked: false, secret: false } : null,
      })
    }
    onWalls?.(drafts)
  }

  /** Идёт рисование стены (поставлена хотя бы одна точка). */
  export function wallsPending() {
    return wallPts.length > 0
  }

  export function cancelWalls() {
    wallPts = []
    wallCursor = null
    sketch = null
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

  /** Прошлая точка кисти: быстрая протяжка закрашивает и клетки между событиями мыши. */
  let brushLast: Pt | null = null
  function brush(p: Pt, add: (p: Pt) => void) {
    const from = brushLast
    brushLast = p
    if (!from) return add(p)
    const step = Math.max(4, grid().size / 3)
    const n = Math.min(400, Math.ceil(Math.hypot(p.x - from.x, p.y - from.y) / step))
    for (let i = 1; i <= n; i++) add({ x: from.x + ((p.x - from.x) * i) / n, y: from.y + ((p.y - from.y) * i) / n })
    if (n === 0) add(p)
  }

  function addSurface(p: Pt) {
    const [col, row] = [cellAt(grid(), p).col, cellAt(grid(), p).row]
    if (!surfaceCells.some(([c, r]) => c === col && r === row)) surfaceCells = [...surfaceCells, [col, row]]
  }

  $effect(() => {
    const pts = wallPts
    const cur = wallCursor
    const door = wallDoor
    const cells = fogCells
    const reveal = fogBrush.reveal
    const surfaces = table.scene?.surfaces ?? []
    const painting = surfaceCells
    const paintKind = surfaceKind
    if (!app || !table.scene) return
    drawG.clear()
    const k = world.scale.x || 1
    const sg = grid()
    for (const kind of ['slow', 'ice'] as const) {
      let any = false
      for (const s of surfaces) {
        if (s.kind !== kind) continue
        any = true
        if (sg.kind === 'hexRows' || sg.kind === 'hexCols') drawG.poly(hexCorners(sg, cellCenter(sg, s.col, s.row)), true)
        else drawG.rect(sg.offsetX + s.col * sg.size, sg.offsetY + s.row * sg.size, sg.size, sg.size)
      }
      if (any) drawG.fill({ color: kind === 'slow' ? 0xd08a2a : 0x4fc3ff, alpha: 0.38 })
    }
    for (const [col, row] of painting) {
      if (sg.kind === 'hexRows' || sg.kind === 'hexCols') drawG.poly(hexCorners(sg, cellCenter(sg, col, row)), true)
      else drawG.rect(sg.offsetX + col * sg.size, sg.offsetY + row * sg.size, sg.size, sg.size)
    }
    if (painting.length) drawG.fill({ color: paintKind === 'ice' ? 0x4fc3ff : 0xd08a2a, alpha: 0.55 })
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

  async function loadMap(s: Scene) {
    const asset = s.map?.asset ?? ''
    if (asset === mapAsset) return
    mapAsset = asset
    if (!s.map) {
      textures.stop()
      mapSprite.texture = Texture.EMPTY
      return
    }
    try {
      const tex = await textures.map(asset)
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
    // Пол сцены без карты — под объектами, сетка — над ними.
    floorG.clear()
    if (!s.map) floorG.rect(0, 0, w, h).fill({ color: 0x2a2724 })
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

  // ---------- токены ----------
  $effect(() => {
    const list = table.tokens
    const sel = selected?.kind === 'token' ? selected.id : null
    const group = new Set(multi)
    const meId = table.me?.id
    const locked = isMaster && !!layers?.tokens.locked
    const ed = editing
    const s = table.scene
    const turn = table.turnToken
    const defs = table.gameSystem?.resources ?? []
    const barColor = (id: string) => {
      const hex = defs.find((d) => d.id === id)?.color
      return hex && /^#[0-9a-f]{6}$/i.test(hex) ? parseInt(hex.slice(1), 16) : 0x6fbf7a
    }
    const aimed = new Set(targets)
    if (!app || !s) return
    const seen = new Set<string>()
    for (const t of list) {
      seen.add(t.id)
      const heroCard = table.hero(t.character)
      const beast = t.effects?.find(e => e.condition.startsWith('polymorph:'))?.condition.slice(10)
      const portrait = beast ? { kind: 'art' as const, article: 'monster/' + beast } : heroCard?.look ?? heroCard?.portrait ?? null
      const pkey = portrait ? JSON.stringify(portrait) : ''
      const asset = t.image ?? (t.stat ? table.monsterArt[t.stat] : undefined)
      const artUrl = t.stat ? wikiArtUrl(`monster/${t.stat}`) : undefined
      const hpKey = t.bars.map((id) => { const v = t.resources[id]; return v ? `${id}:${v.current}/${v.max}/${v.temp}` : id }).join(',') + (t.health ?? '')
      const stealth = stealthOf(table, t)
      const note = stealth === undefined ? undefined : `прячется · ${stealth}`
      // Аура паладина гаснет, когда он недееспособен.
      const downed = lifeStatus(t) !== null || tokenConditions(t).some((id) => OUT.includes(id))
      const heroAura = downed ? 0 : heroCard?.aura ?? 0
      const key = [heroAura, t.name, t.size, t.color, t.owner, t.hidden, !!shopOf(t), sel === t.id || group.has(t.id), meId, s.grid.size, s.grid.kind, ed, pkey, asset, artUrl, hpKey, lifeStatus(t), tokenConditions(t).join(','), turn === t.id, aimed.has(t.id), table.setting('core', 'tokenNames', true), t.elevation, t.facing, t.aura?.feet, t.aura?.color, s.grid.feet, t.disposition, t.character, exhaustionOf(t), note].join('|')
      const v = ensure(tokenViews, tokenLayer, t.id, (e) => onTokenDown(e, t.id))
      if (v.key !== key) {
        const builtIn = () => artUrl ? textures.image(`wiki:${artUrl}`, () => artUrl) : null
        v.art = portrait ? textures.portrait(portrait) : asset ? textures.asset(asset).catch(builtIn) : builtIn()
        const kneeling = lifeStatus(t) === 'Без сознания' || lifeStatus(t) === 'Стабилен'
        if (v.kneeling === false && kneeling) v.fallStarted = performance.now()
        if (!kneeling) {
          v.fallStarted = undefined
          v.root.scale.y = 1
        } else if (v.fallStarted === undefined) v.root.scale.y = 0.82
        v.kneeling = kneeling
        drawToken(ctx, v.root, t, { selected: sel === t.id || group.has(t.id), mine: t.owner === meId, turn: turn === t.id, targeted: aimed.has(t.id), barColor, weary: exhaustionOf(t), note, aura: heroAura }, v.art)
        v.key = key
      }
      v.root.eventMode = locked ? 'none' : 'static'
      v.root.cursor = (ed ? table.canMove(t) : table.canWalk(t)) ? 'grab' : 'pointer'
      const p = cellCenter(s.grid, t.col, t.row, t.size)
      const from = v.cell
      const route = table.takeWalk(t.id)
      const walks = motion.walks
      if (!v.seen) {
        v.root.position.set(p.x, p.y)
        v.seen = true
      } else if (route) {
        const w = walks.get(t.id)
        const first = route[0]
        const last = route.at(-1)
        if (route.length < 2 || !first || !last || last[0] !== t.col || last[1] !== t.row) {
          walks.delete(t.id)
          v.root.position.set(p.x, p.y)
        } else {
          const points = route.map(([col, row]) => cellCenter(s.grid, col, row, t.size))
          if (w && w.toCol === first[0] && w.toRow === first[1]) {
            w.path.push(...points.slice(1))
            w.toCol = t.col
            w.toRow = t.row
          } else {
            v.root.position.set(points[0].x, points[0].y)
            walks.set(t.id, { path: points, toCol: t.col, toRow: t.row, start: performance.now(), step: 150 })
          }
        }
      } else if (Math.hypot(v.root.x - p.x, v.root.y - p.y) > 0.5) {
        const w = walks.get(t.id)
        if (!w || w.toCol !== t.col || w.toRow !== t.row) {
          // Правки мастера приходят без игрового маршрута.
          const cells = from ? stepCells(from.col, from.row, t.col, t.row) : []
          const path = [{ x: v.root.x, y: v.root.y }, ...cells.map(([c, r]) => cellCenter(s.grid, c, r, t.size)), p]
          const step = Math.min(150, 1400 / Math.max(1, path.length - 1))
          walks.set(t.id, { path, toCol: t.col, toRow: t.row, start: performance.now(), step })
        }
      }
      v.cell = { col: t.col, row: t.row }
    }
    prune(tokenViews, seen)
  })

  // Туман — после токенов: к этому кадру уже известно, кто шагает, и обзор
  // не мелькнёт в конце пути.
  $effect(() => {
    const s = table.scene
    const v = table.vision
    const master = isMaster
    const ed = editing
    if (!app || !s) return
    atmo.renderFog(s, v, master, ed, (id) => motion.point(id))
  })

  // ---------- объекты ----------
  $effect(() => {
    const list = table.objects
    const sel = selected?.kind === 'object' ? selected.id : null
    const drag = dragId
    const active = isMaster && editing && !layers?.objects.locked
    const changed = sizing
    const dark = table.scene?.lighting.darkness ?? 0
    // Под чьей крышей стоят свои токены: игроку она не мешает.
    const inside = isMaster || !table.scene ? [] : table.tokens.filter((t) => table.isMine(t)).map((t) => cellCenter(grid(), t.col, t.row, t.size))
    if (!app) return
    const seen = new Set<string>()
    // Ночь темнит крыши так же, как землю.
    roofLayer.tint = Math.round(255 * (1 - dark * 0.6)) * 0x010101
    for (const raw of list) {
      const o = changed?.id === raw.id ? { ...raw, ...changed.box } : raw
      seen.add(o.id)
      const layer = chestOf(o) ? chestLayer : o.roof ? roofLayer : objectLayer
      const v = ensure(objectViews, layer, o.id, (e) => onObjectDown(e, o.id))
      if (v.root.parent !== layer) layer.addChild(v.root)
      const handles = active && sel === o.id
      const key = [o.asset, o.w, o.h, o.hidden, o.roof, chestOf(o)?.name, chestOf(o)?.locked, chestOf(o)?.opened, chestOf(o)?.hidden, sel === o.id, handles].join('|')
      if (v.key !== key) {
        v.key = key
        drawObject(textures, v.root, o, sel === o.id, handles ? (e, h) => onHandleDown(e, o.id, h) : undefined)
      }
      v.root.zIndex = o.order ?? 0
      v.root.pivot.set(o.w / 2, o.h / 2)
      v.root.angle = o.rotation ?? 0
      if (o.roof && !chestOf(o)) {
        v.root.visible = !inside.some((p) => within(o, p))
        // Мастеру видно, что под крышей.
        v.root.alpha = !isMaster ? 1 : sel === o.id ? 0.85 : 0.4
      } else {
        v.root.visible = true
      }
      v.root.eventMode = active || (!editing && chestOf(o)) ? 'static' : 'none'
      v.root.cursor = editing ? 'move' : 'pointer'
      if (drag !== o.id) v.root.position.set(o.x + o.w / 2, o.y + o.h / 2)
    }
    prune(objectViews, seen)
  })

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
      const key = [n.title, n.mechanism?.kind, n.mechanism?.kind === 'trap' && n.mechanism.armed, sel === n.id, cell()].join('|')
      if (v.key !== key) {
        v.key = key
        drawNote(ctx, v.root, n, sel === n.id)
      }
      v.root.eventMode = locked ? 'none' : 'static'
      v.root.cursor = ed ? 'move' : 'pointer'
      if (drag !== n.id) v.root.position.set(n.x, n.y)
    }
    prune(noteViews, seen)
  })

  // ---------- линейки и калибровка ----------
  $effect(() => {
    const others = Object.entries(table.rulers)
    const mine = myRuler
    const c = calib ?? box
    const fresh = zoneBox
    const color = table.me?.color ?? '#e6cf9c'
    void table.scene?.grid
    if (!app || !table.scene) return
    const keep = overlay.getChildByLabel('sketch')
    for (const child of [...overlay.children]) if (child !== keep) child.destroy({ children: true })
    for (const [, r] of others) drawRuler(ctx, overlay, grid(), r.points, r.color)
    if (mine) drawRuler(ctx, overlay, grid(), mine, color)
    const target = dragTarget
    const pv = table.pathPreview
    if (target && pv && pv.token === target.id && pv.to[0] === target.to[0] && pv.to[1] === target.to[1]) {
      drawPath(ctx, overlay, grid(), pv.path, target.size, pv.feet, pv.reachable, pv.to)
    }
    if (fresh) {
      const r = zoneRect(fresh)
      const { size, offsetX, offsetY } = grid()
      overlay.addChild(new Graphics().rect(offsetX + r.col * size, offsetY + r.row * size, r.w * size, r.h * size)
        .fill({ color: CYAN, alpha: 0.18 })
        .stroke({ width: 2 / (world.scale.x || 1), color: CYAN }))
    }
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

  /** Прямоугольник клеток рамки, обрезанный краями сцены. */
  function zoneRect(b: { from: Cell; to: Cell }) {
    const g = grid()
    const fit = (n: number, max: number) => Math.max(0, Math.min(max - 1, n))
    const [x1, x2] = [fit(Math.min(b.from.col, b.to.col), g.cols), fit(Math.max(b.from.col, b.to.col), g.cols)]
    const [y1, y2] = [fit(Math.min(b.from.row, b.to.row), g.rows), fit(Math.max(b.from.row, b.to.row), g.rows)]
    return { col: x1, row: y1, w: x2 - x1 + 1, h: y2 - y1 + 1 }
  }

  function handOf(t: Token) {
    if (!t.effects?.some(e => e.condition === 'mage-hand')) return
    return (t as { mageHand?: Cell }).mageHand
  }

  function handPiece(root: Container, selected: boolean) {
    return drawPiece(ctx, root, { size: 1, name: 'Волшебная рука', color: '#265270', owner: null, disposition: 'friendly' },
      { selected, mine: false, turn: false, targeted: false },
      textures.portrait({ kind: 'art', article: 'spell/mage-hand' }))
  }

  function onHandDown(e: FederatedPointerEvent, id: string) {
    if (mode.kind !== 'none' || e.button !== 0 || e.altKey || tool !== 'select') return
    if (table.areaTemplate || table.attackPick) return
    const caster = table.tokens.find(t => t.id === id)
    const view = handViews.get(id)
    if (!caster || !view || !handOf(caster) || !table.canMove(caster)) return
    e.stopPropagation()
    table.summonPick = null
    selected = null
    startTokenDrag(e, caster, view, true)
  }

  // У руки своя фишка, но нет собственного хода и пути по земле.
  $effect(() => {
    if (!app || !table.scene) return
    const g = grid()
    const seen = new Set<string>()
    const occupied = new Set<string>()
    for (const caster of table.tokens) {
      const hand = handOf(caster)
      if (!hand) continue
      seen.add(caster.id)
      const v = ensure(handViews, handLayer, caster.id, e => onHandDown(e, caster.id))
      const p = cellCenter(g, hand.col, hand.row)
      const cellId = hand.col + '/' + hand.row
      const shared = occupied.has(cellId) || table.tokens.some(t =>
        hand.col >= t.col && hand.col < t.col + t.size && hand.row >= t.row && hand.row < t.row + t.size)
        || table.objects.some(o => chestOf(o) && Math.abs(o.x + o.w / 2 - p.x) < g.size / 2 && Math.abs(o.y + o.h / 2 - p.y) < g.size / 2)
      const key = [g.size, ctx.names(), shared].join('/')
      if (v.key !== key) {
        const { plate } = handPiece(v.root, false)
        if (shared) plate.visible = false
        v.root.hitArea = new Circle(0, 0, g.size * 0.46)
        v.key = key
      }
      occupied.add(cellId)
      const offset = shared ? g.size * 0.29 : 0
      v.root.position.set(p.x + offset, p.y - offset)
      v.root.scale.set(shared ? 0.62 : 1)
      v.root.alpha = caster.hidden ? 0.5 : 1
      const pick = table.summonPick
      const guiding = pick?.hand?.guide && pick.hero === caster.character
      const active = table.canMove(caster) && !editing && tool === 'select' && !table.areaTemplate
        && !table.attackPick && (!pick || guiding) && !(isMaster && layers?.tokens.locked)
      v.root.eventMode = active ? 'static' : 'none'
      v.root.cursor = active ? 'grab' : 'default'
    }
    prune(handViews, seen)
  })

  // ---------- шаблон области ----------
  // Сфера, куб, цилиндр — один щелчок; конус и линия — щелчок в начале, второй задаёт направление.
  let tplA = $state<Pt | null>(null)
  let tplB = $state<Pt | null>(null)
  let tplDone = $state(false)
  let tplFor: unknown = null
  $effect(() => {
    const t = table.areaTemplate
    if (t !== tplFor) {
      tplFor = t
      tplA = null
      tplB = null
      tplDone = false
    }
  })
  const directional = () => {
    const s = table.areaTemplate?.area.shape
    return s === 'cone' || s === 'line'
  }

  function templateClick(local: Pt) {
    // Несколько областей («Огненная буря», «Метеоритный дождь»): каждый
    // следующий щелчок добавляет центр, пока не наберётся нужное число.
    const count = table.areaTemplate?.area.count ?? 1
    const placed = table.placedArea
    if (count > 1 && tplDone && placed && !directional()) {
      const more = placed.more ?? []
      if (more.length + 1 >= count) return table.flash(`Все области (${count}) уже стоят. Щёлкните «Сотворить» или правой кнопкой — заново.`)
      table.placedArea = { ...placed, more: [...more, [local.x, local.y]] }
      return
    }
    if (!tplA || tplDone) {
      table.placedArea = null
      table.areaPreview = null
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
    table.placedArea = area
    if (!t.moveImage && !t.ability && (!t.spell || !automatedAreas.has(t.spell))) {
      tplShared = true
      link.send({ type: 'areaTemplate', sceneId: table.scene.id, template: area })
    }
  }

  // Шаблон убрали — убрать и у остальных.
  let tplShared = false
  $effect(() => {
    const has = !!table.areaTemplate
    if (!has && tplShared && table.scene) {
      tplShared = false
      link.send({ type: 'areaTemplate', sceneId: table.scene.id, template: null })
    }
  })

  $effect(() => {
    const t = table.areaTemplate
    const a = tplA
    const b = tplB
    const preview = table.areaPreview
    const others = Object.values(table.areas)
    void tplDone
    void table.scene?.grid
    if (!app || !tplLayer) return
    clear(tplLayer)
    if (!table.scene) return
    const g0 = grid()
    for (const source of table.tokens) {
      const images = (source as {images?: Record<string, PlacedArea>}).images
      if (images) for (const e of source.effects) {
        const a = images[e.condition]
        if (!a) continue
        const known = table.me?.isMaster || table.chat.some(c => c.author.id === table.me?.id && c.buttons?.some(b => b.id === 'discerned:' + e.condition))
        drawArea(ctx, tplLayer, g0, a.shape, a.feet, known ? a.label + ' · иллюзия' : a.label, { x: a.x, y: a.y }, { x: a.tx, y: a.ty }, known ? 0xb49ae6 : 0xc0aa83, a.more)
      }
      const area = source.concentration?.area
      if (area) drawArea(ctx, tplLayer, g0, area.shape, area.feet, area.label,
        { x: area.x, y: area.y }, { x: area.tx, y: area.ty }, 0xb49ae6, area.more)
    }
    const handCell = table.summonPick?.hand?.cell
    if (handCell) {
      const at = cellCenter(g0, handCell[0], handCell[1])
      const preview = new Container()
      handPiece(preview, true)
      preview.position.set(at.x, at.y)
      preview.alpha = 0.7
      tplLayer.addChild(preview)
    }
    /** Излучение: круг от края токена; токена не видно — шаблон не рисуется. */
    const follow = (area: PlacedArea, color: number) => {
      const token = table.tokens.find((x) => x.id === area.follow)
      if (!token) return
      const at = cellCenter(g0, token.col, token.row, token.size)
      drawArea(ctx, tplLayer, g0, 'sphere', area.feet + (token.size * g0.feet) / 2, area.label, at, null, color)
    }
    for (const o of others) {
      const c = parseInt(o.color.slice(1), 16) || 0xffb24a
      if (o.area.follow) follow(o.area, c)
      else drawArea(ctx, tplLayer, g0, o.area.shape, o.area.feet, o.area.label, { x: o.area.x, y: o.area.y }, { x: o.area.tx, y: o.area.ty }, c, o.area.more)
    }
    if (t && table.placedArea?.follow) {
      follow(table.placedArea, 0xffb24a)
    } else if (t && preview && table.placedArea) {
      const area = preview.area
      drawArea(ctx, tplLayer, g0, area.shape, area.feet, area.label, { x: area.x, y: area.y }, { x: area.tx, y: area.ty }, 0xffb24a, table.placedArea.more ?? area.more)
      const rings = new Graphics()
      const hit = new Set(preview.targets)
      for (const token of table.tokens) {
        if (!hit.has(token.id)) continue
        const p = cellCenter(g0, token.col, token.row, token.size)
        rings.circle(p.x, p.y, cell() * token.size * 0.49)
          .stroke({ color: 0xff715a, width: Math.max(2, 2 / world.scale.x) })
      }
      tplLayer.addChild(rings)
    } else if (t && (a || b)) {
      drawArea(ctx, tplLayer, g0, t.area.shape, t.area.feet, t.label, (a ?? b)!, a ? b : null, 0xffb24a, table.placedArea?.more)
    }
  })

  // ---------- ввод ----------
  type Mode =
    | { kind: 'none' }
    | { kind: 'pan'; sx: number; sy: number; wx: number; wy: number }
    | { kind: 'tokenDrag'; hand?: boolean; quiet?: boolean; id: string; pointer: number; scene: string; editing: boolean; tool: Tool; dx: number; dy: number; ghost: Container }
    | { kind: 'drag'; what: DragKind; id: string; dx: number; dy: number; moved: boolean; x: number; y: number }
    | { kind: 'handle'; id: string; handle: Handle; from: Box }
    | { kind: 'ruler'; start: Cell }
    | { kind: 'calib' }
    | { kind: 'zone' }
    | { kind: 'zoneDrag'; id: string; start: Cell }
    | { kind: 'box' }
    | { kind: 'fog' }
    | { kind: 'surface' }
    | { kind: 'sketch' }
  type DragKind = 'object' | 'note' | 'light'
  let mode: Mode = { kind: 'none' }
  let rulerSentAt = 0

  const sceneId = () => table.scene?.id ?? ''

  function startDrag(e: FederatedPointerEvent, what: DragKind, id: string, v: View | undefined) {
    if (!v || mode.kind === 'tokenDrag') return
    const p = world.toLocal(e.global)
    mode = { kind: 'drag', what, id, dx: v.root.x - p.x, dy: v.root.y - p.y, moved: false, x: v.root.x, y: v.root.y }
    dragId = id
    // Порядок объектов задан мастером; остальное — наверх своего слоя.
    if (what !== 'object') v.root.parent?.addChild(v.root)
  }

  function startTokenDrag(e: FederatedPointerEvent, token: Token, view: View, hand = false, quiet = false) {
    const ghost = new Container({ eventMode: 'none', visible: false })
    if (hand) handPiece(ghost, true)
    else drawToken(ctx, ghost, token, { selected: true, mine: false, turn: false, targeted: false }, view.art ?? null)
    ghost.alpha *= 0.48
    ghost.scale.copyFrom(view.root.scale)
    world.addChild(ghost)
    const p = world.toLocal(e.global)
    mode = {
      kind: 'tokenDrag', hand, quiet, id: token.id, pointer: e.pointerId, scene: sceneId(), editing, tool, ghost,
      dx: view.root.x - p.x, dy: view.root.y - p.y,
    }
  }

  export function cancelTokenDrag() {
    if (mode.kind !== 'tokenDrag') return
    mode.ghost.destroy({ children: true })
    mode = { kind: 'none' }
    dragTarget = null
    clearTimeout(previewTimer)
    previewTimer = undefined
    table.pathPreview = null
  }

  $effect(() => {
    const scene = sceneId()
    const currentTool = tool
    const inEditor = editing
    if (mode.kind === 'tokenDrag'
      && (mode.scene !== scene || mode.tool !== currentTool || mode.editing !== inEditor)) cancelTokenDrag()
  })

  /** Второй палец: начатое первым не доводится до конца. */
  function dropGesture() {
    if (mode.kind === 'tokenDrag') return cancelTokenDrag()
    if (mode.kind === 'drag') {
      const views = { object: objectViews, note: noteViews, light: lightViews }[mode.what]
      views.get(mode.id)?.root.position.set(mode.x, mode.y)
      dragId = null
    } else if (mode.kind === 'handle') {
      sizing = null
    } else if (mode.kind === 'ruler') {
      myRuler = null
      link.send({ type: 'ruler', sceneId: sceneId(), points: null })
    }
    calib = null
    box = null
    zoneBox = null
    zoneShift = null
    fogCells = []
    surfaceCells = []
    sketch = null
    mode = { kind: 'none' }
  }

  /** Точка под пальцами остаётся под ними, масштаб меняется с расстоянием. */
  function pinch(from: Pt, to: Pt, k: number) {
    userMoved = true
    const point = world.toLocal(from)
    const scale = Math.min(4, Math.max(0.15, world.scale.x * k))
    world.scale.set(scale)
    world.position.set(to.x - point.x * scale, to.y - point.y * scale)
  }

  /** Правая или средняя кнопка, а также левая по пустому месту — двигают карту. */
  function startPan(e: FederatedPointerEvent) {
    mode = { kind: 'pan', sx: e.global.x, sy: e.global.y, wx: world.x, wy: world.y }
  }

  /** Ластик (левая кнопка): удалить объект под курсором. */
  function removable(e: FederatedPointerEvent, sel: NonNullable<Selection>): boolean {
    if (!isMaster || !editing || !onDelete) return false
    if (tool !== 'erase' || e.button !== 0) return false
    e.stopPropagation()
    onDelete(sel)
    return true
  }

  let lastTokenClick = { id: '', at: 0 }
  let contextLost = false
  function onTokenDown(e: FederatedPointerEvent, id: string) {
    if (table.summonPick?.hand) return
    // Ставится шаблон области — щелчок достаётся ему (событие уйдёт сцене).
    if (table.areaTemplate || mode.kind === 'tokenDrag' || drawTool || tool === 'drawText' || tool === 'drawErase') return
    if (e.button !== 0) {
      e.stopPropagation()
      startPan(e)
      return
    }
    const pick = table.attackPick
    if (pick && !e.altKey) {
      e.stopPropagation()
      if (pick.group) {
        const group = pick.group
        if (group.area && !group.center) {
          const t = table.tokens.find((t) => t.id === id)
          if (t) group.center = [t.col, t.row]
          return
        }
        const i = group.ids.indexOf(id)
        if (!group.repeat && i >= 0) group.ids.splice(i, 1)
        else if (group.ids.length < group.max) group.ids.push(id)
        else table.flash('Все цели выбраны. Уберите одну из списка, чтобы заменить её.')
        return
      }
      // Своим токеном можно выбрать только действие из списка (лечение себя).
      if (pick.source !== id || pick.run !== undefined) {
        table.attackPick = null
        if (pick.run !== undefined) link.send(fill(pick.run, { record: null, lang: {}, vars: { target: id } }) as Intent)
        else if (pick.attack) link.send({ type: 'battle', action: { kind: 'attack', source: pick.source, target: id, attack: pick.attack } })
      }
      return
    }
    if (tool === 'target') {
      e.stopPropagation()
      onTarget?.(id)
      return
    }
    if (removable(e, { kind: 'token', id })) return
    // Мастер с зажатым Alt: щелчок — метка, перетаскивание — молчаливая перестановка.
    if (e.altKey && isMaster && !editing && tool === 'select') {
      const t = table.tokens.find((x) => x.id === id)
      const view = tokenViews.get(id)
      if (t && view && table.canWalk(t)) {
        e.stopPropagation()
        startTokenDrag(e, t, view, false, true)
      }
      return
    }
    if (e.altKey || (tool !== 'select' && tool !== 'token')) return
    e.stopPropagation()
    // Мастер: Shift-щелчок добавляет токен к выделению или убирает из него.
    if (e.shiftKey && isMaster && !editing) {
      const base = multi.length ? multi : selected?.kind === 'token' ? [selected.id] : []
      multi = base.includes(id) ? base.filter((x) => x !== id) : [...base, id]
      return
    }
    if (multi.length && !multi.includes(id)) multi = []
    selected = { kind: 'token', id }
    const t = table.tokens.find((x) => x.id === id)
    const now = performance.now()
    const double = lastTokenClick.id === id && now - lastTokenClick.at < 400
    lastTokenClick = { id, at: now }
    if (double && t && !editing) {
      lastTokenClick = { id: '', at: 0 }
      onOpenToken?.(t)
      return
    }
    const view = tokenViews.get(id)
    if (t && view && (editing ? table.canMove(t) : table.canWalk(t))) startTokenDrag(e, t, view)
  }

  function onObjectDown(e: FederatedPointerEvent, id: string) {
    if (knock(e, 'chest:' + id)) return
    if (table.summonPick?.hand) return
    if (table.areaTemplate || drawTool) return
    if (removable(e, { kind: 'object', id })) return
    if (e.button !== 0 || e.altKey || tool !== 'select') return
    e.stopPropagation()
    selected = { kind: 'object', id }
    if (editing) startDrag(e, 'object', id, objectViews.get(id))
  }

  /** Размер и поворот выбранного объекта, пока ручку тянут. */
  let sizing = $state<{ id: string; box: Box } | null>(null)

  function onHandleDown(e: FederatedPointerEvent, id: string, handle: Handle) {
    const o = table.objects.find((x) => x.id === id)
    if (!o || e.button !== 0 || tool !== 'select' || mode.kind === 'tokenDrag') return
    e.stopPropagation()
    mode = { kind: 'handle', id, handle, from: { x: o.x, y: o.y, w: o.w, h: o.h, rotation: o.rotation ?? 0 } }
  }

  function onNoteDown(e: FederatedPointerEvent, id: string) {
    if (table.summonPick?.hand) return
    if (table.areaTemplate || drawTool) return
    if (removable(e, { kind: 'note', id })) return
    if (e.button !== 0 || e.altKey) return
    e.stopPropagation()
    selected = { kind: 'note', id }
    if (editing && tool === 'select') startDrag(e, 'note', id, noteViews.get(id))
  }

  function onStageDown(e: FederatedPointerEvent) {
    if (!table.scene || mode.kind === 'tokenDrag') return
    const local = world.toLocal(e.global)
    const c = cellAt(grid(), local)
    if (e.button === 1 || e.button === 2) {
      if ((table.summonPick?.hand || table.summonPick?.knock) && e.button === 2) {
        table.summonPick = null
        return
      }
      if (table.areaTemplate && e.button === 2) {
        table.areaTemplate = null
        table.placedArea = null
        return
      }
      if ((tool === 'wall' || tool === 'door') && e.button === 2 && wallPts.length) {
        finishWalls()
        return
      }
      startPan(e)
      return
    }
    if (e.button !== 0) return
    const group = table.attackPick?.group
    if (group?.area && !group.center && !e.altKey) {
      group.center = [c.col, c.row]
      return
    }
    const summon = table.summonPick
    if (summon && !e.altKey) {
      if (summon.knock) return table.flash('Нажмите на дверь или сундук.')
      if (summon.hand) {
        summon.hand.cell = [c.col, c.row]
        summon.choice = ''
        return
      }
      table.summonPick = null
      link.send(fill(summon.run, { record: null, lang: {}, vars: { cell: [c.col, c.row], choice: summon.choice } }) as Intent)
      return
    }
    if (table.areaTemplate && !e.altKey) {
      templateClick(local)
      return
    }
    // Рисунки: линия от руки или фигура тянутся, подпись ставится щелчком.
    if (drawTool) {
      mode = { kind: 'sketch' }
      sketch = [[Math.round(local.x), Math.round(local.y)]]
      return
    }
    if (tool === 'drawText') {
      onText?.(local, { x: e.clientX, y: e.clientY })
      return
    }
    if (tool === 'drawErase') {
      const mine = table.drawings.filter((d) => isMaster || d.author === table.me?.id)
      const hit = [...mine].reverse().find((d) => hitDrawing(d, local, 8 / (world.scale.x || 1)))
      if (hit) onEraseDrawing?.(hit.id)
      return
    }
    // Стены и двери: щелчок — точка, двойной щелчок или правый — конец.
    if (tool === 'wall' || tool === 'door') {
      wallClick(local, e)
      return
    }
    const wallsOn = (layers?.walls.visible ?? true) && !layers?.walls.locked
    // Ластик: стена под курсором.
    if (editing && isMaster && tool === 'erase' && wallsOn) {
      const w = wallAt(table.walls, local, world.scale.x)
      if (w) {
        onDelete?.({ kind: 'wall', id: w.id })
        return
      }
    }
    // В слое стен щелчок по стене выбирает её.
    if (editing && isMaster && tool === 'select' && !e.altKey && wallsOn) {
      const w = wallAt(table.walls, local, world.scale.x)
      if (w) {
        selected = { kind: 'wall', id: w.id }
        return
      }
    }
    if (tool === 'fog' && isMaster) {
      mode = { kind: 'fog' }
      fogCells = []
      brushLast = null
      brush(local, addFog)
      return
    }
    if (tool === 'surface' && isMaster) {
      mode = { kind: 'surface' }
      surfaceCells = []
      brushLast = null
      brush(local, addSurface)
      return
    }
    if (tool === 'erase') {
      selected = null
      return
    }
    const move = table.turnMovement
    if (!editing && !e.altKey && tool === 'select'
      && move?.cells.some(([col, row]) => col === c.col && row === c.row)) {
      const token = table.tokens.find((t) => t.id === move.token)
      if (token) {
        selected = { kind: 'token', id: token.id }
        onMoveToken(token, c)
        return
      }
    }
    // Мастер: Shift + рамка — выделить несколько токенов.
    if (tool === 'select' && isMaster && !editing && e.shiftKey && !e.altKey) {
      mode = { kind: 'box' }
      box = { a: local, b: local }
      return
    }
    if ((tool === 'select' || tool === 'target') && !e.altKey) {
      selected = null
      multi = []
      startPan(e)
      return
    }
    if (e.altKey || tool === 'ping') {
      link.send({ type: 'mapPing', sceneId: sceneId(), x: c.col, y: c.row })
      return
    }
    if (tool === 'ruler') {
      mode = { kind: 'ruler', start: c }
      myRuler = [c.col, c.row, c.col, c.row]
      return
    }
    if (tool === 'zone') {
      mode = { kind: 'zone' }
      zoneBox = { from: c, to: c }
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
    } else if (mode.kind === 'tokenDrag') {
      if (e.pointerId !== mode.pointer) return
      const p = world.toLocal(e.global)
      mode.ghost.visible = true
      mode.ghost.position.set(p.x + mode.dx, p.y + mode.dy)
      if (mode.hand) return
      const dragged = mode.id
      const token = table.tokens.find((t) => t.id === dragged)
      if (token) {
        const to = cellAt(grid(), { x: p.x + mode.dx, y: p.y + mode.dy }, token.size)
        const same = dragTarget?.id === token.id && dragTarget.to[0] === to.col && dragTarget.to[1] === to.row
        if (!same && (to.col !== token.col || to.row !== token.row)) {
          dragTarget = { id: token.id, size: token.size, to: [to.col, to.row] }
          if (performance.now() - previewSentAt > 60) sendPreview()
          else previewTimer ??= setTimeout(sendPreview, 60)
        } else if (!same) {
          dragTarget = null
          table.pathPreview = null
        }
      }
    } else if (mode.kind === 'drag') {
      const p = world.toLocal(e.global)
      const views = { object: objectViews, note: noteViews, light: lightViews }[mode.what]
      views.get(mode.id)?.root.position.set(p.x + mode.dx, p.y + mode.dy)
      mode.moved = true
    } else if (mode.kind === 'handle') {
      sizing = { id: mode.id, box: reshape(mode.from, mode.handle, world.toLocal(e.global), e.shiftKey) }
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
    } else if (mode.kind === 'zone' && zoneBox) {
      const c = cellAt(grid(), world.toLocal(e.global))
      if (c.col !== zoneBox.to.col || c.row !== zoneBox.to.row) zoneBox = { from: zoneBox.from, to: c }
    } else if (mode.kind === 'zoneDrag') {
      const c = cellAt(grid(), world.toLocal(e.global))
      const next = { id: mode.id, dc: c.col - mode.start.col, dr: c.row - mode.start.row }
      if (next.dc !== (zoneShift?.dc ?? 0) || next.dr !== (zoneShift?.dr ?? 0)) zoneShift = next
    } else if (mode.kind === 'box' && box) {
      box = { a: box.a, b: world.toLocal(e.global) }
    } else if (mode.kind === 'fog') {
      brush(world.toLocal(e.global), addFog)
    } else if (mode.kind === 'surface') {
      brush(world.toLocal(e.global), addSurface)
    } else if (mode.kind === 'sketch' && sketch) {
      const p = world.toLocal(e.global)
      const pt: [number, number] = [Math.round(p.x), Math.round(p.y)]
      const last = sketch.at(-1)!
      if (tool !== 'drawFree') sketch = [sketch[0], pt]
      else if (Math.hypot(pt[0] - last[0], pt[1] - last[1]) > 3 / (world.scale.x || 1) && sketch.length < 1900) sketch = [...sketch, pt]
    }
    if ((tool === 'wall' || tool === 'door') && wallPts.length) wallCursor = snap(world.toLocal(e.global), e.shiftKey)
  }

  function onUp(e: FederatedPointerEvent, outside = false) {
    if (mode.kind === 'tokenDrag') {
      const drag = mode
      if (e.pointerId !== drag.pointer || e.button !== 0) return
      const moved = drag.ghost.visible
      cancelTokenDrag()
      if (drag.hand) {
        if (outside || drag.scene !== sceneId() || drag.editing !== editing || drag.tool !== tool) return
        const caster = table.tokens.find(t => t.id === drag.id)
        const hand = caster && handOf(caster)
        if (!caster || !hand || !table.canMove(caster)) return
        const p = world.toLocal(e.global)
        const to = moved ? cellAt(grid(), { x: p.x + drag.dx, y: p.y + drag.dy }) : hand
        onGuideHand(caster, to, to.col !== hand.col || to.row !== hand.row)
        return
      }
      if (outside || (!moved && !drag.quiet) || drag.scene !== sceneId() || drag.editing !== editing || drag.tool !== tool) return
      const token = table.tokens.find((t) => t.id === drag.id)
      if (token && (editing ? table.canMove(token) : table.canWalk(token))) {
        const p = world.toLocal(e.global)
        const to = cellAt(grid(), { x: p.x + drag.dx, y: p.y + drag.dy }, token.size)
        if (moved && (to.col !== token.col || to.row !== token.row)) onMoveToken(token, to, drag.quiet || e.altKey)
        else if (drag.quiet) link.send({ type: 'mapPing', sceneId: sceneId(), x: token.col, y: token.row })
      }
      return
    }
    if (mode.kind === 'drag') {
      const m = mode
      if (m.what === 'object' && m.moved) {
        const o = table.objects.find((x) => x.id === m.id)
        const v = objectViews.get(m.id)
        if (o && v) onShapeObject?.(o, { x: Math.round(v.root.x - o.w / 2), y: Math.round(v.root.y - o.h / 2) })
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
    } else if (mode.kind === 'handle') {
      const { id } = mode
      const o = table.objects.find((x) => x.id === id)
      if (o && sizing) onShapeObject?.(o, sizing.box)
      sizing = null
    } else if (mode.kind === 'ruler') {
      myRuler = null
      link.send({ type: 'ruler', sceneId: sceneId(), points: null })
    } else if (mode.kind === 'calib' && calib) {
      const { a, b } = calib
      calib = null
      const rect = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(b.x - a.x), h: Math.abs(b.y - a.y) }
      if (rect.w > 4 && rect.h > 4) onCalibrate?.(rect)
    } else if (mode.kind === 'zone' && zoneBox) {
      const r = zoneRect(zoneBox)
      zoneBox = null
      if (!outside) onZone?.(r)
    } else if (mode.kind === 'zoneDrag') {
      const shift = zoneShift
      const z = table.zones.find((x) => x.id === shift?.id)
      zoneShift = null
      if (z && shift && !outside && (shift.dc || shift.dr)) onMoveZone?.(z, z.col + shift.dc, z.row + shift.dr)
    } else if (mode.kind === 'box' && box) {
      const { a, b } = box
      box = null
      const [x1, x2, y1, y2] = [Math.min(a.x, b.x), Math.max(a.x, b.x), Math.min(a.y, b.y), Math.max(a.y, b.y)]
      const inside = table.tokens.filter((t) => {
        const p = cellCenter(grid(), t.col, t.row, t.size)
        return p.x >= x1 && p.x <= x2 && p.y >= y1 && p.y <= y2
      }).map((t) => t.id)
      multi = [...new Set([...multi, ...inside])]
      if (multi.length === 1) selected = { kind: 'token', id: multi[0] }
    } else if (mode.kind === 'fog') {
      const cells = fogCells
      fogCells = []
      if (cells.length) onFog?.(cells, fogBrush.reveal)
    } else if (mode.kind === 'surface') {
      const cells = surfaceCells
      surfaceCells = []
      if (cells.length) onSurface?.(cells, surfaceKind)
    } else if (mode.kind === 'sketch') {
      const pts = sketch
      sketch = null
      if (pts && pts.length > 1 && !outside) {
        const shape = tool === 'drawRect' ? 'rect' : tool === 'drawEllipse' ? 'ellipse' : 'free'
        const [a, b] = [pts[0], pts.at(-1)!]
        if (shape === 'free' || Math.hypot(b[0] - a[0], b[1] - a[1]) > 4) {
          onDraw?.({ shape, points: shape === 'free' ? pts : [a, b], width: sketchWidth(), text: '', color: drawColor || undefined })
        }
      }
    }
    mode = { kind: 'none' }
  }

  /** Shift + колесо над выбранным токеном — поворот, а не масштаб. */
  function turnByWheel(e: WheelEvent): boolean {
    const id = hudToken ?? (selected?.kind === 'token' ? selected.id : null)
    const t = e.shiftKey && id ? table.tokens.find((x) => x.id === id) : undefined
    const v = t && tokenViews.get(t.id)
    if (!app || !t || !v || t.facing === undefined || !table.canMove(t)) return false
    const rect = app.canvas.getBoundingClientRect()
    const p = world.toLocal({ x: e.clientX - rect.left, y: e.clientY - rect.top })
    if (Math.hypot(p.x - v.root.x, p.y - v.root.y) > (t.size * cell()) / 2) return false
    // С Shift браузер отдаёт прокрутку по горизонтали.
    const step = Math.sign(e.deltaY || e.deltaX) * 15
    if (step) {
      t.facing = (t.facing + step + 360) % 360
      link.send({ type: 'turnToken', id: t.id, facing: t.facing })
    }
    return true
  }

  function onWheel(e: WheelEvent) {
    e.preventDefault()
    if (!app || turnByWheel(e)) return
    userMoved = true
    const rect = app.canvas.getBoundingClientRect()
    const mx = e.clientX - rect.left
    const my = e.clientY - rect.top
    const before = world.toLocal({ x: mx, y: my })
    const k = Math.min(4, Math.max(0.15, world.scale.x * Math.exp(-e.deltaY * 0.0015)))
    world.scale.set(k)
    world.position.set(mx - before.x * k, my - before.y * k)
  }

  // ---------- перетаскивание из каталога ----------
  function onDragOver(e: DragEvent) {
    const types = e.dataTransfer?.types ?? []
    if (types.includes(BAG_MIME)) {
      e.preventDefault()
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
      return
    }
    if (types.includes(TEMPLATE_MIME) || (onDropActor && types.includes(ACTOR_MIME)) || (onDropMonster && types.includes(MONSTER_MIME)) || (onDropMedia && types.includes(MEDIA_MIME))) {
      e.preventDefault()
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy'
    }
  }

  /** Предмет из сумки: на токен другого героя — передать, иначе — на землю. */
  function dropBag(e: DragEvent): boolean {
    const bag = readBag(e)
    if (!bag || !app) return false
    e.preventDefault()
    const rect = app.canvas.getBoundingClientRect()
    const cell = cellAt(grid(), world.toLocal({ x: e.clientX - rect.left, y: e.clientY - rect.top }))
    const onto = table.tokens.find((t) => t.character && t.character !== bag.actor
      && cell.col >= t.col && cell.col < t.col + Math.max(1, t.size) && cell.row >= t.row && cell.row < t.row + Math.max(1, t.size))
    if (onto?.character) void giveBag(bag, onto.character, link)
    else if (bag.ground !== undefined) link.send(fill(bag.ground, { record: null, row: bag.row, lang: {}, vars: { actor: bag.actor } }) as Intent)
    return true
  }

  function onDrop(e: DragEvent) {
    if (dropBag(e)) return
    const id = e.dataTransfer?.getData(TEMPLATE_MIME)
    const actor = e.dataTransfer?.getData(ACTOR_MIME)
    const monster = e.dataTransfer?.getData(MONSTER_MIME)
    const media = onDropMedia ? e.dataTransfer?.getData(MEDIA_MIME) : undefined
    if ((!id && !actor && !monster && !media) || !app || !table.scene) return
    e.preventDefault()
    const rect = app.canvas.getBoundingClientRect()
    const p = world.toLocal({ x: e.clientX - rect.left, y: e.clientY - rect.top })
    if (id) onDropTemplate?.(id, cellAt(grid(), p))
    else if (actor) onDropActor?.(actor, cellAt(grid(), p))
    else if (monster) onDropMonster?.(monster, cellAt(grid(), p))
    else if (media) onDropMedia?.(media, { x: p.x, y: p.y })
  }

  // ---------- для панелей ----------
  /** Камера доски для слоя эффектов: экран = (x, y) + точка сцены × scale. */
  export function view(): { x: number; y: number; scale: number } | null {
    if (!world) return null
    return { x: world.position.x, y: world.position.y, scale: world.scale.x || 1 }
  }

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

  /** Токен — в середину видимой карты (`side` закрыт панелью), масштаб прежний. */
  export function lookAt(t: Token, side = 0) {
    if (!app || !table.scene) return
    userMoved = true
    const p = cellCenter(grid(), t.col, t.row, t.size)
    world.position.set((app.screen.width - side) / 2 - p.x * world.scale.x, app.screen.height / 2 - p.y * world.scale.y)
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
  class:cross={tool !== 'select' && tool !== 'ping' && tool !== 'target'}
  class:ping={tool === 'ping'}
  class:aim={tool === 'target'}
  ondragover={onDragOver}
  ondrop={onDrop}
  role="application"
  aria-label="Карта сцены"
></div>

<style>
  .board { position: absolute; inset: 0; overflow: hidden; touch-action: none; }
  .board :global(canvas) { display: block; }
  .board.cross { cursor: crosshair; }
  .board.ping { cursor: cell; }
  .board.aim { cursor: crosshair; }
</style>
