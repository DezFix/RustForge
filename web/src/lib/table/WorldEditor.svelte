<script lang="ts">
  import type { Scene } from '../protocol/Scene'
  import type { WorldMapConfig } from '../protocol/WorldMapConfig'
  import { newId, type TableLink, type TableState } from './state.svelte'

  let { table, scene, link, draft = $bindable(), selected = $bindable(), tab = $bindable(), placing, onPlace }: {
    table: TableState; scene: Scene; link: TableLink; draft: WorldMapConfig;
    selected: string; tab: 'points' | 'routes' | 'regions' | 'party'; placing: boolean; onPlace: () => void
  } = $props()
  let date = $state('')
  let days = $state(0)
  let time = $state('08:00')
  const tactical = $derived((table.library?.scenes ?? []).filter((s) => s.mapKind !== 'world' && s.id !== scene.id && s.campaignId === scene.campaignId))
  const point = $derived(draft.points.find((p) => p.id === selected))
  $effect(() => {
    if (table.calendar) {
      date = table.calendar.date
      days = Math.floor(table.calendar.minute / 1440)
      const mins = table.calendar.minute % 1440
      time = `${String(Math.floor(mins / 60)).padStart(2, '0')}:${String(mins % 60).padStart(2, '0')}`
    }
  })

  function save() {
    if (scene.worldMap?.pending || scene.worldMap?.encounter) return
    link.send({ type: 'travel', action: { kind: 'saveMap', scene: scene.id, config: $state.snapshot(draft) } })
  }

  function removePoint(id: string) {
    draft.points = draft.points.filter((p) => p.id !== id)
    draft.routes = draft.routes.filter((edge) => edge.from !== id && edge.to !== id)
    if (draft.start === id) draft.start = draft.points[0]?.id ?? null
    selected = ''
  }

  function removeRegion(id: string) {
    draft.regions = draft.regions.filter((region) => region.id !== id)
    for (const p of draft.points) if (p.region === id) p.region = null
    for (const r of draft.routes) if (r.region === id) r.region = null
  }

  function saveClock() {
    if (!date || !time) return
    const [h, m] = time.split(':').map(Number)
    const minute = days * 1440 + h * 60 + m
    link.send({ type: 'travel', action: { kind: 'setCalendar', scene: scene.id, calendar: { date, minute } } })
  }
</script>

