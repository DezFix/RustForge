<!-- Элементы вкладки листа по разметке системы. Тот же компонент рисует
     раскрытый лист предмета внутри строки списка. -->
<script lang="ts">
  import type { SheetCell } from '../protocol/SheetCell'
  import type { SheetWidget } from '../protocol/SheetWidget'
  import type { SheetButton as Button } from '../protocol/SheetButton'
  import type { Intent } from '../intent'
  import ActionList from './ActionList.svelte'
  import SheetButton from './SheetButton.svelte'
  import Self from './SheetFields.svelte'
  import { fill, get, render, tr, when, type Scope, type SheetCtx } from './layout'


  let { fields, scope, data, ctx, edit }: {
    fields: SheetWidget[]
    scope: Scope
    /** Правимые данные (корень `data` разметки). */
    data: unknown
    ctx: SheetCtx
    /** Записать правку поля; нет — поля только для чтения. */
    edit?: (path: string, value: unknown) => void
  } = $props()

  let opened = $state<number | null>(null)
  const lang = $derived(scope.lang)
  const t = (text: string) => tr(text, lang)
  const r = (template: string, row?: unknown) => render(template, row === undefined ? scope : { ...scope, row })
  const locked = $derived(ctx.readOnly || !edit)

  function send(template: unknown, at: Scope, input?: unknown) {
    if (ctx.readOnly || template === undefined || template === null) return
    ctx.link.send(fill(template, { ...at, vars: { ...at.vars, input } }) as Intent)
  }

  function num(path: string): number {
    const v = get(data, path)
    return typeof v === 'number' ? v : Number(v ?? 0) || 0
  }

  /** Щелчок по отметке: закрашенные — свободные; щелчок по свободной тратит. */
  function pip(used: string, max: number, i: number) {
    const spent = num(used)
    edit?.(used, i < max - spent ? Math.min(max, spent + 1) : Math.max(0, spent - 1))
  }

  const cellClick = (c: SheetCell, row?: unknown) =>
    c.click !== undefined && !ctx.readOnly ? () => send(c.click, row === undefined ? scope : { ...scope, row }) : undefined
  const pipsMax = (w: Extract<SheetWidget, { kind: 'pips' }>) => Number(get(scope.record, w.max) ?? 0) || 0
  const shown = (buttons: Button[], at: Scope) => buttons.filter((b) => (!b.master || ctx.isMaster) && when(b.when, at))
  /** Область строки для её листа предмета: запись — сама строка. */
  const rowScope = (row: unknown): Scope => ({ record: row, lang, lists: scope.lists, vars: { actor: ctx.actor } })
</script>

