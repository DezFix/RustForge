<!-- Сетка предметов листа: ряд надетого, ячейки с картинками и карточка
     выбранного. Что значат поля, знает система: здесь только строки по пути,
     условия отбора и её же намерения. Ячейку можно перетащить на токен
     другого героя, его портрет или строку отряда (передать), на карту (положить
     на землю) или в окно лавки (продать). -->
<script lang="ts">
  import { both } from '../i18n/screen'
  import ItemArt from '../hero/ItemArt.svelte'
  import type { SheetWidget } from '../protocol/SheetWidget'
  import type { SheetButton as Button } from '../protocol/SheetButton'
  import type { Intent } from '../intent'
  import SheetButton from './SheetButton.svelte'
  import { dragBag } from '../table/shell/catalog'
  import { fill, get, render, tr, when, type Scope, type SheetCtx } from './layout'

  let { w, scope, ctx }: { w: Extract<SheetWidget, { kind: 'items' }>; scope: Scope; ctx: SheetCtx } = $props()

  type Row = Record<string, unknown> & { id: string; name: string }
  const rows = $derived(((get(scope.record, w.items) as Row[] | undefined) ?? []).filter((x) => x && typeof x === 'object'))
  let filter = $state(0)
  let query = $state('')
  let second = $state(false)
  let picked = $state<string | null>(null)
  const at = (row: unknown): Scope => ({ ...scope, row })
  const t = (text: string) => tr(text, scope.lang)
  const visible = $derived(rows.filter((row) => {
    const f = w.filters[filter]
    if (f && !when(f.when, at(row))) return false
    return !query.trim() || both(row.name).toLowerCase().includes(query.trim().toLowerCase())
  }))
  const cells = $derived(Math.max(w.cells || 0, Math.ceil((visible.length + 1) / 6) * 6))
  const selected = $derived(rows.find((r) => r.id === picked) ?? null)
  // Одинаковых мест бывает два (кольца): одна вещь занимает одно.
  const slotRows = $derived.by(() => {
    const placed = new Set<Row>()
    return w.slots.map((s) => {
      const row = rows.find((r) => !placed.has(r) && when(s.when, at(r))) ?? null
      if (row) placed.add(row)
      return row
    })
  })
  const shown = (buttons: Button[], s: Scope) => buttons.filter((b) => (!b.master || ctx.isMaster) && when(b.when, s))

  function send(template: unknown, s: Scope, input?: unknown) {
    if (ctx.readOnly || template === undefined || template === null) return
    ctx.link.send(fill(template, { ...s, vars: { ...s.vars, input } }) as Intent)
  }

  /** Двойной щелчок — основная кнопка (использовать, надеть, снять); у
   *  остальных вещей ничего не происходит. */
  function quick(row: Row) {
    const b = shown(w.buttons, at(row)).find((x) => x.primary && !x.input)
    if (b) send(b.click, at(row))
  }

  function drag(e: DragEvent, row: Row) {
    if (ctx.readOnly) return e.preventDefault()
    picked = row.id
    dragBag(e, { actor: ctx.actor, row, give: w.give, ground: w.ground })
  }

  const qty = (row: Row) => Number(row.qty ?? 1)
</script>