<aside class="editor" aria-label="Редактор карты мира">
  <div class="tabs">
    <button class="b" class:on={tab === 'points'} onclick={() => (tab = 'points')}>Точки</button>
    <button class="b" class:on={tab === 'routes'} onclick={() => (tab = 'routes')}>Пути</button>
    <button class="b" class:on={tab === 'regions'} onclick={() => (tab = 'regions')}>Встречи</button>
    <button class="b" class:on={tab === 'party'} onclick={() => (tab = 'party')}>Группа</button>
  </div>
  <div class="body">
    {#if tab === 'points'}
      <button class="b" aria-pressed={placing} onclick={onPlace}>{placing ? 'Выберите место' : 'Добавить точку'}</button>
      <label>Начальная точка
        <select class="f" bind:value={draft.start}>
          <option value={null}>Первая точка</option>
          {#each draft.points as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
        </select>
      </label>
      {#if draft.points.length}
        <label>Выбранная точка
          <select class="f" bind:value={selected}>
            <option value="">Выберите точку</option>
            {#each draft.points as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
          </select>
        </label>
      {/if}
      {#if point}
        <label>Название точки<input class="f" maxlength="80" bind:value={point.name} /></label>
        <label>Регион привала
          <select class="f" bind:value={point.region}>
            <option value={null}>Без проверок</option>
            {#each draft.regions as region (region.id)}<option value={region.id}>{region.name}</option>{/each}
          </select>
        </label>
        <label>Тактическая сцена
          <select class="f" bind:value={point.tactical}>
            <option value={null}>Без сцены</option>
            {#each tactical as target (target.id)}<option value={target.id}>{target.name}</option>{/each}
          </select>
        </label>
        <button class="b ghost" onclick={() => removePoint(point.id)}>Убрать точку</button>
      {/if}
    {:else if tab === 'routes'}
      <button class="b" disabled={draft.points.length < 2}
        onclick={() => draft.routes.push({ id: newId(), from: draft.points[0].id, to: draft.points[1].id, minutes: 120, region: null })}>Добавить путь</button>
      {#each draft.routes as edge (edge.id)}
        <div class="item">
          <div class="two">
            <label>Откуда<select class="f" bind:value={edge.from}>{#each draft.points as p (p.id)}<option value={p.id}>{p.name}</option>{/each}</select></label>
            <label>Куда<select class="f" bind:value={edge.to}>{#each draft.points as p (p.id)}<option value={p.id}>{p.name}</option>{/each}</select></label>
          </div>
          <label>Длительность пути, мин<input class="f" type="number" min="1" max="10080" bind:value={edge.minutes} /></label>
          <label>Регион пути<select class="f" bind:value={edge.region}>
            <option value={null}>Без проверок</option>
            {#each draft.regions as r (r.id)}<option value={r.id}>{r.name}</option>{/each}
          </select></label>
          <button class="b ghost" onclick={() => (draft.routes = draft.routes.filter((r) => r.id !== edge.id))}>Убрать путь</button>
        </div>
      {/each}
    {:else if tab === 'regions'}
      <button class="b" onclick={() => draft.regions.push({ id: newId(), name: `Регион ${draft.regions.length + 1}`, travelEvery: 60, restEvery: 120, chance: 25, encounters: [], table: null })}>Добавить регион</button>
      {#each draft.regions as region (region.id)}
        <div class="item">
          <label>Название региона<input class="f" maxlength="80" bind:value={region.name} /></label>
          <div class="two">
            <label>В пути, каждые, мин<input class="f" type="number" min="0" max="1440" bind:value={region.travelEvery} /></label>
            <label>На привале, каждые, мин<input class="f" type="number" min="0" max="1440" bind:value={region.restEvery} /></label>
          </div>
          <small>Интервал 15–1440 минут, 0 отключает проверку.</small>
          <label>Вероятность встречи, %<input class="f" type="number" min="0" max="100" bind:value={region.chance} /></label>
          <label>Таблица встреч<select class="f" bind:value={region.table}>
            <option value={null}>Список встреч ниже</option>
            {#each table.rollTables as rt (rt.id)}<option value={rt.id}>{rt.name} ({rt.formula})</option>{/each}
          </select></label>
          {#if region.table}<small>Встреча — бросок этой таблицы (вкладка «Таблицы»); список ниже не используется.</small>{/if}
          {#each region.encounters as encounter, i}
            <div class="encounter">
              <label>Встреча {i + 1}<input class="f" maxlength="80" bind:value={encounter.name} /></label>
              <label>Сцена встречи<select class="f" bind:value={encounter.tactical}>
                <option value={null}>Разыграть на карте мира</option>
                {#each tactical as target (target.id)}<option value={target.id}>{target.name}</option>{/each}
              </select></label>
              <button class="b ghost" onclick={() => region.encounters.splice(i, 1)}>Убрать встречу</button>
            </div>
          {/each}
          <button class="b" onclick={() => region.encounters.push({ name: 'Засада', tactical: null })}>Добавить встречу</button>
          <button class="b ghost" onclick={() => removeRegion(region.id)}>Убрать регион</button>
        </div>
      {/each}
    {:else}
      <p>Герои, которые путешествуют вместе</p>
      {#each table.characters.filter((hero) => !hero.draft) as hero (hero.id)}
        <label class="check"><input type="checkbox" checked={draft.party.includes(hero.id)} onchange={(e) => {
          if (e.currentTarget.checked) draft.party.push(hero.id)
          else draft.party = draft.party.filter((id) => id !== hero.id)
        }} />{hero.sheet?.name || hero.name || 'Безымянный герой'}</label>
      {:else}<small>Сначала завершите создание героев.</small>{/each}
      <div class="item">
        <label>Первый день кампании<input class="f" type="date" bind:value={date} /></label>
        <div class="two">
          <label>Дней прошло<input class="f" type="number" min="0" bind:value={days} /></label>
          <label>Время<input class="f" type="time" bind:value={time} /></label>
        </div>
        <button class="b" onclick={saveClock}>Применить время</button>
      </div>
    {/if}
  </div>
  <footer>
    <button class="b primary" disabled={!!scene.worldMap?.pending || !!scene.worldMap?.encounter} onclick={save}>Сохранить карту мира</button>
  </footer>
</aside>

<style>
  .editor { display: flex; flex-direction: column; min-height: 0; border-left: 1px solid var(--seam2); background: #232120; }
  .tabs { display: flex; flex-wrap: wrap; gap: 4px; padding: 8px; }
  .b { padding-inline: 8px; }
  .body { display: flex; flex-direction: column; gap: 8px; min-height: 0; flex: 1; overflow: auto; padding: 0 10px 10px; }
  label { display: grid; gap: 3px; color: var(--muted); font-size: 12px; min-width: 0; }
  label .f { width: 100%; min-width: 0; box-sizing: border-box; }
  .check { display: flex; align-items: center; gap: 6px; }
  .item, .encounter { display: grid; gap: 6px; padding: 8px 0; border-top: 1px solid var(--seam2); }
  .encounter { padding-left: 9px; border-left: 1px solid var(--seam2); }
  .two { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; }
  footer { padding: 8px 10px; border-top: 1px solid var(--seam2); }
  small { color: var(--muted); }
  p { margin: 0; }
</style>
