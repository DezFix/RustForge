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
  import type { Snippet } from 'svelte'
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
  import ScenePanel from './ScenePanel.svelte'
  import TokenProps from './TokenProps.svelte'
  import TokenCombat from './TokenCombat.svelte'
  import InitStrip from './InitStrip.svelte'
  import Wiki from '../wiki/Wiki.svelte'
  import ArticlePage from '../wiki/ArticlePage.svelte'
  import type { MonsterToken } from '../protocol/MonsterToken'
  import type { AudienceChoice } from './audience'
  import { fitCells, type Pt } from './grid'
  import type { TableLink, TableState } from './state.svelte'

  let {
    table,
    link,
    master,
    actions: topActions,
    banner,
    overlay,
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
    /** Панель под доской (панель героя игрока). */
    hud?: Snippet
    /** Режим «Редактирование» (только мастер). */
    editing?: boolean
  } = $props()

  let tool = $state<Tool>('select')
  let wikiOpen = $state(false)
  let selected = $state<Selection>(null)
  let tab = $state<'scene' | 'item'>('scene')
  let audience = $state<AudienceChoice>({ mode: 'public', to: '' })
  let board = $state<Board>()
  let filePick: HTMLInputElement
  let pendingObjectAt: Pt | null = null
  let fogBrush = $state<FogBrush>({ reveal: true, size: 1 })
  let wallBlocks = $state<WallBlocks>({ movement: true, sight: true, light: true, sound: true })

  const isMaster = $derived(!!master && (table.me?.isMaster ?? false))
  const selToken = $derived(selected?.kind === 'token' ? table.tokens.find((t) => t.id === selected!.id) : undefined)
  const selObject = $derived(selected?.kind === 'object' ? table.objects.find((o) => o.id === selected!.id) : undefined)
  const selNote = $derived(selected?.kind === 'note' ? table.notes.find((n) => n.id === selected!.id) : undefined)
  const selWall = $derived(selected?.kind === 'wall' ? table.walls.find((w) => w.id === selected!.id) : undefined)
  const selLight = $derived(selected?.kind === 'light' ? table.lights.find((l) => l.id === selected!.id) : undefined)
  const lib = $derived(table.library)
  const isActive = $derived(table.isActiveScene)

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
    }
  })

  type ToolDef = { id: Tool; icon: IconName; title: string; key: string }
  const playTools: ToolDef[] = [
    { id: 'select', icon: 'hand', title: 'Выбор и перемещение', key: 'V' },
    { id: 'ruler', icon: 'ruler', title: 'Линейка', key: 'R' },
    { id: 'ping', icon: 'ping', title: 'Пинг (или Alt+клик)', key: 'P' },
  ]
  const editTools: ToolDef[] = [
    { id: 'select', icon: 'select', title: 'Выбор и перемещение', key: 'V' },
    { id: 'token', icon: 'token', title: 'Поставить токен', key: 'T' },
    { id: 'object', icon: 'image', title: 'Объект-картинка', key: 'B' },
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
  const tools = $derived(editing ? editTools : isMaster ? [...playTools, ...masterPlay] : playTools)

  function setMode(edit: boolean) {
    editing = edit
    tool = 'select'
  }

  // ---------- действия на доске ----------
  function moveToken(t: (typeof table.tokens)[number], to: Cell) {
    if (master) master.actions.moveToken(t, to.col, to.row)
    else {
      t.col = to.col
      t.row = to.row
      link.send({ type: 'moveToken', id: t.id, col: to.col, row: to.row })
    }
  }

  let created = 0
  function place(t: Tool, cell: Cell, at: Pt) {
    if (!master) return
    if (t === 'token') {
      created += 1
      const id = master.actions.createToken({ name: `Токен ${created}`, col: cell.col, row: cell.row, size: 1, color: '#7a2a1f', owner: null, hidden: false, character: null, hp: null, conditions: [], stat: null })
      selected = { kind: 'token', id }
      if (!editing) tool = 'select'
    } else if (t === 'note') {
      const id = master.actions.createNote({ x: Math.round(at.x), y: Math.round(at.y), title: 'Заметка', text: '' })
      selected = { kind: 'note', id }
      tool = 'select'
    } else if (t === 'object') {
      pendingObjectAt = at
      filePick.click()
    } else if (t === 'light') {
      const id = master.actions.createLight({ x: Math.round(at.x), y: Math.round(at.y), bright: 20, dim: 40, color: '#ffb35c' })
      selected = { kind: 'light', id }
    }
  }

  function toggleDoor(w: Wall) {
    if (!master || !w.door) return
    const open = !w.door.open
    master.actions.updateWall(w, { door: { ...w.door, open } }, open ? 'Дверь открыта' : 'Дверь закрыта')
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

  function deleteSelected() {
    if (!master) return
    if (selToken) master.actions.deleteToken(selToken)
    else if (selObject) master.actions.deleteObject(selObject)
    else if (selNote) master.actions.deleteNote(selNote)
    else if (selWall) master.actions.deleteWall(selWall)
    else if (selLight) master.actions.deleteLight(selLight)
    selected = null
  }

  function onKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement
    if (el.closest('input, textarea, select')) return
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
      return
    }
    const t = tools.find((x) => e.code === `Key${x.key}`)
    if (t) tool = t.id
    if (e.key === 'Enter') board?.finishWalls()
    if (e.key === 'Escape') {
      board?.cancelWalls()
      selected = null
      tool = 'select'
      table.areaTemplate = null
    }
    if (e.key === 'Delete' && isMaster && selected) deleteSelected()
  }

  const time = (ms: number | null) => (ms ? new Date(ms).toLocaleTimeString('ru', { hour: '2-digit', minute: '2-digit' }) : '')