<div class="inv">
  {#if ctx.itemTab}
    <div class="seg" role="tablist">
      <button class="b sm" class:on={!second} role="tab" aria-selected={!second} onclick={() => (second = false)}>Вещи</button>
      <button class="b sm" class:on={second} role="tab" aria-selected={second} onclick={() => (second = true)}>{ctx.itemTab.label}</button>
    </div>
  {/if}
  {#if second && ctx.itemTab}{@render ctx.itemTab.body()}{:else}
  <div class="tools">
    <input class="f q" placeholder="Поиск предмета" bind:value={query} />
    {#each w.filters as f, fi (fi)}
      <button class="chip" class:on={filter === fi} onclick={() => (filter = fi)}>{t(f.label)}</button>
    {/each}
  </div>

  {#if w.slots.length}
    <div class="worn">
      {#each w.slots as s, si (si)}
        {@const row = slotRows[si]}
        <button class="slot" class:full={!!row} title={row ? row.name : t(s.label)} disabled={!row} onclick={() => row && (picked = row.id)}
          ondblclick={() => row && quick(row)}>
          {#if row}<ItemArt link={ctx.link} seed={String(row.art || row.name)} kind={String(row.kind ?? '')} name={row.name} asset={(row.image as string) || null} size={34} />{/if}
          <small>{t(s.label)}</small>
        </button>
      {/each}
      {#if w.tally}<span class="hint">{render(w.tally, scope)}</span>{/if}
    </div>
  {/if}

  <div class="body">
    <div class="grid">
      {#each visible as row (row.id)}
        <button class="cell" class:sel={picked === row.id} class:eq={!!row.equipped} title={row.name} draggable={!ctx.readOnly}
          ondragstart={(e) => drag(e, row)} onclick={() => (picked = picked === row.id ? null : row.id)} ondblclick={() => quick(row)}>
          <ItemArt link={ctx.link} seed={String(row.art || row.name)} kind={String(row.kind ?? '')} name={row.name} asset={(row.image as string) || null} size={44} />
          {#if qty(row) > 1}<b class="qty">{qty(row)}</b>{/if}
          {#if row.charges}<i class="ch">{row.charges}</i>{/if}
        </button>
      {/each}
      {#each Array.from({ length: Math.max(0, cells - visible.length) }, (_, i) => i) as i (i)}
        <span class="cell empty"></span>
      {/each}
    </div>

    <aside class="card">
      {#if selected}
        {@const s = at(selected)}
        <div class="head">
          <ItemArt link={ctx.link} seed={String(selected.art || selected.name)} kind={String(selected.kind ?? '')} name={selected.name} asset={(selected.image as string) || null} size={46} />
          <div><b>{selected.name}</b><small>{selected.kind}</small></div>
        </div>
        {#if selected.info}<p>{selected.info}</p>{/if}
        <div class="meta">
          {#if qty(selected) > 1}<span>×{qty(selected)}</span>{/if}
          {#if selected.meta}<span>{selected.meta}</span>{/if}
          {#if selected.charges}<span>заряды {selected.charges}</span>{/if}
        </div>
        {#if !ctx.readOnly}
          <div class="acts">
            {#each shown(w.buttons, s) as b (b.label)}
              <SheetButton button={b} scope={s} heroes={ctx.heroes} disabled={ctx.readOnly} onSend={(input) => send(b.click, s, input)} />
            {/each}
            {#each ctx.itemActs?.(selected) ?? [] as a (a.label)}
              <button class="b sm" onclick={a.run}>{a.label}</button>
            {/each}
          </div>
        {/if}
      {:else}
        <p class="dim">{rows.length ? 'Выберите предмет: щелчок — карточка, двойной щелчок — использовать или надеть. Перетащите на токен другого героя, чтобы передать, или на карту, чтобы положить на землю.' : t(w.empty || 'Сумка пуста.')}</p>
      {/if}
    </aside>
  </div>
  {/if}
</div>

<style>
  .seg { display: flex; gap: 4px; margin-bottom: 6px; }
  .inv { display: grid; gap: 8px; }
  .tools { display: flex; gap: 4px; align-items: center; flex-wrap: wrap; }
  .q { flex: 0 1 170px; min-width: 100px; height: 26px; }
  .worn { display: flex; gap: 6px; align-items: center; padding: 6px; background: #0004; border: 1px solid var(--line); border-radius: 6px; flex-wrap: wrap; }
  .slot { width: 54px; height: 58px; border: 1px dashed var(--line); border-radius: 6px; background: none; display: grid; justify-items: center; align-content: center; gap: 2px; padding: 0; color: var(--muted); }
  .slot.full { border-style: solid; border-color: var(--brass); background: #c9aa7114; cursor: pointer; }
  .slot small { font-size: 9.5px; }
  .hint { margin-left: auto; }
  .body { display: grid; grid-template-columns: 1fr minmax(170px, 220px); gap: 8px; align-items: start; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, 54px); gap: 5px; }
  .cell { position: relative; width: 54px; height: 54px; border: 1px solid var(--line); border-radius: 6px; background: radial-gradient(circle at 50% 40%, #3a3532, #1e1c1b); display: grid; place-items: center; padding: 0; cursor: grab; }
  .cell :global(.art) { border: 0; background: none; }
  .cell:hover { border-color: var(--line-hi); }
  .cell.sel { border-color: var(--accent); box-shadow: 0 0 8px #ff640066; }
  .cell.eq::after { content: ''; position: absolute; left: 3px; top: 3px; width: 7px; height: 7px; border-radius: 50%; background: var(--brass); }
  .cell.empty { background: #0003; border-style: dashed; cursor: default; }
  .qty { position: absolute; right: 3px; bottom: 1px; font-size: 11px; color: #fff; text-shadow: 0 0 3px #000, 0 0 2px #000; }
  .ch { position: absolute; right: 3px; top: 1px; font-size: 9.5px; font-style: normal; color: #9fd3ff; text-shadow: 0 0 3px #000; }
  .card { background: #0005; border: 1px solid var(--line); border-radius: 6px; padding: 8px; display: grid; gap: 6px; font-size: 12.5px; }
  .head { display: flex; gap: 8px; align-items: center; }
  .head b { display: block; color: var(--brass-hi); }
  .head small { color: var(--muted); }
  .card p { margin: 0; color: #cfc7be; max-height: 140px; overflow: auto; }
  .meta { display: flex; gap: 8px; color: var(--muted); font-size: 11.5px; flex-wrap: wrap; }
  .acts { display: flex; flex-wrap: wrap; gap: 4px; }
  .dim { color: var(--muted); margin: 0; }
  @media (max-width: 640px) { .body { grid-template-columns: 1fr; } }
</style>