{#each fields as w, wi (wi)}
  {#if w.kind === 'number'}
    <label class="r">
      <span class="n">{t(w.label || w.path)}</span>
      <input type="number" value={num(w.path)} disabled={locked || (w.master && !ctx.isMaster)}
        onchange={(e) => edit?.(w.path, Number(e.currentTarget.value) || 0)} />
    </label>
  {:else if w.kind === 'toggle'}
    <label class="r">
      <span class="n">{t(w.label || w.path)}</span>
      <input type="checkbox" checked={!!get(data, w.path)} disabled={locked} onchange={(e) => edit?.(w.path, e.currentTarget.checked)} />
    </label>
  {:else if w.kind === 'counter'}
    {@const max = Number(get(scope.record, w.max) ?? 0) || 0}
    {@const raw = get(data, w.path)}
    <label class="r">
      <span class="n">{t(w.label || w.path)}</span>
      <input type="number" min="0" max={max || undefined} value={raw === null || raw === undefined ? max : Number(raw)} disabled={locked}
        onchange={(e) => { const v = Math.max(0, Number(e.currentTarget.value) || 0); edit?.(w.path, max ? Math.min(max, v) : v) }} />
      {#if max}<small>из {max}</small>{/if}
    </label>
  {:else if w.kind === 'text'}
    <label class="txt">
      <span>{t(w.label || w.path)}</span>
      <textarea rows="3" value={String(get(data, w.path) ?? '')} disabled={locked} onchange={(e) => edit?.(w.path, e.currentTarget.value)}></textarea>
    </label>
  {:else if w.kind === 'heading'}
    {#if when(w.when, scope)}<h5>{t(w.label)}{#if w.hint}<small>{r(w.hint)}</small>{/if}</h5>{/if}
  {:else if w.kind === 'value'}
    {#if when(w.when, scope)}
      {@const click = cellClick(w)}
      {@const text = r(w.value)}
      {#if text.length > 60 && !click}
        <div class="long"><small>{t(w.label)}</small>{text}</div>
      {:else}
        <div class="r">
          <span class="n">{t(w.label)}{#if w.sub}<small>{r(w.sub)}</small>{/if}</span>
          {#if click}<button class="v clk" onclick={click}>{text}</button>{:else}<b class="v">{text}</b>{/if}
        </div>
      {/if}
    {/if}
  {:else if w.kind === 'grid'}
    <div class="grid">
      {#each w.cells.filter((c) => when(c.when, scope)) as c (c.label)}
        {@const click = cellClick(c)}
        <div class="cell">
          <small>{t(c.label)}</small>
          {#if click}<button class="v clk" onclick={click}>{r(c.value)}</button>{:else}<b class="v">{r(c.value)}</b>{/if}
          {#if c.sub}<i>{r(c.sub)}</i>{/if}
        </div>
      {/each}
    </div>
  {:else if w.kind === 'pips'}
    {@const max = pipsMax(w)}
    {#if max > 0}
      {@const free = max - num(w.used)}
      <div class="r">
        <span class="n">{t(w.label)}</span>
        <span class="pips">
          {#each Array.from({ length: max }, (_, i) => i) as i (i)}
            <button class="pip" class:f={i < free} disabled={locked} aria-label={i < free ? 'свободна' : 'потрачена'} onclick={() => pip(w.used, max, i)}></button>
          {/each}
        </span>
      </div>
    {/if}
  {:else if w.kind === 'buttons'}
    {@const list = shown(w.buttons, scope)}
    {#if list.length}
      <div class="btns">
        {#each list as b (b.label)}
          <SheetButton button={b} {scope} heroes={ctx.heroes} disabled={ctx.readOnly} onSend={(input) => send(b.click, scope, input)} />
        {/each}
      </div>
    {/if}
  {:else if w.kind === 'list'}
    {#if when(w.when, scope)}
      {@const rows = (get(scope.record, w.items) as unknown[] | undefined) ?? []}
      {#if w.label}<h5>{t(w.label)}</h5>{/if}
      {#each rows as row, ri (ri)}
        {@const at = { ...scope, row }}
        {@const rowClick = w.click !== undefined && !ctx.readOnly ? () => send(w.click, at) : undefined}
        {@const canOpen = w.open && !!ctx.item}
        <div class="r" class:open={opened === ri}>
          {#if canOpen}
            <button class="n open-row" aria-expanded={opened === ri} onclick={() => (opened = opened === ri ? null : ri)}>{r(w.title, row)}{#if w.detail}<small>{r(w.detail, row)}</small>{/if}</button>
          {:else}
            <span class="n">{r(w.title, row)}{#if w.detail}<small>{r(w.detail, row)}</small>{/if}</span>
          {/if}
          {#if w.value}
            {#if rowClick}<button class="v clk" onclick={rowClick}>{r(w.value, row)}</button>{:else}<b class="v">{r(w.value, row)}</b>{/if}
          {/if}
          {#each shown(w.buttons, at) as b (b.label)}
            <SheetButton button={b} scope={at} heroes={ctx.heroes} disabled={ctx.readOnly} onSend={(input) => send(b.click, at, input)} />
          {/each}
        </div>
        {#if canOpen && opened === ri && ctx.item}
          {@const inner = rowScope(row)}
          <div class="item">
            {#if ctx.item.header.subtitle}<div class="sub">{render(ctx.item.header.subtitle, inner)}</div>{/if}
            {#each ctx.item.tabs as tab (tab.id)}
              <Self fields={tab.fields} scope={inner} data={row} {ctx} />
            {/each}
          </div>
        {/if}
      {:else}
        {#if w.empty}<p class="dim">{t(w.empty)}</p>{/if}
      {/each}
    {/if}
  {:else if w.kind === 'actions'}
    <ActionList actor={ctx.actor} acts={ctx.acts} readOnly={ctx.readOnly} onUse={ctx.onAct}
      groups={(ctx.layout.actions?.groups ?? []).filter((g) => !w.groups.length || w.groups.includes(g.id))} />
  {/if}
{/each}

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(78px, 1fr)); gap: 6px; margin-bottom: 8px; }
  .cell { border: 1px solid #b29a6e; border-radius: 4px; background: #f6efe2; padding: 4px; text-align: center; display: flex; flex-direction: column; align-items: center; }
  .cell small { font-size: 10.5px; color: #6a5a48; text-transform: uppercase; }
  .cell i { font-size: 11px; color: #6a5a48; font-style: normal; }
  .cell .v { font-size: 20px; }
  .v { font-size: 16px; font-weight: 700; color: #2a2420; }
  button.v { background: none; border: 0; padding: 0; font: inherit; font-weight: 700; color: #7a1a12; cursor: pointer; border-bottom: 1px dotted #8b2a1d; }
  button.v:hover { color: #b0301f; }
  .r { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 4px 2px; border-bottom: 1px solid #b29a6e55; }
  .r.open { background: #e4d8c2; }
  .n { flex: 1; min-width: 0; }
  .n small { display: block; color: #6a5a48; font-size: 11.5px; }
  .open-row { background: none; border: 0; padding: 0; text-align: left; font: inherit; color: inherit; cursor: pointer; }
  .open-row:hover { color: #7a1a12; }
  .r input[type='number'] { width: 70px; }
  .r small { color: #6a5a48; }
  input[type='number'] { background: #f6efe2; color: #2a2420; border: 1px solid #b29a6e; border-radius: 3px; padding: 2px 4px; }
  h5 { margin: 12px 0 2px; font: 700 12px var(--sans); color: #5b1d13; text-transform: uppercase; letter-spacing: .5px; display: flex; justify-content: space-between; gap: 8px; }
  h5 small { color: #6a5a48; text-transform: none; letter-spacing: 0; font-weight: 400; }
  .txt { display: flex; flex-direction: column; gap: 2px; margin: 6px 0; font-size: 12px; color: #6a5a48; }
  textarea { width: 100%; resize: vertical; font: 14px var(--serif); background: #f6efe2; color: #2a2420; border: 1px solid #b29a6e; border-radius: 4px; padding: 4px 6px; }
  .pips { display: flex; gap: 3px; flex-wrap: wrap; }
  .pip { width: 13px; height: 13px; border-radius: 50%; border: 1.5px solid #8b2a1d; background: transparent; padding: 0; cursor: pointer; }
  .pip.f { background: #8b2a1d; }
  .pip:disabled { cursor: default; }
  .btns { display: flex; gap: 4px; flex-wrap: wrap; margin: 8px 0 4px; }
  .item { margin: 0 0 6px 12px; padding: 4px 8px 6px; border-left: 3px solid #8b2a1d; background: #f3ead9; }
  .sub { color: #6a5a48; font-size: 12px; font-style: italic; }
  .dim { color: #6a5a48; font-size: 12.5px; }
  .long { padding: 4px 2px 6px; font: 14px/1.5 var(--serif); border-bottom: 1px solid #b29a6e55; }
  .long small { display: block; font: 11px var(--sans); color: #6a5a48; text-transform: uppercase; }
</style>
