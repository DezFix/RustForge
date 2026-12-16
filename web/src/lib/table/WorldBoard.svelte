<script lang="ts">
  import { isVideo } from './media/media'
  import Icon from '../ui/Icon.svelte'
  import RestDialog from '../hero/RestDialog.svelte'
  import type { Scene } from '../protocol/Scene'
  import type { TravelAction } from '../protocol/TravelAction'
  import type { WorldMapConfig } from '../protocol/WorldMapConfig'
  import type { TravelPoint } from '../protocol/TravelPoint'
  import { newId, type TableLink, type TableState } from './state.svelte'
  import { calendarLabel, duration } from './travel'
  import WorldEditor from './WorldEditor.svelte'

  let { scene, table, link, editing, isMaster, onEdit, onDone }: { scene: Scene; table: TableState; link: TableLink; editing: boolean; isMaster: boolean; onEdit: () => void; onDone: () => void } = $props()
  const world = $derived(scene.worldMap)
  let draft = $state<WorldMapConfig>({ points: [], routes: [], regions: [], party: [], start: null })
  let editorTab = $state<'points' | 'routes' | 'regions' | 'party'>('points')
  let placing = $state(false)
  let selected = $state('')
  let resting = $state(false)
  let image = $state('')
  const party = $derived((world?.config.party ?? []).flatMap((id) => table.character(id) ?? []))
  const config = $derived(editing && isMaster ? draft : world?.config)
  const points = $derived(new Map(config?.points.map((point) => [point.id, point])))
  const here = $derived(points.get(world?.location ?? ''))
  const neighboring = $derived((config?.routes ?? []).filter((edge) => edge.from === here?.id || edge.to === here?.id))
  const pending = $derived(world?.pending)
  const routeId = $derived(pending?.job.kind === 'route' ? pending.job.route : undefined)
  const activeRoute = $derived(config?.routes.find((edge) => edge.id === routeId))
  const destination = $derived(pending?.job.kind === 'route' ? points.get(pending.job.destination) : undefined)
  const detour = $derived(table.library?.campaigns.find(c => c.id === scene.campaignId)?.detour)
  const canAct = $derived(isMaster && table.isActiveScene && !table.combat && !detour)
  const blocked = $derived(!!world?.encounter || !!pending)

  $effect(() => {
    const original = world?.config
    if (original && editing) draft = structuredClone($state.snapshot(original))
  })
  $effect(() => {
    const asset = scene.map?.asset
    image = ''
    let canceled = false
    if (asset) void link.mediaUrl(asset).then((url) => { if (!canceled) image = url }).catch(() => {
      if (!canceled) table.flash('Не удалось загрузить карту мира.')
    })
    return () => { canceled = true }
  })

  function send(action: TravelAction) {
    link.send({ type: 'travel', action })
  }
  /** Промотать время кампании (календарь из настроек карты мира). */
  function shift(minutes: number) {
    const c = table.calendar
    if (c) send({ kind: 'setCalendar', scene: scene.id, calendar: { date: c.date, minute: c.minute + minutes } })
  }

  function pointLabel(point: TravelPoint) {
    return !destination && here?.id === point.id ? `${point.name} · позиция группы` : point.name
  }

  $effect(() => {
    if (!editing) placing = false
  })

  function addPoint(e: MouseEvent) {
    if (!placing) return
    const box = e.currentTarget instanceof HTMLElement ? e.currentTarget.getBoundingClientRect() : undefined
    if (!box) return
    const id = newId()
    draft.points.push({
      id, name: `Точка ${draft.points.length + 1}`,
      x: (e.clientX - box.left) / box.width, y: (e.clientY - box.top) / box.height,
      region: null, tactical: null,
    })
    draft.start ??= id
    selected = id
    placing = false
  }

  const progress = $derived.by(() => {
    if (!pending || pending.job.kind !== 'route' || !activeRoute || !here) return here
    if (!destination) return here
    const ratio = Math.max(0, Math.min(1, 1 - pending.remaining / activeRoute.minutes))
    return { x: here.x + (destination.x - here.x) * ratio, y: here.y + (destination.y - here.y) * ratio }
  })
</script>

