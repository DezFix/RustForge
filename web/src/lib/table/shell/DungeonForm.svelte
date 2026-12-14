<!-- Генератор подземелий (вкладка «Сцены», только мастер): форма с
     предпросмотром. Одинаковый код и число комнат дают одну и ту же карту;
     щелчок по комнате на предпросмотре делает её входом. -->
<script lang="ts">
  import Modal from '../../ui/Modal.svelte'
  import type { Library } from '../../protocol/Library'
  import type { DungeonArgs } from '../../protocol/DungeonArgs'
  import type { TableLink, TableState } from '../state.svelte'

  let { lib, table, campaign = '', link, onRun, onClose }: {
    lib: Library
    table: TableState
    /** Кампания по умолчанию (где сейчас мастер). */
    campaign?: string
    link: TableLink; onRun?: () => void; onClose: () => void
  } = $props()

  const MAX_SEED = 4294967295
  const randomSeed = () => Math.floor(Math.random() * MAX_SEED)

  let name = $state('Подземелье')
  // Код карты сразу случайный: предпросмотр и итог совпадут.
  let seed = $state<number | ''>(randomSeed())
  let rooms = $state(6)
  let torches = $state(true)
  let chests = $state(true)
  let secrets = $state(false)
  let entrance = $state(0)
  // svelte-ignore state_referenced_locally
  let campaignId = $state(campaign || lib.campaigns[0]?.id || '')

  const args = (): DungeonArgs => ({
    name, seed: seed === '' ? null : Number(seed), rooms: Number(rooms) || 0,
    torches, chests, secrets, entrance, campaign: campaignId || null,
  })

  const preview = $derived(table.dungeonPreview)
  // Новый предпросмотр после каждого изменения полей (с короткой задержкой на ввод).
  $effect(() => {
    const a = args()
    const timer = setTimeout(() => link.send({ type: 'dungeon', args: a, preview: true }), 150)
    return () => clearTimeout(timer)
  })
  // Входа с таким номером больше нет (комнат стало меньше) — первая комната.
  $effect(() => {
    if (preview && !preview.rooms.some((r) => r.index === entrance)) entrance = 0
  })

  function run() {
    onRun?.()
    link.send({ type: 'dungeon', args: args(), preview: false })
    onClose()
  }
</script>

<Modal title="Генератор подземелий" width={560} {onClose}>
  <div class="pv">
    {#if preview}
      <div class="pic" style:aspect-ratio="{preview.width} / {preview.height}">
        <img src="data:image/png;base64,{preview.png}" alt="Предпросмотр" />
        {#each preview.rooms as r (r.index)}
          <button class="spot" class:on={entrance === r.index} style:left="{r.x * 100}%" style:top="{r.y * 100}%"
            title="Комната {r.index + 1}" aria-label="Комната {r.index + 1}" onclick={() => (entrance = r.index)}>{r.index + 1}</button>
        {/each}
      </div>
      {#if preview.note}<p class="note">{preview.note}</p>{/if}
    {:else}
      <p class="note">Рисую предпросмотр…</p>
    {/if}
  </div>
  <label class="lbl">Название сцены<input class="f" bind:value={name} maxlength="60" /></label>
  <label class="lbl">Код карты
    <span class="row">
      <input class="f" type="number" min="0" max={MAX_SEED} placeholder="Случайный" value={seed}
        oninput={(e) => (seed = e.currentTarget.value === '' ? '' : Number(e.currentTarget.value))} />
      <button class="b" type="button" onclick={() => (seed = randomSeed())}>Другой вариант</button>
    </span>
  </label>
  <label class="lbl">Число комнат<input class="f" type="number" min="3" max="12" bind:value={rooms} /></label>
  <label class="lbl check"><input type="checkbox" bind:checked={torches} />Факелы на стенах</label>
  <label class="lbl check"><input type="checkbox" bind:checked={chests} />Сундуки</label>
  <label class="lbl check"><input type="checkbox" bind:checked={secrets} />Тайные комнаты</label>
  <div class="lbl">Комната входа<span class="pick">Комната {entrance + 1}</span></div>
  <label class="lbl">Кампания
    <select class="f" bind:value={campaignId}>
      {#each lib.campaigns as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
    </select>
  </label>
  <p class="note">Одинаковый код и число комнат дают одну и ту же карту. Щёлкните комнату на предпросмотре, чтобы сделать её входом. Тайное на предпросмотре — лиловым: его видит только мастер.</p>
  {#snippet foot()}
    <button class="b" onclick={onClose}>Отмена</button>
    <button class="b primary" onclick={run}>Создать сцену</button>
  {/snippet}
</Modal>

<style>
  .lbl { display: flex; flex-direction: column; gap: 3px; margin-bottom: 8px; font-size: 12px; color: var(--muted); }
  .lbl.check { flex-direction: row; align-items: center; gap: 8px; font-size: 14px; color: var(--text); cursor: pointer; }
  .check input { accent-color: var(--accent); width: 15px; height: 15px; margin: 0; }
  .row { display: flex; gap: 6px; }
  .row .f { flex: 1; min-width: 0; }
  .pick { font: italic 14px var(--serif); color: var(--accent); }
  .note { color: var(--dim); font-size: 12px; margin: 0 0 8px; }
  .pv { margin-bottom: 8px; }
  .pic { position: relative; width: 100%; max-height: 340px; background: #16181b; border: 1px solid var(--line); border-radius: 3px; overflow: hidden; }
  .pic img { position: absolute; inset: 0; width: 100%; height: 100%; image-rendering: pixelated; }
  .spot {
    position: absolute; transform: translate(-50%, -50%); width: 22px; height: 22px; padding: 0;
    border-radius: 50%; border: 1px solid #000a; background: #f2e8d5cc; color: #222;
    font: 600 11px var(--sans); cursor: pointer; line-height: 20px;
  }
  .spot:hover { background: #fff; }
  .spot.on { background: var(--accent); color: #fff; box-shadow: 0 0 0 2px #fff8; }
</style>