</script>

<svelte:window onkeydown={onKey} />
<input class="hidden" type="file" accept="image/png,image/jpeg,image/webp,image/gif" bind:this={filePick} onchange={pickObject} />

<div class="screen" class:edit={editing}>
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
    <button class="b" onclick={() => (wikiOpen = true)} title="Правила, заклинания, бестиарий, мой мир"><Icon name="book" size={16} />Вики</button>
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
      <button class="tool" onclick={() => board?.fitScene()} title="Показать всю сцену"><Icon name="fit" size={20} /></button>
    </nav>

    {#if editing && master}
      <aside class="pnl l side-l">
        <LayersPanel {table} {link} onChange={() => master.history.touch()} />
        <LibraryPanel {table} {link} onPlace={(id) => board && dropTemplate(id, board.center().cell)} />
      </aside>
    {/if}

    <div class="center">
    <main class="stage">
      {#if table.scene}
        <Board
          bind:this={board}
          {table}
          {link}
          {tool}
          {editing}
          bind:selected
          onMoveToken={moveToken}
          onMoveObject={(o, x, y) => master?.actions.updateObject(o, { x, y })}
          onMoveNote={(n, x, y) => master?.actions.updateNote(n, { x, y })}
          onPlace={place}
          onDropTemplate={dropTemplate}
          onCalibrate={calibrate}
          {fogBrush}
          {wallBlocks}
          onWalls={(walls) => master?.actions.createWalls(walls)}
          onToggleDoor={toggleDoor}
          onMoveLight={(l, x, y) => master?.actions.updateLight(l, { x, y })}
          onFog={(cells, reveal) => master?.actions.fog(cells, reveal)}
        />
      {/if}
      {@render banner?.()}
      {#if table.notice}<div class="notice" role="status">{table.notice}</div>{/if}
      {#if table.areaTemplate}
        <div class="tip glass tpl">Шаблон «{table.areaTemplate.label}»: {table.areaTemplate.area.shape === 'cone' || table.areaTemplate.area.shape === 'line' ? 'клик — начало, второй клик — направление' : 'клик — поставить'}. Esc или правый клик — убрать.</div>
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
        {:else if tool === 'calibrate'}<div class="tip glass">Растяните рамку по <b>одной клетке</b> карты.</div>
        {:else if tool === 'object'}<div class="tip glass">Кликните, куда поставить картинку, — откроется выбор файла.</div>
        {:else if tool === 'note'}<div class="tip glass">Кликните, где оставить заметку. Игроки её не увидят.</div>{/if}
      {:else}
        {#if isMaster && master && (selToken || selNote)}
          <div class="card glass">
            {#if selToken}
              <TokenProps token={selToken} {table} {link} actions={master.actions} onClose={() => (selected = null)} />
              <TokenCombat token={selToken} {table} {link} isMaster />
            {:else if selNote}<ItemProps note={selNote} actions={master.actions} onClose={() => (selected = null)} />{/if}
          </div>
        {:else if !isMaster && selToken && selToken.owner === table.me?.id}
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
        <DiceTray {link} {audience} />
      {/if}
      <div class="zoom glass">
        <button class="b ghost sq" onclick={() => board?.zoomBy(1.25)} title="Приблизить"><Icon name="plus" size={16} /></button>
        <button class="b ghost sq" onclick={() => board?.zoomBy(0.8)} title="Отдалить"><Icon name="minus" size={16} /></button>
      </div>
    </main>
    {#if !editing}{@render hud?.()}{/if}
    </div>

    {#if editing && master}
      <aside class="pnl r side-r">
        <div class="tabs">
          <button class:on={tab === 'scene'} onclick={() => (tab = 'scene')}>Сцена</button>
          <button class:on={tab === 'item'} onclick={() => (tab = 'item')}>Объект</button>
        </div>
        <div class="scroll">
          {#if tab === 'scene'}
            <ScenePanel {table} {link} actions={master.actions} upload={uploadMap} calibrating={tool === 'calibrate'} onCalibrate={() => (tool = tool === 'calibrate' ? 'select' : 'calibrate')} bind:wallBlocks />
          {:else}
            <div class="item">
              {#if selToken}<TokenProps token={selToken} {table} {link} actions={master.actions} />
              {:else if selObject}<ItemProps object={selObject} actions={master.actions} />
              {:else if selNote}<ItemProps note={selNote} actions={master.actions} />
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
  {#if wikiOpen}
    <Wiki {table} {link} {isMaster} onClose={() => (wikiOpen = false)} onTemplate={(area, label) => (table.areaTemplate = { area, label })}
      onToken={isMaster ? placeMonster : undefined} />
  {/if}
  {#if table.wikiShown && !isMaster}
    <div class="shown" role="dialog" aria-modal="true">
      <div class="shown-box">
        <button class="b ghost sq close" onclick={() => (table.wikiShown = null)} title="Закрыть"><Icon name="close" size={18} /></button>
        <div class="shown-tag">Мастер показывает</div>
        <ArticlePage article={table.wikiShown} {table} {link} isMaster={false} onOpen={(id) => ((table.wikiShown = null), (wikiOpen = true), link.send({ type: 'wikiOpen', id }))} />
      </div>
    </div>
  {/if}
</div>

<style>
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
  .card { position: absolute; left: 16px; top: 16px; max-height: calc(100% - 32px); overflow-y: auto; z-index: 3; width: 270px; padding: 12px 14px 14px; }
  .startfight { position: absolute; left: 50%; top: 14px; transform: translateX(-50%); z-index: 4; height: 40px; padding: 0 22px; font-size: 17px; box-shadow: 0 0 0 1px #000, 0 6px 18px rgba(0, 0, 0, .6), 0 0 20px rgba(224, 112, 58, .35); }
  @media (max-width: 1250px) {
    .top { gap: 8px; }
    .logo span { display: none; }
  }
  .own { display: flex; align-items: center; justify-content: space-between; font: 18px var(--serif); }
  .own b { font-weight: normal; }
  .tpl { top: auto; bottom: 120px; left: 50%; transform: translateX(-50%); color: #ffd9a8; }
  .shown { position: absolute; inset: 0; z-index: 20; background: rgba(0, 0, 0, .6); display: grid; place-items: center; padding: 30px; }
  .shown-box { position: relative; width: min(860px, 100%); max-height: 100%; overflow-y: auto; border-radius: 4px; }
  .shown-box .close { position: absolute; right: 8px; top: 8px; z-index: 3; color: #4a2e16; }
  .shown-tag { position: absolute; right: 52px; top: 14px; z-index: 3; font: italic 13px var(--serif); color: var(--rubric); }
  .zoom { position: absolute; right: 16px; bottom: 16px; z-index: 3; display: flex; flex-direction: column; padding: 3px; }
</style>
