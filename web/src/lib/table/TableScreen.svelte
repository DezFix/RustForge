<!-- Экран стола: общий для мастера (окно приложения) и игрока (браузер).
     У мастера два режима: «Игра» (тёплый) и «Редактирование» (холодный чертёж). -->
<script lang="ts" module>
  import type { MapImage } from '../protocol/MapImage'
  import type { History } from './history.svelte'
  import type { MasterActions } from './actions'

  /** Возможности мастера, которых нет у игрока. */
  export interface MasterCtl {
    history: History
    actions: MasterActions
    /** Загрузить картинку; со `sceneId` — сразу картой этой сцены. */
    upload(file: File, sceneId?: string): Promise<MapImage | null>
    /** Показать у себя другую сцену. */
    view(sceneId: string): void
  }
</script>

<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte'
  import Icon, { type IconName } from '../ui/Icon.svelte'
  import { APP_LOGO_TEXT } from '../brand'
  import Board, { type Cell, type FogBrush, type Selection, type Tool } from './Board.svelte'
  import WallProps from './WallProps.svelte'
  import type { WallBlocks } from '../protocol/WallBlocks'
  import type { Wall } from '../protocol/Wall'
  import Chronicle from './Chronicle.svelte'
  import DiceTray from './DiceTray.svelte'
  import ItemProps from './ItemProps.svelte'
  import LayersPanel from './LayersPanel.svelte'
  import LibraryPanel from './LibraryPanel.svelte'
  import AssetLibrary from '../master/AssetLibrary.svelte'
  import ScenePanel from './ScenePanel.svelte'
  import AtmospherePanel from './AtmospherePanel.svelte'
  import { SceneSound } from './sound'
  import type { PlaybackStatus } from '../protocol/PlaybackStatus'
  import type { AudioTrack } from '../protocol/AudioTrack'
  import type { AudioAction } from '../protocol/AudioAction'
  import type { AudibleTrack } from '../protocol/AudibleTrack'
  import TokenProps from './TokenProps.svelte'
  import TokenCombat from './TokenCombat.svelte'
  import EconomyPanel from '../economy/EconomyPanel.svelte'
  import InitStrip from './InitStrip.svelte'
  import RewardDialog from './RewardDialog.svelte'
  import WorldBoard from './WorldBoard.svelte'
  import { calendarLabel } from './travel'
  import RestDialog from '../hero/RestDialog.svelte'
  import HotkeyHelp from './HotkeyHelp.svelte'
  import Wiki from '../wiki/Wiki.svelte'
  import ArticlePage from '../wiki/ArticlePage.svelte'
  import type { MonsterToken } from '../protocol/MonsterToken'
  import type { AudienceChoice } from './audience'
  import { fitCells, type Pt } from './grid'
  import { newId, type TableLink, type TableState } from './state.svelte'
  import { knownSpells, automatedAreas } from './battle'

  let {
    table,
    link,
    master,
    actions: topActions,
    banner,
    overlay,
    onHeroSheet,
    hud,
    editing = $bindable(false),
  }: {
    table: TableState
    link: TableLink
    master?: MasterCtl
    /** Кнопки справа в верхней панели. */
    actions?: Snippet
    /** Полоса над доской (например, «связь потеряна»). */
    banner?: Snippet
    /** Экран поверх стола (герои). */
    overlay?: Snippet
    onHeroSheet?: (id: string) => void
    /** Панель под доской (панель героя игрока). */
    hud?: Snippet
    /** Режим «Редактирование» (только мастер). */
    editing?: boolean
  } = $props()

  let tool = $state<Tool>('select')
  let wikiOpen = $state(false)
  $effect(() => {
    if (table.wikiTarget) wikiOpen = true
  })
  let selected = $state<Selection>(null)
  let tab = $state<'scene' | 'item'>('scene')
  let audience = $state<AudienceChoice>({ mode: 'public', to: '' })
  let board = $state<Board>()
  let filePick: HTMLInputElement
  let pendingObjectAt: Pt | null = null
  let atmoOpen = $state(false)
  let assetsOpen = $state(false)
  let atmoTab = $state<'weather' | 'sound' | 'light'>('weather')
  let selectedSource = $state('')
  let pendingSound = $state<AudioTrack>()
  let preview = $state<AudioTrack>()
  let soundReady = $state(false)
  let muted = $state(false)
  let mediaReport = $state<{ id: string; startedAt: number | null; status: PlaybackStatus }>()
  const sharedMusic = $derived(table.soundMix.find(t => t.startedAt != null && t.asset.startsWith('https://')))
  $effect(() => {
    const t = sharedMusic
    if (isMaster || !table.scene || !t || t.startedAt == null) return
    const status = !soundReady || muted ? 'muted' : mediaReport?.id === t.id && mediaReport.startedAt === t.startedAt ? mediaReport.status : 'loading'
    const sceneId = table.scene.id
    const playback = { track: t.id, startedAt: t.startedAt }
    const send = () => link.send({ type: 'playbackReport', sceneId, playback, status })
    send()
    // Мастер может открыть пульт уже после начала воспроизведения.
    const timer = setInterval(send, 10000)
    return () => clearInterval(timer)
  })
  const engine = new SceneSound((asset) => link.readSound(asset))
  onDestroy(() => engine.dispose())
  let fogBrush = $state<FogBrush>({ reveal: true, size: 1 })
  let wallBlocks = $state<WallBlocks>({ movement: true, sight: true, light: true, sound: true })

  const isMaster = $derived(!!master && (table.me?.isMaster ?? false))
  let caster = $state('')
  const areaSpell = $derived(table.areaTemplate?.spell)
  const castable = $derived(areaSpell && automatedAreas.has(areaSpell))
  const casters = $derived(castable ? table.tokens.filter((t) => {
    const hero = table.character(t.character)
    return table.canMove(t) && hero?.derived.spellcasting && knownSpells(hero).has(areaSpell!)
  }) : [])
  const areaCaster = $derived(casters.find((t) => t.id === caster) ?? casters[0])
  const impacted = $derived(table.areaPreview?.targets.flatMap((id) => table.tokens.find((token) => token.id === id)?.name ?? []) ?? [])

  let previewRequest = 0
  $effect(() => {
    const placement = table.placedArea
    table.areaPreview = null
    if (areaSpell && placement && areaCaster) {
      const request = ++previewRequest
      table.areaPreviewRequest = request
      link.send({ type: 'battle', action: { kind: 'previewArea', source: areaCaster.id, spell: areaSpell, placement, request } })
    }
  })

  function castArea() {
    if (!areaSpell || !table.placedArea || !areaCaster || !table.areaPreview) return
    link.send({ type: 'battle', action: { kind: 'area', source: areaCaster.id, spell: areaSpell, placement: table.placedArea } })
    table.areaTemplate = null
    table.placedArea = null
    table.areaPreview = null
  }


  let heard = 0
  $effect(() => {
    const effect = table.battleVisuals.at(-1)
    if (!effect || effect.id <= heard) return
    heard = effect.id
    if (soundReady && !muted) engine.effect(!!effect.visual.area, effect.visual.marks.some((m) => m.hit), effect.visual.blocked)
  })
  const selToken = $derived(selected?.kind === 'token' ? table.tokens.find((t) => t.id === selected!.id) : undefined)
  type MapMenu = ({ kind: 'hero'; id: string } | { kind: 'cell'; id: string; to: Cell }) & Pt
  let mapMenu = $state<MapMenu | null>(null)
  let menuButton = $state<HTMLButtonElement>()
  const menuHero = $derived(mapMenu?.kind === 'hero' ? table.character(mapMenu.id) : undefined)
  $effect(() => {
    if (mapMenu && menuButton) menuButton.focus()
  })
  $effect(() => {
    const pick = table.attackPick
    if (pick && !table.tokens.some((t) => t.id === pick.source && table.canMove(t))) table.attackPick = null
  })

  function openTokenMenu(tokenId: string, x: number, y: number) {
    const hero = table.character(table.tokens.find((t) => t.id === tokenId)?.character)
    if (!isMaster || editing || !hero?.owner || hero.draft) return
    selected = { kind: 'token', id: tokenId }
    mapMenu = { kind: 'hero', id: hero.id, ...menuPosition(x, y) }
  }

  function openCellMenu(to: Cell, x: number, y: number) {
    if (!selToken || editing || table.attackPick || !table.canWalk(selToken)) return
    if (selToken.col === to.col && selToken.row === to.row) return
    mapMenu = { kind: 'cell', id: selToken.id, to, ...menuPosition(x, y) }
  }

  function menuPosition(x: number, y: number): Pt {
    return {
      x: Math.max(4, Math.min(x, window.innerWidth - 232)),
      y: Math.max(4, Math.min(y, window.innerHeight - 96)),
    }
  }

  function dismissMapMenu(e: PointerEvent) {
    if (mapMenu && !(e.target instanceof Element && e.target.closest('.map-menu'))) mapMenu = null
  }

  let groupRest = $state(false)
  const group = $derived(table.characters.filter((hero) => table.tokens.some((token) => token.character === hero.id)))
  const selObject = $derived(selected?.kind === 'object' ? table.objects.find((o) => o.id === selected!.id) : undefined)
  const selNote = $derived(selected?.kind === 'note' ? table.notes.find((n) => n.id === selected!.id) : undefined)
  const selWall = $derived(selected?.kind === 'wall' ? table.walls.find((w) => w.id === selected!.id) : undefined)
  const selLight = $derived(selected?.kind === 'light' ? table.lights.find((l) => l.id === selected!.id) : undefined)
  const lib = $derived(table.library)
  const isActive = $derived(table.isActiveScene)
  const isWorld = $derived(table.scene?.mapKind === 'world')
  const canReturn = $derived(isMaster && table.library?.campaigns.some((c) => c.detour?.tactical === table.scene?.id))
  $effect(() => {
    if (tool !== 'sound') pendingSound = undefined
  })

  function toggleAtmosphere() {
    atmoOpen = !atmoOpen
    if (!atmoOpen) preview = undefined
  }

  // Выделение пропало (удалили) — сбросить. Только что созданное ещё не пришло
  // от сервера, поэтому сбрасываем лишь то, что уже было на экране.
  let selSeen = false
  let selKey = ''
  $effect(() => {
    const key = selected ? `${selected.kind}:${selected.id}` : ''
    if (key !== selKey) {
      selKey = key
      selSeen = false
    }
    const found = !!(selToken || selObject || selNote || selWall || selLight)
    if (found) selSeen = true
    else if (selected && selSeen) selected = null
  })
  $effect(() => {
    if (selected) tab = 'item'
  })
  // Сменилась сцена — история правок прежней сцены неприменима.
  let lastScene = ''
  $effect(() => {
    const id = table.scene?.id ?? ''
    if (id !== lastScene) {
      lastScene = id
      master?.history.clear()
      selected = null
      mapMenu = null
      selectedSource = ''
      preview = undefined
      pendingSound = undefined
      if (tool === 'sound') tool = 'select'
    }
  })

  async function enableSound() {
    try {
      await engine.enable()
      soundReady = true
      muted = false
    } catch {
      table.flash('Браузер не смог включить звук.')
    }
  }

  $effect(() => {
    const scene = table.scene
    if (!scene || !soundReady) return
    let tracks: AudibleTrack[] = table.soundMix
    if (isMaster) {
      tracks = []
      const playback = scene.audio?.playback
      const current = scene.audio?.playlist.find((t) => t.id === playback?.track)
      if (current && playback) tracks.push({ id: current.id, asset: current.asset, gain: current.volume, pan: 0, looping: current.looping, startedAt: playback.startedAt })
      if (preview) tracks.push({ id: `preview:${preview.id}`, asset: preview.asset, gain: preview.volume, pan: 0, looping: preview.looping, startedAt: null })
    }
    engine.mix(scene.id, tracks, muted, (track) => {
      if (!isMaster) return
      if (track.id.startsWith('preview:')) preview = undefined
      else if (track.startedAt != null) link.send({ type: 'audio', sceneId: scene.id, action: { kind: 'advance', startedAt: track.startedAt } })
    }, (track) => {
      if (track.id.startsWith('preview:')) preview = undefined
      table.flash(track.asset.startsWith('https://')
        ? 'Не удалось открыть аудио. Проверьте доступ к ссылке и формат. Нужен прямой аудиофайл или совместимый поток.'
        : 'Не удалось воспроизвести звук.')
    }, (t, status) => {
      if (!isMaster) mediaReport = { id: t.id, startedAt: t.startedAt, status }
    })
  })

  function audioAction(action: AudioAction) {
    if (!table.scene) return
    if (action.kind === 'play') {
      preview = undefined
      void enableSound()
    }
    link.send({ type: 'audio', sceneId: table.scene.id, action })
  }

  type ToolDef = { id: Tool; icon: IconName; title: string; key: string }
  const playTools: ToolDef[] = [
    { id: 'select', icon: 'hand', title: 'Выбор и перемещение', key: 'V' },
    { id: 'ruler', icon: 'ruler', title: 'Линейка', key: 'R' },
    { id: 'ping', icon: 'ping', title: 'Пинг (или Alt+клик)', key: 'P' },
  ]
  const editTools: ToolDef[] = [
    { id: 'select', icon: 'select', title: 'Выбор и перемещение', key: 'V' },
    { id: 'erase', icon: 'trash', title: 'Ластик: клик — удалить', key: 'E' },
    { id: 'token', icon: 'token', title: 'Поставить токен', key: 'T' },
    { id: 'object', icon: 'image', title: 'Объект-картинка', key: 'B' },
    { id: 'chest', icon: 'chest', title: 'Поставить сундук', key: 'C' },
    { id: 'wall', icon: 'wall', title: 'Стены', key: 'W' },
    { id: 'door', icon: 'door', title: 'Двери', key: 'D' },
    { id: 'light', icon: 'light', title: 'Источник света', key: 'L' },
    { id: 'fog', icon: 'fog', title: 'Туман войны', key: 'F' },
    { id: 'note', icon: 'pin', title: 'Заметка мастера', key: 'N' },
    { id: 'ruler', icon: 'ruler', title: 'Линейка', key: 'R' },
    { id: 'calibrate', icon: 'grid', title: 'Калибровка сетки', key: 'G' },
  ]
  const masterPlay: ToolDef[] = [
    { id: 'token', icon: 'token', title: 'Поставить токен', key: 'T' },
    { id: 'fog', icon: 'fog', title: 'Туман войны', key: 'F' },
  ]
  const tools = $derived(isWorld ? [] : editing ? editTools : isMaster ? [...playTools, ...masterPlay] : playTools)

  function setMode(edit: boolean) {
    mapMenu = null
    editing = edit
    tool = 'select'
  }

  // ---------- действия на доске ----------
  function moveToken(t: (typeof table.tokens)[number], to: Cell) {
    if (master && editing) master.actions.updateToken(t, to)
    else if (table.inCombat) {
      if (table.turnMovement?.token === t.id) link.send({ type: 'moveToken', id: t.id, ...to })
    } else if (master) master.actions.moveToken(t, to.col, to.row)
    else link.send({ type: 'moveToken', id: t.id, ...to })
  }

  let created = 0
  function place(t: Tool, cell: Cell, at: Pt) {
    if (!master) return
    if (t === 'token') {
      created += 1
      const id = master.actions.createToken({ name: `Токен ${created}`, col: cell.col, row: cell.row, size: 1, color: '#7a2a1f', owner: null, hidden: false, character: null, hp: null, conditions: [], stat: null })
      selected = { kind: 'token', id }
      if (!editing) tool = 'select'
    } else if (t === 'chest' && table.scene) {
      const id = newId()
      link.send({ type: 'economy', action: { kind: 'createChest', id, scene: table.scene.id, x: at.x, y: at.y } })
      selected = { kind: 'object', id }
      tool = 'select'
    } else if (t === 'sound' && pendingSound) {
      const track = pendingSound
      audioAction({ kind: 'saveSource', source: { track, x: at.x, y: at.y, radius: 40, enabled: true, hidden: true } })
      selectedSource = track.id
      pendingSound = undefined
      tool = 'select'
    } else if (t === 'note') {
      const id = master.actions.createNote({ x: Math.round(at.x), y: Math.round(at.y), title: 'Заметка', text: '' })
      selected = { kind: 'note', id }
      tool = 'select'
    } else if (t === 'object') {
      pendingObjectAt = at
      filePick.click()
    } else if (t === 'light') {
      const id = master.actions.createLight({ x: Math.round(at.x), y: Math.round(at.y), bright: 20, dim: 40, color: '#ffb35c', flame: true, disabled: false, hidden: false })
      selected = { kind: 'light', id }
    }
  }

  function toggleDoor(w: Wall) {
    if (w.door) link.send({ type: 'toggleDoor', id: w.id })
  }

  async function pickObject(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    const at = pendingObjectAt
    pendingObjectAt = null
    if (!file || !at || !master || !table.scene) return
    const img = await master.upload(file)
    if (!img) return
    // Новый объект — не больше двух клеток по большей стороне.
    const max = table.scene.grid.size * 2
    const k = Math.min(1, max / Math.max(img.width, img.height))
    const w = Math.max(4, Math.round(img.width * k))
    const h = Math.max(4, Math.round(img.height * k))
    const id = master.actions.createObject({ asset: img.asset, x: Math.round(at.x - w / 2), y: Math.round(at.y - h / 2), w, h })
    selected = { kind: 'object', id }
    tool = 'select'
  }

  function dropTemplate(templateId: string, cell: Cell) {
    const t = table.templates.find((x) => x.id === templateId)
    if (!t || !master) return
    const id = master.actions.createToken({ name: t.name, col: cell.col, row: cell.row, size: t.size, color: t.color, owner: null, hidden: false, character: null, hp: null, conditions: [], stat: null })
    selected = { kind: 'token', id }
  }

  /** Монстр из вики — токеном в центр видимой части карты (скрытым: мастер сам решит, когда показать). */
  function placeMonster(t: MonsterToken) {
    if (!master || !board) return
    const cell = board.center().cell
    const id = master.actions.createToken({
      name: t.name, col: cell.col, row: cell.row, size: t.size, color: t.color, owner: null, hidden: true, character: null,
      hp: { current: t.hp, max: t.hp, temp: 0 }, conditions: [], stat: t.stat,
    })
    selected = { kind: 'token', id }
    table.flash(`«${t.name}» на карте — пока скрыт от игроков.`)
  }

  function calibrate(rect: { x: number; y: number; w: number; h: number }) {
    const s = table.scene
    if (!s || !master) return
    const size = Math.max(10, Math.min(500, Math.round((rect.w + rect.h) / 2)))
    const mod = (v: number) => Math.round((((v % size) + size) % size) * 2) / 2
    let grid = { ...s.grid, size, offsetX: mod(rect.x), offsetY: mod(rect.y) }
    if (s.map) grid = fitCells(grid, s.map.width, s.map.height)
    master.actions.setGrid(grid)
    tool = 'select'
    table.flash(`Сетка: клетка ${size} px.`)
  }

  async function uploadMap(file: File) {
    if (master && table.scene) await master.upload(file, table.scene.id)
  }

  function deleteSelection(sel: NonNullable<Selection>) {
    if (!master) return
    if (sel.kind === 'token') {
      const t = table.tokens.find((x) => x.id === sel.id)
      if (t) master.actions.deleteToken(t)
    } else if (sel.kind === 'object') {
      const o = table.objects.find((x) => x.id === sel.id)
      if (o) master.actions.deleteObject(o)
    } else if (sel.kind === 'note') {
      const n = table.notes.find((x) => x.id === sel.id)
      if (n) master.actions.deleteNote(n)
    } else if (sel.kind === 'wall') {
      const w = table.walls.find((x) => x.id === sel.id)
      if (w) master.actions.deleteWall(w)
    } else if (sel.kind === 'light') {
      const l = table.lights.find((x) => x.id === sel.id)
      if (l) master.actions.deleteLight(l)
    }
    selected = null
  }

  function deleteSelected() {
    if (selected) deleteSelection(selected)
  }

  let helpOpen = $state(false)
  const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }

  function onKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement
    if (el.closest('input, textarea, select, [contenteditable]')) return
    // Поверх стола открыто окно: работает только Esc.
    if (helpOpen || wikiOpen) {
      if (e.key === 'Escape') {
        helpOpen = false
        wikiOpen = false
      }
      return
    }
    if (e.key === 'Escape' && tool === 'sound') {
      tool = 'select'
      return
    }
    if (e.key === 'Escape' && atmoOpen) {
      toggleAtmosphere()
      return
    }
    if (e.key === 'F1' || (e.key === '?' && !e.ctrlKey)) {
      e.preventDefault()
      helpOpen = true
      return
    }
    if (master && (e.ctrlKey || e.metaKey)) {
      const k = e.key.toLowerCase()
      if ((k === 'z' && !e.shiftKey) || k === 'я') {
        e.preventDefault()
        const label = master.history.undo()
        if (label) table.flash(`Отменено: ${label}`)
        return
      }
      if (k === 'y' || k === 'н' || (k === 'z' && e.shiftKey)) {
        e.preventDefault()
        const label = master.history.redo()
        if (label) table.flash(`Повторено: ${label}`)
        return
      }
      if (e.code === 'KeyE' && isMaster) {
        e.preventDefault()
        setMode(!editing)
        table.flash(editing ? 'Режим: Редактирование' : 'Режим: Игра')
      }
      return
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return
    const arrow = ARROWS[e.key]
    if (arrow && selToken && table.canMove(selToken)) {
      e.preventDefault()
      moveToken(selToken, { col: selToken.col + arrow[0], row: selToken.row + arrow[1] })
      return
    }
    const t = tools.find((x) => e.code === `Key${x.key}`)
    if (t) {
      tool = t.id
      return
    }
    if (e.code === 'KeyK') wikiOpen = true
    if (e.code === 'KeyH' && isMaster && master && selToken) {
      const hidden = !selToken.hidden
      master.actions.updateToken(selToken, { hidden })
      table.flash(hidden ? `«${selToken.name}» скрыт от игроков` : `«${selToken.name}» виден игрокам`)
    }
    if (e.key === 'Home') board?.fitScene()
    if (e.key === '+' || e.key === '=') board?.zoomBy(1.25)
    if (e.key === '-' || e.key === '_') board?.zoomBy(0.8)
    if (e.key === 'Enter') board?.finishWalls()
    if (e.key === 'Escape') {
      board?.cancelWalls()
      board?.cancelTokenDrag()
      selected = null
      tool = 'select'
      table.areaTemplate = null
      table.placedArea = null
      table.attackPick = null
      table.combatReward = null
      groupRest = false
    }
    if (e.key === 'Delete' && isMaster && selected) deleteSelected()
  }

  const time = (ms: number | null) => (ms ? new Date(ms).toLocaleTimeString('ru', { hour: '2-digit', minute: '2-digit' }) : '')
