<!-- Свойства сцены (редактор мастера): название, карта, сетка, калибровка. -->
<script lang="ts">
  import { daylight } from './daylight'
  import Icon from '../ui/Icon.svelte'
  import type { GridKind } from '../protocol/GridKind'
  import type { TableLink, TableState } from './state.svelte'
  import type { MasterActions } from './actions'
  import { fitCells } from './grid'
  import type { WallBlocks } from '../protocol/WallBlocks'
  import WallChecks from './WallChecks.svelte'

  let {
    table,
    link,
    actions,
    upload,
    calibrating,
    onCalibrate,
    wallBlocks = $bindable(),
  }: {
    table: TableState
    link: TableLink
    actions: MasterActions
    upload: (file: File) => Promise<void>
    calibrating: boolean
    onCalibrate: () => void
    /** Что задерживают новые стены. */
    wallBlocks: WallBlocks
  } = $props()

  const scene = $derived(table.scene!)
  const lighting = $derived(scene.lighting)
  let darkness = $state(0)
  $effect(() => {
    darkness = Math.round(scene.lighting.darkness * 100)
  })
  let name = $state('')
  let kind = $state<GridKind>('square')
  let size = $state(70)
  let feet = $state(5)
  let ox = $state(0)
  let oy = $state(0)
  let cols = $state(30)
  let rows = $state(20)
  let busy = $state(false)

  $effect(() => {
    const g = scene.grid
    name = scene.name
    kind = g.kind
    size = g.size
    feet = g.feet
    ox = g.offsetX
    oy = g.offsetY
    cols = g.cols
    rows = g.rows
  })

  const dirty = $derived(
    kind !== scene.grid.kind || size !== scene.grid.size || feet !== scene.grid.feet || ox !== scene.grid.offsetX ||
      oy !== scene.grid.offsetY || (!scene.map && (cols !== scene.grid.cols || rows !== scene.grid.rows)),
  )

  function rename() {
    if (name.trim() && name !== scene.name) link.send({ type: 'renameScene', sceneId: scene.id, name })
  }

  function apply(e: SubmitEvent) {
    e.preventDefault()
    let grid = { kind, size, feet, offsetX: ox, offsetY: oy, cols, rows }
    if (scene.map) grid = fitCells(grid, scene.map.width, scene.map.height)
    actions.setGrid(grid)
  }

  async function pick(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    busy = true
    try {
      await upload(file)
    } finally {
      busy = false
    }
  }
</script>