<div class="world">
  <div class="calendar glass">
    <b>{editing && isMaster ? 'Правка карты мира' : here ? (destination ? `${here.name} → ${destination.name}` : here.name) : 'Начальная точка не задана'}</b>
    {#if table.calendar}<small>{calendarLabel(table.calendar)}</small>{/if}
    {#if isMaster && table.calendar && !editing}
      <button class="b sm" disabled={blocked} onclick={() => shift(60)} title="Промотать время">+1 ч</button>
      <button class="b sm" disabled={blocked} onclick={() => shift(480)}>+8 ч</button>
    {/if}
    {#if isMaster && !editing}<button class="b sm" onclick={onEdit}>Карта мира…</button>
    {:else if isMaster}<button class="b sm" onclick={onDone} title="Несохранённые правки пропадут">Готово</button>{/if}
  </div>
  <div class="layout" class:edit={editing && isMaster}>
    <div class="canvas">
      <div class="map" style:--ratio={scene.map ? scene.map.width / scene.map.height : 1.6}>
        {#if image && scene.map && isVideo(scene.map.asset)}<video class="map-image" src={image} autoplay loop muted playsinline></video>
        {:else if image}<img class="map-image" src={image} alt="" draggable="false" />{/if}
        {#if editing && isMaster && placing}<button class="place" aria-label="Поставить точку на карте" onclick={addPoint}></button>{/if}
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
          {#each config?.routes ?? [] as route (route.id)}
            {@const start = points.get(route.from)}
            {@const end = points.get(route.to)}
            {#if start && end}
              <line x1={100 * start.x} y1={100 * start.y} x2={100 * end.x} y2={100 * end.y}
                class:edgeActive={activeRoute?.id === route.id || (!blocked && neighboring.includes(route) && (route.from === selected || route.to === selected))} vector-effect="non-scaling-stroke" />
            {/if}
          {/each}
        </svg>
        {#each config?.points ?? [] as point (point.id)}
          <button class="point" class:chosen={selected === point.id} class:here={!destination && here?.id === point.id}
            style:left={`${point.x * 100}%`} style:top={`${point.y * 100}%`}
            aria-label={pointLabel(point)} title={pointLabel(point)} onclick={() => (selected = point.id)}>
            <span class="pin"></span><span class="place-name">{point.name}</span>
          </button>
        {/each}
        {#if progress}<span class="party" style:left={`${progress.x * 100}%`} style:top={`${progress.y * 100}%`} title="Группа"><Icon name="users" size={15} /></span>{/if}
      </div>
    </div>
    {#if editing && isMaster}
      <aside class="win editor">
        <div class="hdr"><h2>Карта мира: правка</h2></div>
        <div class="wbody"><WorldEditor {table} {scene} {link} bind:draft bind:selected bind:tab={editorTab} {placing} onPlace={() => (placing = !placing)} /></div>
      </aside>
    {:else}
      <section class="win travel">
        <div class="hdr"><h2>Путешествие</h2></div>
        <div class="wbody">
        {#if world?.encounter && isMaster}
          <h3>Случайная встреча</h3>
        {:else if pending}
          <h3>{pending.job.kind === 'rest' ? 'Привал приостановлен' : 'Переход приостановлен'}</h3>
        {:else}
          <h3>Доступные направления</h3>
        {/if}
        {#if pending}
          {#if isMaster && !world?.encounter && !detour}<p>Встреча завершена.</p>{/if}
          <p>Осталось {duration(pending.remaining)} {pending.job.kind === 'route' ? 'в пути' : 'до конца отдыха'}.</p>
        {/if}
        {#if world?.encounter && isMaster}
          <p class="encounter">{world.encounter.entry.name} · {world.encounter.region}</p>
          <small>d100 = {world.encounter.roll} · результат {world.encounter.entryRoll}</small>
          <div class="actions">
            <button class="b primary" disabled={!canAct || !world.encounter.entry.tactical} onclick={() => send({ kind: 'resolveEncounter', scene: scene.id, open: true })}>Открыть сцену встречи</button>
            <button class="b" disabled={!canAct} onclick={() => send({ kind: 'resolveEncounter', scene: scene.id, open: false })}>Завершить встречу на карте</button>
          </div>
        {:else if pending && isMaster}
          <div class="actions">
            <button class="b primary" disabled={!canAct} onclick={() => send({ kind: 'resume', scene: scene.id })}>{pending.job.kind === 'rest' ? 'Продолжить отдых' : 'Продолжить путь'}</button>
            <button class="b" disabled={!canAct} onclick={() => send({ kind: 'cancel', scene: scene.id })}>{pending.job.kind === 'rest' ? 'Прервать отдых' : 'Вернуться к началу пути'}</button>
          </div>
        {:else if !blocked}
          {#each neighboring as edge (edge.id)}
            {@const end = points.get(edge.from === here?.id ? edge.to : edge.from)}
            {#if end}
              {#if isMaster}
                <button class="b route" class:chosen={selected === end.id} disabled={!canAct} onclick={() => here && send({ kind: 'move', scene: scene.id, route: edge.id, origin: here.id })}>
                  {end.name} · {duration(edge.minutes)}
                </button>
              {:else}<span class="route">{end.name} · {duration(edge.minutes)}</span>{/if}
            {/if}
          {/each}
          {#if !neighboring.length}<p>{here ? 'Из этой точки нет маршрутов.' : 'На карте ещё нет начальной точки.'}</p>{/if}
          {#if isMaster}
            <div class="actions">
              <button class="b" disabled={!canAct || !here || !party.length} onclick={() => (resting = true)}>Привал</button>
              {#if here?.tactical}<button class="b" disabled={!canAct} onclick={() => send({ kind: 'openLocation', scene: scene.id })}>Открыть тактическую сцену</button>{/if}
            </div>
          {/if}
        {/if}
        {#if isMaster}
          {#if detour}<small>Вернитесь с тактической сцены на карту мира.</small>
          {:else if table.combat}<small>Завершите текущий бой, чтобы продолжить путешествие.</small>
          {:else if !table.isActiveScene}<small>Покажите эту сцену группе, чтобы начать переход.</small>{/if}
          <div class="settings">
            <button class="b ghost" onclick={() => { editorTab = 'routes'; onEdit() }}>Настроить маршруты</button>
            <button class="b ghost" onclick={() => { editorTab = 'regions'; onEdit() }}>Таблицы встреч</button>
          </div>
        {/if}
        </div>
      </section>
    {/if}
  </div>
</div>
{#if resting}
  <RestDialog heroes={party} {link} onClose={() => (resting = false)}
    onRest={(rest, heroes) => send({ kind: 'rest', scene: scene.id, rest, heroes })} />
{/if}

<style>
  .world { position: absolute; inset: 0; right: var(--side, 0px); z-index: 2; color: var(--text); background: #0b0a09; }
  .calendar {
    position: absolute; z-index: 21; top: 52px; left: 50%; transform: translateX(-50%); display: flex; gap: 8px; align-items: center;
    padding: 4px 10px; width: max-content; max-width: calc(100% - 20px); flex-wrap: wrap; justify-content: center;
  }
  .calendar b { font: 600 15px var(--serif); letter-spacing: .5px; }
  .calendar small { color: var(--dim); }
  .layout { position: absolute; inset: 0; }
  .canvas { position: absolute; inset: 0; display: grid; place-items: center; overflow: auto; padding: 96px 18px 70px; container-type: size; }
  .layout.edit .canvas { right: min(380px, 45%); }
  .map { position: relative; width: min(100cqw, calc(100cqh * var(--ratio))); aspect-ratio: var(--ratio); border: 1px solid var(--line-hi); border-radius: 4px; background: radial-gradient(ellipse at 25% 30%, #5f644b, transparent 48%), radial-gradient(ellipse at 80% 70%, #556267, transparent 65%), #6b6457; box-shadow: 0 0 20px #0009; }
  .map-image, svg, .place { position: absolute; inset: 0; width: 100%; height: 100%; }
  .map-image { object-fit: fill; border-radius: inherit; }
  svg { pointer-events: none; }
  line { stroke: #f3db98; stroke-width: 2px; stroke-dasharray: 6 4; opacity: .9; }
  line.edgeActive { stroke: var(--accent); stroke-width: 4px; }
  .place { z-index: 3; cursor: crosshair; border: 0; background: transparent; }
  .point { position: absolute; background: none; border: 0; padding: 0; transform: translate(-50%, -50%); color: var(--text); cursor: pointer; }
  .pin { display: block; width: 13px; height: 13px; border: 2px solid var(--brass-hi); background: #232120; border-radius: 50%; }
  .point.chosen .pin, .point:focus-visible .pin { outline: 3px solid var(--accent); }
  .point.here .pin { background: var(--brass-hi); }
  .place-name { position: absolute; z-index: 1; top: 18px; left: 50%; transform: translateX(-50%); white-space: nowrap; padding: 1px 5px; border-radius: 3px; background: #000c; font-size: 12px; }
  .party { position: absolute; z-index: 2; transform: translate(-125%, -120%); border: 1px solid var(--accent); padding: 4px; display: grid; place-items: center; border-radius: 50%; color: #fff; background: #8a3a0a; pointer-events: none; }

  .win {
    position: absolute; z-index: 22; display: flex; flex-direction: column; background: var(--panel-solid);
    border: 1px solid var(--line-hi); border-radius: 6px; box-shadow: 0 6px 30px #000c; overflow: hidden;
  }
  .hdr { display: flex; align-items: center; padding: 4px 10px; background: #000a; border-bottom: 1px solid var(--line); min-height: 30px; flex: none; }
  .hdr h2 { margin: 0; font: 600 14px var(--sans); }
  .wbody { overflow: auto; min-height: 0; }
  .travel { left: 8px; top: 96px; width: min(360px, calc(100% - 16px)); max-height: calc(100% - 180px); }
  .travel .wbody { padding: 10px; display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .editor { right: 8px; top: 96px; bottom: 8px; width: min(370px, 44%); }
  h3, p { margin: 0; }
  h3 { flex-basis: 100%; font: 600 12px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; }
  .route.chosen { border-color: var(--accent); }
  .encounter { color: #ffae8d; }
  .actions, .settings { display: flex; flex-wrap: wrap; gap: 6px; flex-basis: 100%; }
  .settings { border-top: 1px solid var(--line); padding-top: 7px; }
  small { color: var(--dim); }
  @media (max-width: 780px) {
    .layout.edit .canvas { right: 0; bottom: 50%; }
    .editor { left: 8px; right: 8px; top: 50%; width: auto; }
    .travel { left: 8px; right: 8px; width: auto; bottom: 8px; }
  }
</style>