</script>

<svelte:window onkeydown={(e) => {
  if (assetsOpen) return
  if (e.key === 'Escape' && mapMenu) {
    mapMenu = null
    return
  }
  onKey(e)
}} onpointerdown={dismissMapMenu} />
<input class="hidden" type="file" accept="image/png,image/jpeg,image/webp,image/gif" bind:this={filePick} onchange={pickObject} />

<div class="screen" class:edit={editing}>
  {#if assetsOpen && master && isMaster}
    <AssetLibrary {table} {link} {master} center={() => board?.center()} close={() => assetsOpen = false} />
  {/if}
  <header class="top">
    <div class="logo"><Icon name="d20" size={28} /><span>{APP_LOGO_TEXT}</span></div>
    {#if isMaster && lib && master}
      <div class="crumb">
        <span class="world">{lib.worldName}</span><span class="sepc">›</span>
        <select class="scene-pick" value={table.scene?.id} onchange={(e) => master.view((e.currentTarget as HTMLSelectElement).value)} aria-label="Сцена">
          {#each lib.campaigns as c (c.id)}
            <optgroup label={c.name}>
              {#each lib.scenes.filter((s) => s.campaignId === c.id) as s (s.id)}
                <option value={s.id}>{s.name}{s.id === lib.activeSceneId ? ' · у игроков' : ''}</option>
              {/each}
            </optgroup>
          {/each}
        </select>
      </div>
      <div class="mode" role="tablist" aria-label="Режим">
        <button class="ed" class:on={editing} onclick={() => setMode(true)} role="tab" aria-selected={editing}><Icon name="quill" size={15} />Редактирование</button>
        <button class="pl" class:on={!editing} onclick={() => setMode(false)} role="tab" aria-selected={!editing}><Icon name="swords" size={15} />Игра</button>
      </div>
    {:else}
      <div class="crumb"><b>{table.scene?.name ?? '…'}</b></div>
    {/if}
    <span class="sp"></span>
    {#if isMaster}
      <button class="b" onclick={() => assetsOpen = true}>Библиотека мастера</button>
      <button class="b" class:on={atmoOpen} onclick={toggleAtmosphere}><Icon name="light" size={16} />Атмосфера</button>
    {/if}
    <button class="b sq" aria-label={soundReady && !muted ? 'Выключить звук' : 'Включить звук'}
      title={soundReady && !muted ? 'Выключить звук' : 'Включить звук'} class:on={soundReady && !muted}
      onclick={() => soundReady ? (muted = !muted) : void enableSound()}><Icon name="sound" size={17} /></button>
    <button class="b" onclick={() => (wikiOpen = true)} title="Правила, заклинания, бестиарий, мой мир (K)"><Icon name="book" size={16} />Вики</button>
    {#if canReturn && table.scene}
      <button class="b" disabled={table.inCombat || !isActive}
        onclick={() => table.scene && link.send({ type: 'travel', action: { kind: 'return', scene: table.scene.id } })}><Icon name="map" size={16} />На карту мира</button>
    {/if}
    {#if isMaster && master}
      {#if editing}
        <span class="dim small">{master.history.savedAt ? `сохранено · ${time(master.history.savedAt)}` : 'сохраняется само'}</span>
        <button class="b sq" disabled={!master.history.canUndo} onclick={() => master.history.undo()} title="Отменить (Ctrl+Z)"><Icon name="undo" size={16} /></button>
        <button class="b sq" disabled={!master.history.canRedo} onclick={() => master.history.redo()} title="Повторить (Ctrl+Y)"><Icon name="redo" size={16} /></button>
      {/if}
      {#if isActive}
        <span class="tag ok live"><Icon name="broadcast" size={13} />у игроков</span>
      {:else}
        <button class="b" onclick={() => table.scene && link.send({ type: 'setActiveScene', sceneId: table.scene.id })} title="Переключить игроков на эту сцену">
          <Icon name="broadcast" size={16} />Сцена для всех
        </button>
      {/if}
    {/if}
    {@render topActions?.()}
  </header>

  <div class="body">
    <nav class="rail" aria-label="Инструменты">
      {#each tools as t (t.id)}
        <button class="tool" class:on={tool === t.id} onclick={() => (tool = t.id)} title="{t.title} ({t.key})">
          <Icon name={t.icon} size={20} />
          <span class="k">{t.key}</span>
        </button>
      {/each}
      <hr />
      {#if !isWorld}<button class="tool" onclick={() => board?.fitScene()} title="Показать всю сцену (Home)"><Icon name="fit" size={20} /></button>{/if}
      <span class="sp"></span>
      <button class="tool help" onclick={() => (helpOpen = true)} title="Горячие клавиши (? или F1)">?</button>
    </nav>

    {#if editing && master && !isWorld}
      <aside class="pnl l side-l">
        <LayersPanel {table} {link} onChange={() => master.history.touch()} />
        <LibraryPanel {table} {link} onPlace={(id) => board && dropTemplate(id, board.center().cell)} />
      </aside>
    {/if}

    <div class="center">
    <main class="stage">
      {#if isWorld && table.scene}
        {#key table.scene.id}
          <WorldBoard scene={table.scene} {table} {link} {editing} {isMaster} onEdit={() => setMode(true)} />
        {/key}
        {@render banner?.()}
        {#if table.notice}<div class="notice travel-notice" role="status">{table.notice}</div>{/if}
      {:else}
      {#if table.scene}
        <Board
          bind:this={board}
          {table}
          {link}
          {tool}
          {editing}
          bind:selected
          onMoveToken={moveToken}
          onTokenMenu={isMaster && !editing ? openTokenMenu : undefined}
          onCellMenu={!editing && selToken && table.canWalk(selToken) ? openCellMenu : undefined}
          onMoveObject={(o, x, y) => master?.actions.updateObject(o, { x, y })}
          onMoveNote={(n, x, y) => master?.actions.updateNote(n, { x, y })}
          onPlace={place}
          onDropTemplate={dropTemplate}
          onCalibrate={calibrate}
          {fogBrush}
          {wallBlocks}
          onWalls={(walls) => master?.actions.createWalls(walls)}
          onToggleDoor={toggleDoor}
          onToggleLight={(l) => master?.actions.updateLight(l, { disabled: !l.disabled })}
          onSelectSound={(id) => { selectedSource = id; atmoTab = 'sound'; atmoOpen = true }}
          onMoveLight={(l, x, y) => master?.actions.updateLight(l, { x, y })}
          onFog={(cells, reveal) => master?.actions.fog(cells, reveal)}
          onDelete={deleteSelection}
        />
      {/if}
      {#if mapMenu?.kind === 'hero' && menuHero?.owner}
        <div class="map-menu glass" role="group" aria-label="Управление героем"
          style:left="{mapMenu.x}px" style:top="{mapMenu.y}px">
          <button class="b" bind:this={menuButton} onclick={() => {
            link.send({ type: 'setCharacterControl', id: menuHero.id, masterControlled: !menuHero.masterControlled })
            mapMenu = null
          }}>{menuHero.masterControlled ? 'Вернуть игроку' : 'Взять управление'}</button>
          {#if onHeroSheet}
            <button class="b ghost" onclick={() => { mapMenu = null; onHeroSheet?.(menuHero.id) }}>Лист героя</button>
          {/if}
        </div>
      {:else if mapMenu?.kind === 'cell' && selToken?.id === mapMenu.id && table.canWalk(selToken)}
        {@const to = mapMenu.to}
        <div class="map-menu glass" role="group" aria-label="Действия клетки"
          style:left="{mapMenu.x}px" style:top="{mapMenu.y}px">
          <button class="b" bind:this={menuButton} onclick={() => {
            if (selToken && table.canWalk(selToken)) moveToken(selToken, to)
            mapMenu = null
          }}>Идти сюда</button>
        </div>
      {/if}
      {@render banner?.()}
      {#if table.notice}<div class="notice" role="status">{table.notice}</div>{/if}
      {#if table.areaTemplate}
        <div class="tip glass tpl">
          {#if table.placedArea}
            <span>Шаблон «{table.areaTemplate.label}»</span>
            {#if castable && areaCaster}
              {#if casters.length > 1}
                <select class="f" aria-label="Заклинатель" value={areaCaster.id} onchange={(e) => (caster = e.currentTarget.value)}>
                  {#each casters as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
                </select>
              {/if}
              {#if table.areaPreview}
                <span>Под угрозой {impacted.length ? impacted.join(', ') : 'нет видимых целей'}</span>
              {/if}
              <button class="b" disabled={!table.areaPreview} onclick={castArea}>Применить область</button>
            {:else if castable}
              <span>На сцене нет доступного героя с этим заклинанием.</span>
            {/if}
            <button class="b ghost" onclick={() => { table.areaTemplate = null; table.placedArea = null }}>Убрать</button>
          {:else}
            Шаблон «{table.areaTemplate.label}» · {table.areaTemplate.area.shape === 'cone' || table.areaTemplate.area.shape === 'line' ? 'клик — начало, второй клик — направление' : 'клик — поставить'}. Esc или правый клик — убрать.
          {/if}
        </div>
      {:else if table.attackPick}
        <div class="tip glass tpl" role="status">Выберите цель атаки. <button class="b ghost" onclick={() => (table.attackPick = null)}>Отмена</button></div>
      {/if}
      {#if pendingSound}<div class="tip glass placement">Кликните, куда поставить «{pendingSound.name}». <button class="b" onclick={() => { pendingSound = undefined; tool = 'select' }}>Отмена</button></div>{/if}
      {#if atmoOpen && master && table.scene}
        <div class="atmo-slot">
          <AtmospherePanel scene={table.scene} lights={table.lights} walls={table.walls} {link} bind:tab={atmoTab} bind:selectedSource
            roster={table.roster} reports={table.playbackReports}
            onClose={toggleAtmosphere} onChange={(patch, darkness) => master.actions.setAtmosphere(patch, darkness)}
            onLight={(light, patch) => master.actions.updateLight(light, patch)} onWall={(wall, patch) => master.actions.updateWall(wall, patch)}
            onAudio={audioAction} onPlace={(track) => { pendingSound = track; tool = 'sound' }}
            onPreview={(track) => { if (track) void enableSound(); preview = track }} previewId={preview?.id} />
        </div>
      {/if}
      {#if isMaster && master && tool === 'fog'}
        <div class="tip glass fogtip">
          <span class="tt">Туман</span>
          <button class="b sm" class:on={fogBrush.reveal} onclick={() => (fogBrush = { ...fogBrush, reveal: true })}>Открыть</button>
          <button class="b sm" class:on={!fogBrush.reveal} onclick={() => (fogBrush = { ...fogBrush, reveal: false })}>Закрыть</button>
          <span class="dim">кисть</span>
          {#each [1, 3, 5] as n (n)}
            <button class="b sm sq" class:on={fogBrush.size === n} onclick={() => (fogBrush = { ...fogBrush, size: n })}>{n}</button>
          {/each}
          <button class="b sm" onclick={() => master.actions.fogAll(true)}>Открыть всё</button>
          <button class="b sm" onclick={() => master.actions.fogAll(false)}>Закрыть всё</button>
          {#if !table.scene?.lighting.fog}
            <button class="b sm gold" onclick={() => master.actions.setLighting({ fog: true })} title="Сейчас туман у игроков выключен">Включить туман</button>
          {/if}
        </div>
      {/if}
      {#if editing}
        {#if tool === 'wall'}<div class="tip glass"><b>Стены</b> · клик — точка · двойной клик или Enter — конец · Shift — без сетки · Alt — дверь</div>
        {:else if tool === 'door'}<div class="tip glass"><b>Дверь</b> · клик — начало, второй клик — конец</div>
        {:else if tool === 'light'}<div class="tip glass"><b>Свет</b> · клик — поставить источник; радиусы — справа</div>
        {:else if tool === 'erase'}<div class="tip glass"><b>Ластик</b> · клик по токену, объекту, заметке, стене или свету — удалить · Ctrl+Z — вернуть</div>
        {:else if tool === 'calibrate'}<div class="tip glass">Растяните рамку по <b>одной клетке</b> карты.</div>
        {:else if tool === 'object'}<div class="tip glass">Кликните, куда поставить картинку, — откроется выбор файла.</div>
        {:else if tool === 'chest'}<div class="tip glass">Кликните, куда поставить сундук.</div>
        {:else if tool === 'note'}<div class="tip glass">Кликните, где оставить заметку. Игроки её не увидят.</div>{/if}
      {:else}
        {#if selToken?.shop || selObject?.chest}
          <div class="card glass commerce">
            {#key selToken?.id ?? selObject?.id}
              <EconomyPanel token={selToken} object={selObject} {table} {link} onClose={() => (selected = null)} />
            {/key}
          </div>
        {:else if isMaster && master && (selToken || selNote)}
          <div class="card glass">
            {#if selToken}
              <TokenProps token={selToken} {table} {link} actions={master.actions} onClose={() => (selected = null)} />
              <TokenCombat token={selToken} {table} {link} isMaster />
            {:else if selNote}<ItemProps walls={table.walls} note={selNote} actions={master.actions} onClose={() => (selected = null)} />{/if}
          </div>
        {:else if !isMaster && selToken && table.canMove(selToken)}
          <div class="card glass">
            <div class="own"><b>{selToken.name}</b><button class="b ghost sq" onclick={() => (selected = null)} title="Снять выделение"><Icon name="close" size={16} /></button></div>
            <TokenCombat token={selToken} {table} {link} isMaster={false} />
          </div>
        {/if}
        <InitStrip {table} {link} {isMaster} onSelect={(id) => (selected = { kind: 'token', id })} />
        {#if isMaster && table.scene && !(table.combat && table.combat.sceneId === table.scene.id)}
          <button class="b ember startfight" onclick={() => table.scene && link.send({ type: 'startCombat', sceneId: table.scene.id })}
            title="В бой войдут все токены этой сцены; инициатива бросится сама">
            <Icon name="swords" size={18} />Начать бой
          </button>
        {/if}
        {#if isMaster && table.scene && !table.inCombat}
          <div class="battle-mode">
            <button class="b" disabled={!group.length} onclick={() => (groupRest = true)}>Отдых группы</button>
          </div>
        {/if}
        <DiceTray {link} {audience} />
      {/if}
      <div class="zoom glass">
        <button class="b ghost sq" onclick={() => board?.zoomBy(1.25)} title="Приблизить"><Icon name="plus" size={16} /></button>
        <button class="b ghost sq" onclick={() => board?.zoomBy(0.8)} title="Отдалить"><Icon name="minus" size={16} /></button>
      </div>
      {#if table.calendar && canReturn}
        <div class="at-campaign-time glass">{calendarLabel(table.calendar)}</div>
      {/if}
      {/if}
    </main>
    {#if !editing && !isWorld}{@render hud?.()}{/if}
    </div>

    {#if editing && master}
      <aside class="pnl r side-r">
        <div class="tabs">
          <button class:on={tab === 'scene'} onclick={() => (tab = 'scene')}>Сцена</button>
          {#if !isWorld}<button class:on={tab === 'item'} onclick={() => (tab = 'item')}>Объект</button>{/if}
        </div>
        <div class="scroll">
          {#if tab === 'scene' || isWorld}
            <ScenePanel {table} {link} actions={master.actions} upload={uploadMap} calibrating={tool === 'calibrate'} onCalibrate={() => (tool = tool === 'calibrate' ? 'select' : 'calibrate')} bind:wallBlocks />
          {:else}
            <div class="item">
              {#if selToken}
                <TokenProps token={selToken} {table} {link} actions={master.actions} />
                {#key selToken.id}<div class="commerce-edit"><EconomyPanel token={selToken} {table} {link} manage /></div>{/key}
              {:else if selObject?.chest}
                {#key selObject.id}<EconomyPanel object={selObject} {table} {link} manage />{/key}
              {:else if selObject}<ItemProps object={selObject} actions={master.actions} />
              {:else if selNote}<ItemProps walls={table.walls} note={selNote} actions={master.actions} />
              {:else if selWall || selLight}<WallProps wall={selWall} light={selLight} actions={master.actions} />
              {:else}<p class="empty">Выберите токен, объект, стену, свет или заметку на карте.</p>{/if}
            </div>
          {/if}
        </div>
      </aside>
    {:else}
      <aside class="pnl r side-r">
        <Chronicle {table} {link} bind:audience target={selToken ?? null} />
      </aside>
    {/if}
  </div>
  {@render overlay?.()}
  {#if isMaster && table.combatReward && table.combatReward.combat === table.combat?.id}
    <RewardDialog reward={table.combatReward} {table} {link} />
  {/if}
  {#if isMaster && groupRest}
    <RestDialog heroes={group} {link} onClose={() => (groupRest = false)} />
  {/if}
  {#if wikiOpen}
    <Wiki {table} {link} {isMaster} onClose={() => (wikiOpen = false)} onTemplate={(area, label, spell) => {
      table.attackPick = null
      table.placedArea = null
      table.areaTemplate = { area, label, spell }
    }}
      onToken={isMaster ? placeMonster : undefined} />
  {/if}
  {#if helpOpen}
    <HotkeyHelp {tools} {isMaster} {editing} onClose={() => (helpOpen = false)} />
  {/if}
  {#if table.wikiShown && !isMaster}
    <div class="shown" role="dialog" aria-modal="true">
      <div class="shown-box">
        <button class="b ghost sq close" onclick={() => (table.wikiShown = null)} title="Закрыть"><Icon name="close" size={18} /></button>
        <div class="shown-tag">Мастер показывает</div>
        <ArticlePage article={table.wikiShown} {table} {link} isMaster={false} onOpen={(id) => { table.wikiShown = null; table.wikiTarget = id }} />
      </div>
    </div>
  {/if}
</div>

<style>
  .map-menu { position: fixed; z-index: 10; width: 224px; padding: 5px; display: grid; gap: 4px; }
  .hidden { display: none; }
  .screen { height: 100%; display: flex; flex-direction: column; position: relative; }
  .center { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .top {
    height: 54px; flex: none; display: flex; align-items: center; gap: 14px; padding: 0 14px; position: relative; z-index: 5;
    overflow-x: auto; overflow-y: hidden; scrollbar-width: thin;
    background: linear-gradient(#2a2019, #19130f); box-shadow: 0 2px 10px rgba(0, 0, 0, .6);
  }
  .top::after { content: ''; position: absolute; left: 0; right: 0; bottom: 0; height: 1px; background: linear-gradient(90deg, transparent, var(--accent-lo) 15%, var(--accent) 50%, var(--accent-lo) 85%, transparent); }
  .logo { display: flex; align-items: center; gap: 8px; color: var(--accent); }
  .logo span { font: 18px var(--serif); font-variant: small-caps; letter-spacing: .1em; background: linear-gradient(#f6e2a6, #b98a3c); -webkit-background-clip: text; background-clip: text; color: transparent; }
  .crumb { display: flex; align-items: center; gap: 6px; font: 16px var(--serif); color: var(--muted); }
  .crumb b { font-weight: normal; color: var(--text); }
  .sepc { color: var(--dim); }
  .scene-pick { background: none; border: 0; color: var(--text); font: 16px var(--serif); cursor: pointer; max-width: 260px; }
  .scene-pick option, .scene-pick optgroup { background: #17110d; font-family: var(--sans); }
  .sp { flex: 1; }
  .live { display: inline-flex; align-items: center; gap: 5px; font-size: 12px; }

  .mode { display: flex; padding: 3px; border-radius: 22px; background: #0c0907; box-shadow: inset 0 1px 4px #000, 0 0 0 1px var(--seam); }
  .mode button { display: flex; align-items: center; gap: 7px; padding: 5px 14px; border-radius: 18px; border: 0; background: none; color: var(--dim); font: 14px var(--serif); font-variant: small-caps; letter-spacing: .08em; cursor: pointer; }
  .mode .ed.on { background: linear-gradient(#24505e, #16343e); color: #bdf0fb; box-shadow: 0 0 14px rgba(102, 198, 221, .35), inset 0 1px 0 rgba(255, 255, 255, .15); }
  .mode .pl.on { background: linear-gradient(#7a3a1a, #4a200e); color: #ffd9a8; box-shadow: 0 0 14px rgba(224, 112, 58, .4), inset 0 1px 0 rgba(255, 255, 255, .15); }

  .body { flex: 1; display: flex; min-height: 0; }
  .rail {
    width: 54px; flex: none; display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 12px 0; z-index: 2;
    background: var(--noise), linear-gradient(#1d1611, #140f0c); box-shadow: 1px 0 0 #000, 2px 0 0 var(--seam);
  }
  .tool { width: 38px; height: 38px; display: grid; place-items: center; border-radius: 5px; color: var(--muted); position: relative; background: none; border: 0; cursor: pointer; }
  .tool:hover { color: var(--text); }
  .tool.on { color: var(--accent); background: radial-gradient(circle, rgba(255, 255, 255, .06), transparent 70%); box-shadow: inset 0 0 0 1px var(--accent-lo), 0 0 12px color-mix(in srgb, var(--accent) 25%, transparent); }
  .tool .k { position: absolute; right: 2px; bottom: 1px; font-size: 8.5px; color: var(--dim); }
  .tool.help { font: 17px var(--serif); }
  .rail hr { width: 26px; border: 0; height: 1px; background: var(--seam); margin: 5px 0; }

  .side-l { width: 250px; flex: none; box-shadow: 1px 0 0 #000, 2px 0 0 var(--seam), 6px 0 14px rgba(0, 0, 0, .5); }
  .side-r { width: 330px; flex: none; }
  .tabs { display: flex; margin: 0 10px; border-bottom: 1px solid var(--seam); }
  .tabs button { flex: 1; padding: 12px 0 9px; color: var(--dim); background: none; border: 0; border-bottom: 2px solid transparent; margin-bottom: -1px; font: 14px var(--serif); font-variant: small-caps; letter-spacing: .08em; cursor: pointer; }
  .tabs button.on { color: var(--accent); border-color: var(--accent); }
  .scroll { overflow-y: auto; flex: 1; min-height: 0; }
  .item { padding: 14px; }
  .empty { font: italic 14px var(--serif); color: var(--muted); text-align: center; margin-top: 30px; }

  .stage { flex: 1; position: relative; min-width: 0; overflow: hidden; background: #050403; }
  .travel-notice { z-index: 8; }
  .at-campaign-time { position: absolute; bottom: 18px; right: 70px; z-index: 3; padding: 5px 9px; }
  .stage::after { content: ''; position: absolute; inset: 0; pointer-events: none; box-shadow: inset 0 0 100px rgba(0, 0, 0, .8); z-index: 1; }
  .notice {
    position: absolute; top: 14px; left: 50%; transform: translateX(-50%); z-index: 6; padding: 8px 16px; border-radius: 4px;
    background: linear-gradient(#3a2a14, #22180c); border: 1px solid var(--brass-lo); color: var(--brass-hi); font: 15px var(--serif);
  }
  .tip { position: absolute; left: 16px; top: 16px; z-index: 3; padding: 8px 14px; font-size: 12.5px; color: var(--muted); }
  .tip b { color: var(--accent); font-weight: normal; }
  .fogtip { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; max-width: calc(100% - 100px); }
  .fogtip .tt { font: 14px var(--serif); font-variant: small-caps; letter-spacing: .08em; color: var(--accent); margin-right: 4px; }
  .fogtip .b { height: 28px; padding: 0 10px; font-size: 12.5px; }
  .fogtip .b.sq { width: 28px; padding: 0; }
  .fogtip .b.on { box-shadow: 0 0 0 1px #000, 0 0 12px color-mix(in srgb, var(--accent) 45%, transparent); color: var(--accent); }
  .card { position: absolute; left: 16px; top: 16px; max-height: calc(100% - 100px); overflow-y: auto; z-index: 3; width: 270px; padding: 12px 14px 14px; }
  .commerce { width: min(320px, calc(100% - 32px)); }
  .atmo-slot { position: absolute; z-index: 7; top: 12px; right: 14px; width: min(365px, calc(100% - 28px)); }
  .placement { z-index: 7; }
  .commerce-edit { border-top: 1px solid var(--seam); margin-top: 10px; padding-top: 10px; }
  .startfight { position: absolute; left: 50%; top: 14px; transform: translateX(-50%); z-index: 4; height: 40px; padding: 0 22px; font-size: 17px; box-shadow: 0 0 0 1px #000, 0 6px 18px rgba(0, 0, 0, .6), 0 0 20px rgba(224, 112, 58, .35); }
  .battle-mode { position: absolute; right: 16px; bottom: 100px; z-index: 4; display: flex; gap: 5px; }
  @media (max-width: 1250px) {
    .top { gap: 8px; }
    .logo span { display: none; }
  }
  .own { display: flex; align-items: center; justify-content: space-between; font: 18px var(--serif); }
  .own b { font-weight: normal; }
  .tip.tpl { top: auto; bottom: 120px; left: 50%; transform: translateX(-50%); z-index: 5; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; color: #ffd9a8; }
  .shown { position: absolute; inset: 0; z-index: 20; background: rgba(0, 0, 0, .6); display: grid; place-items: center; padding: 30px; }
  .shown-box { position: relative; width: min(860px, 100%); max-height: 100%; overflow-y: auto; border-radius: 4px; }
  .shown-box .close { position: absolute; right: 8px; top: 8px; z-index: 3; color: #4a2e16; }
  .shown-tag { position: absolute; right: 52px; top: 14px; z-index: 3; font: italic 13px var(--serif); color: var(--rubric); }
  .zoom { position: absolute; right: 16px; bottom: 16px; z-index: 3; display: flex; flex-direction: column; padding: 3px; }
</style>