<div class="panel">
  <label class="fld"><span class="lab">Название</span>
    <input class="f" bind:value={name} maxlength="60" onblur={rename} onkeydown={(e) => e.key === 'Enter' && (e.currentTarget as HTMLInputElement).blur()} /></label>
  <label class="fld"><span class="lab">Тип карты</span>
    <select class="f" value={scene.mapKind} onchange={(e) => {
      const mapKind = e.currentTarget.value === 'world' ? 'world' : 'tactical'
      link.send({ type: 'travel', action: { kind: 'setMapKind', scene: scene.id, mapKind } })
    }}>
      <option value="tactical">Тактическая карта</option>
      <option value="world">Карта мира</option>
    </select>
  </label>

  <span class="lab">Карта</span>
  <label class="b file" class:busy>
    <Icon name="image" size={16} />
    {busy ? 'Загружаем…' : scene.map ? 'Заменить карту…' : 'Загрузить карту…'}
    <input type="file" accept="image/png,image/jpeg,image/webp,image/gif,.dd2vtt,.uvtt,.df2vtt" onchange={pick} disabled={busy} />
  </label>
  <div class="dim small sub">{scene.map ? `${scene.map.width}×${scene.map.height} px · ` : ""}Можно и файл Universal VTT (.dd2vtt, .uvtt): придут сетка, стены, двери и свет.</div>

  {#if scene.mapKind !== 'world'}
  <form onsubmit={apply}>
    <div class="ph left">Сетка</div>
    <div class="two">
      <label><span class="lab">Тип</span>
        <select class="f" bind:value={kind}>
          <option value="square">Квадрат</option>
          <option value="hexRows">Гекс (ряды)</option>
          <option value="hexCols">Гекс (колонки)</option>
          <option value="none">Нет</option>
        </select></label>
      <label><span class="lab">Клетка, px</span><input class="f" type="number" min="10" max="500" bind:value={size} /></label>
      <label><span class="lab">Масштаб</span>
        <div class="unit"><input class="f" type="number" min="1" max="100" bind:value={feet} /><span>фт</span></div></label>
      <label><span class="lab">Смещение X · Y</span>
        <div class="unit"><input class="f" type="number" step="0.5" bind:value={ox} /><input class="f" type="number" step="0.5" bind:value={oy} /></div></label>
      {#if !scene.map}
        <label><span class="lab">Столбцов</span><input class="f" type="number" min="1" max="300" bind:value={cols} /></label>
        <label><span class="lab">Строк</span><input class="f" type="number" min="1" max="300" bind:value={rows} /></label>
      {/if}
    </div>
    <div class="row">
      <button type="button" class="b cy grow" class:on={calibrating} onclick={onCalibrate} title="Обведите на карте одну клетку">
        <Icon name="grid" size={16} />{calibrating ? 'Обведите клетку…' : 'Калибровать'}
      </button>
      <button class="b gold" disabled={!dirty}>Применить</button>
    </div>
    {#if calibrating}<p class="hint">Растяните рамку ровно по одной клетке карты — размер и смещение сетки подстроятся.</p>{/if}
  </form>

  <div class="ph left">Новые стены</div>
  <WallChecks blocks={wallBlocks} onChange={(b) => (wallBlocks = b)} />

  <div class="ph left">Освещение</div>
  <div class="times">
    {#each daylight as preset (preset.name)}
      <button class="b sm" class:on={Math.abs(lighting.darkness - preset.darkness) < 0.01}
        onclick={() => actions.setAtmosphere({ tint: preset.tint }, preset.darkness)}>{preset.name}</button>
    {/each}
  </div>
  <label class="lab" for="dark">Тьма сцены · {darkness}%</label>
  <input id="dark" class="slider" type="range" min="0" max="100" step="5" bind:value={darkness}
    onchange={() => actions.setLighting({ darkness: darkness / 100 })} />
  <p class="sub dim small">{darkness >= 50 ? 'Темно: без света и тёмного зрения ничего не видно.' : darkness > 0 ? 'Сумерки: видно, но тускло.' : 'Светло.'}</p>
  <label class="chk"><input type="checkbox" checked={lighting.fog} onchange={(e) => actions.setLighting({ fog: (e.currentTarget as HTMLInputElement).checked })} />Туман войны</label>
  <label class="chk"><input type="checkbox" checked={lighting.vision} onchange={(e) => actions.setLighting({ vision: (e.currentTarget as HTMLInputElement).checked })} />Динамическое зрение токенов</label>
  {#if lighting.vision}
    <p class="sub dim small">Память тумана: игроки видят карту там, где уже побывали, но не тех, кто там сейчас.</p>
    <button class="b" title="Игроки снова видят только то, что видят их токены сейчас"
      onclick={() => link.send({ type: 'resetExplored', sceneId: scene.id })}>Сбросить память тумана</button>
  {/if}
  {#if lighting.fog}
    <label class="chk" title="Клетки, которые видят токены игроков, открываются насовсем"><input type="checkbox" checked={lighting.scout} onchange={(e) => actions.setLighting({ scout: (e.currentTarget as HTMLInputElement).checked })} />Герои открывают туман сами</label>
    <div class="row fogrow">
      <button class="b grow" onclick={() => actions.fogAll(true)}>Открыть всё</button>
      <button class="b grow" onclick={() => actions.fogAll(false)}>Закрыть всё</button>
    </div>
  {/if}
  {/if}
</div>

<style>
  .panel { padding: 12px 14px; display: flex; flex-direction: column; gap: 4px; }
  .fld { display: block; margin-bottom: 8px; }
  .file { position: relative; overflow: hidden; width: 100%; }
  .file input { position: absolute; inset: 0; opacity: 0; cursor: pointer; }
  .file.busy { opacity: .6; }
  .sub { margin-top: 4px; }
  .ph { padding: 14px 0 8px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px 10px; margin-bottom: 10px; }
  .unit { display: flex; align-items: center; gap: 6px; }
  .unit span { color: var(--muted); }
  .row { display: flex; gap: 8px; }
  .grow { flex: 1; }
  .b.on { box-shadow: 0 0 0 1px #000, 0 0 14px rgba(102, 198, 221, .5); }
  .hint { font: italic 13px var(--serif); color: #9fe6f7; margin: 8px 0 0; }
  .chk { display: flex; align-items: center; gap: 8px; padding: 3px 0; cursor: pointer; }
  .chk input { accent-color: var(--accent); width: 15px; height: 15px; }
  .slider { width: 100%; accent-color: var(--accent); margin: 6px 0 0; }
  .fogrow { margin-top: 8px; }
  .times { display: grid; grid-template-columns: repeat(4, 1fr); gap: 5px; margin-bottom: 8px; }
  .times .b { height: 28px; padding: 0 4px; font-size: 11.5px; }
  .times .b.on { box-shadow: 0 0 0 1px #000, 0 0 12px color-mix(in srgb, var(--accent) 45%, transparent); color: var(--accent); }
</style>
