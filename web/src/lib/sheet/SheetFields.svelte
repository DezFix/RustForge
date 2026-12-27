<!-- Элементы вкладки листа по разметке системы. Тот же компонент рисует
     раскрытый лист предмета внутри строки списка. -->
<script lang="ts">
  import type { SheetCell } from '../protocol/SheetCell'
  import type { SheetWidget } from '../protocol/SheetWidget'
  import type { SheetButton as Button } from '../protocol/SheetButton'
  import type { Intent } from '../intent'
  import ActionList from './ActionList.svelte'
  import SheetButton from './SheetButton.svelte'
  import ItemGrid from './ItemGrid.svelte'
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
  const denominations = [['gp', 'зм', 'Золото'], ['sp', 'см', 'Серебро'], ['cp', 'мм', 'Медь']] as const
  /** Сколько отнять или прибавить полосе («−/+»). */
  let delta = $state<Record<number, string>>({})

  function shift(w: Extract<SheetWidget, { kind: 'bar' }>, wi: number, sign: number) {
    const n = Math.abs(Math.trunc(Number(delta[wi]) || 0))
    if (!n || !w.path) return
    const max = Number(get(scope.record, w.max) ?? 0) || 0
    const raw = get(data, w.path)
    const cur = raw === null || raw === undefined ? Number(get(scope.record, w.value) ?? max) : Number(raw)
    edit?.(w.path, Math.max(0, Math.min(max || Infinity, cur + sign * n)))
    delta = { ...delta, [wi]: '' }
  }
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
      <input type="checkbox" checked={!!get(data, w.path)} disabled={locked || (w.master && !ctx.isMaster)} onchange={(e) => edit?.(w.path, e.currentTarget.checked)} />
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
      {#if w.value.includes('{sheet.coins.gp}')}
        <div class="r wallet">
          <strong>Кошелёк</strong>
          {#each denominations as [key, unit, name]}
            {@const path = 'coins.' + key}
            <span title={name}>
              {#if ctx.isMaster && !locked}
                <input type="number" aria-label={name} min="0" max="9999999" required value={num(path)}
                  onkeydown={(e) => {
                    if (e.key === 'Escape') e.currentTarget.value = String(num(path))
                    if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur()
                  }}
                  onchange={(e) => {
                    const input = e.currentTarget
                    if (!input.validity.valid) input.value = String(num(path))
                    else if (input.valueAsNumber !== num(path)) edit?.(path, input.valueAsNumber)
                  }} />
              {:else}
                <b class="v">{num(path)}</b>
              {/if}
              {unit}
            </span>
          {/each}
        </div>
      {:else if text.length > 60 && !click}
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
        {@const marked = !!c.mark && when(c.mark, scope)}
        {#if click}
          <button class="cell tile" class:mark={marked} title={r(c.hint)} onclick={click}>
            <small>{t(c.label)}</small><b class="v">{r(c.value)}</b>
            {#if c.sub}<i>{r(c.sub)}</i>{/if}
            {#if c.note}<em>{r(c.note)}{marked ? ' ●' : ''}</em>{/if}
          </button>
        {:else}
          <div class="cell" class:mark={marked} title={r(c.hint)}>
            <small>{t(c.label)}</small><b class="v">{r(c.value)}</b>
            {#if c.sub}<i>{r(c.sub)}</i>{/if}
            {#if c.note}<em>{r(c.note)}</em>{/if}
          </div>
        {/if}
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
            <button class="pip" class:f={i < free} disabled={locked || (!ctx.isMaster && w.used.startsWith('slotsUsed.'))} aria-label={i < free ? 'свободна' : 'потрачена'} onclick={() => pip(w.used, max, i)}></button>
          {/each}
        </span>
      </div>
    {/if}
  {:else if w.kind === 'marks'}
    {#if when(w.when, scope)}
      {@const got = num(w.path)}
      <div class="r">
        <span class="n">{t(w.label)}</span>
        <span class="pips {w.tone}">
          {#each Array.from({ length: w.max }, (_, i) => i) as i (i)}
            <button class="pip" class:f={i < got} disabled={locked || (w.master && !ctx.isMaster)} aria-label={`${t(w.label)}: ${i + 1}`} aria-pressed={i < got}
              onclick={() => edit?.(w.path, i < got ? i : i + 1)}></button>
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
      {#if w.compact}
        <div class="compact">
          {#each rows as row, ri (ri)}
            {@const at = { ...scope, row }}
            {@const marked = !!w.mark && when(w.mark, at)}
            <button class="sk" data-tour={get(row, 'skill') === undefined ? undefined : `skill-${String(get(row, 'skill'))}`} class:mark={marked} title={w.items === 'derived.skills' ? scope.lang['skillDescription.' + String(get(row, 'skill'))] : undefined}
              disabled={w.click === undefined || ctx.readOnly} onclick={() => send(w.click, at)}>
              <span class="dot">{marked ? '●' : '○'}</span><span class="n">{r(w.title, row)}</span>
              {#if w.detail}<small>{r(w.detail, row)}</small>{/if}<b>{r(w.value, row)}</b>
            </button>
          {/each}
        </div>
      {:else}
      {#each rows as row, ri (ri)}
        {@const at = { ...scope, row }}
        {@const rowClick = w.click !== undefined && !ctx.readOnly ? () => send(w.click, at) : undefined}
        {@const canOpen = w.open && !!ctx.item}
        <div class="r" class:open={opened === ri}>
          {#if canOpen || (w.note && r(w.note, row))}
            <button class="n open-row" aria-expanded={opened === ri} onclick={() => (opened = opened === ri ? null : ri)} title={canOpen ? undefined : 'Прочитать'}>{r(w.title, row)}{#if w.detail}<small>{r(w.detail, row)}</small>{/if}</button>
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
        {#if !canOpen && w.note && opened === ri}
          <p class="note">{r(w.note, row)}</p>
        {/if}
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
    {/if}
  {:else if w.kind === 'bar'}
    {#if when(w.when, scope)}
      {@const max = Number(get(scope.record, w.max) ?? 0) || 0}
      {@const cur = Number(get(scope.record, w.value) ?? 0) || 0}
      {@const over = max > 0 && cur > max}
      <div class="bar-w">
        {#if w.label}<small class="bl">{t(w.label)}</small>{/if}
        <div class="bar {w.tone || 'hp'}" class:over>
          <i style:width={`${max ? Math.min(100, (cur / max) * 100) : 0}%`}></i>
          <b>{Math.round(cur * 10) / 10} / {max}</b>{#if w.extra && /[1-9]/.test(r(w.extra))}<small>{r(w.extra)}</small>{/if}
        </div>
        {#if w.path && !locked}
          <div class="shift">
            <button title="Отнять" onclick={() => shift(w, wi, -1)}>−</button>
            <input inputmode="numeric" placeholder="0" value={delta[wi] ?? ''} oninput={(e) => (delta = { ...delta, [wi]: e.currentTarget.value })}
              onkeydown={(e) => { if (e.key === 'Enter') shift(w, wi, e.shiftKey ? 1 : -1) }} />
            <button title="Прибавить" onclick={() => shift(w, wi, 1)}>+</button>
          </div>
        {/if}
      </div>
    {/if}
  {:else if w.kind === 'chips'}
    {#if when(w.when, scope)}
      {@const rows = (get(scope.record, w.items) as unknown[] | undefined) ?? []}
      {#if rows.length}
        <div class="chips">{#each rows as row, ri (ri)}<span class="chip">{r(w.title, row)}</span>{/each}</div>
      {/if}
    {/if}
  {:else if w.kind === 'items'}
    <ItemGrid {w} {scope} {ctx} />
  {:else if w.kind === 'actions'}
    <ActionList actor={ctx.actor} acts={ctx.acts} effects={ctx.effects} readOnly={ctx.readOnly} onUse={ctx.onAct}
      groups={(ctx.layout.actions?.groups ?? []).filter((g) => !w.groups.length || w.groups.includes(g.id))} />
  {/if}
{/each}

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(78px, 1fr)); gap: 5px; margin-bottom: 8px; }
  .cell { border: 1px solid var(--line); border-radius: 6px; background: var(--panel-2); padding: 4px 2px 3px; text-align: center; display: flex; flex-direction: column; align-items: center; color: var(--text); font: inherit; }
  button.cell { cursor: pointer; }
  button.cell:hover { border-color: var(--accent); }
  .cell small { font-size: 10px; color: var(--muted); text-transform: uppercase; }
  .cell i { font-size: 11px; color: var(--muted); font-style: normal; background: #0006; border-radius: 8px; padding: 0 6px; }
  .cell em { font-size: 10.5px; color: var(--muted); font-style: normal; margin-top: 2px; }
  .cell.mark em { color: var(--brass); }
  .cell .v { font-size: 20px; line-height: 1.15; }
  .v { font-size: 15px; font-weight: 700; color: var(--text); }
  button.v { background: none; border: 0; padding: 0; font: inherit; font-weight: 700; color: var(--brass-hi); cursor: pointer; border-bottom: 1px dotted var(--brass); }
  button.v:hover { color: #fff; }
  .r { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 4px 2px; border-bottom: 1px solid #ffffff12; }
  .r.open { background: #ffffff0a; }
  .n { flex: 1; min-width: 0; }
  .n small { display: block; color: var(--muted); font-size: 11.5px; }
  .open-row { background: none; border: 0; padding: 0; text-align: left; font: inherit; color: inherit; cursor: pointer; }
  .open-row:hover { color: var(--brass-hi); }
  .r input[type='number'] { width: 70px; }
  .wallet { color: var(--brass-hi); padding-block: 8px; }
  .wallet strong { margin-right: auto; }
  .wallet span { white-space: nowrap; }
  .r.wallet input[type='number'] { width: 96px; }
  .r small { color: var(--muted); }
  input[type='number'], .shift input { background: #0008; color: var(--text); border: 1px solid var(--line); border-radius: 4px; padding: 2px 4px; }
  h5 { margin: 12px 0 4px; font: 600 12px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; display: flex; justify-content: space-between; gap: 8px; }
  h5 small { color: var(--muted); text-transform: none; letter-spacing: 0; font-weight: 400; }
  .txt { display: flex; flex-direction: column; gap: 2px; margin: 6px 0; font-size: 12px; color: var(--muted); }
  textarea { width: 100%; resize: vertical; font: 13px var(--sans); background: #0006; color: var(--text); border: 1px solid var(--line); border-radius: 4px; padding: 4px 6px; }
  .pips { display: flex; gap: 3px; flex-wrap: wrap; }
  .pip { width: 13px; height: 13px; border-radius: 50%; border: 1.5px solid var(--accent); background: transparent; padding: 0; cursor: pointer; }
  .pip.f { background: var(--accent); }
  .pip:disabled { cursor: default; }
  .good .pip { border-color: #6fbf5a; } .good .pip.f { background: #6fbf5a; }
  .bad .pip { border-color: #c9473b; } .bad .pip.f { background: #c9473b; }
  .btns { display: flex; gap: 4px; flex-wrap: wrap; margin: 8px 0 4px; }
  .item { margin: 0 0 6px 12px; padding: 4px 8px 6px; border-left: 3px solid var(--accent); background: #ffffff08; }
  .sub { color: var(--muted); font-size: 12px; }
  .dim { color: var(--muted); font-size: 12.5px; }
  .long { padding: 4px 2px 6px; font: 13px/1.5 var(--sans); border-bottom: 1px solid #ffffff12; }
  .long small { display: block; font: 11px var(--sans); color: var(--muted); text-transform: uppercase; }
  .compact { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 3px; }
  .sk { display: flex; align-items: center; gap: 6px; background: #ffffff08; border: 1px solid transparent; border-radius: 4px; color: var(--text); padding: 3px 6px; text-align: left; font: inherit; cursor: pointer; }
  .sk:hover:not(:disabled) { border-color: var(--line-hi); }
  .sk:disabled { cursor: default; }
  .sk .dot { color: var(--dim); } .sk.mark .dot { color: var(--brass); }
  .sk small { color: var(--muted); font-size: 11px; }
  .sk b { width: 28px; text-align: right; }
  .bar-w { display: grid; gap: 4px; margin: 2px 0 6px; }
  .bl { font-size: 11px; color: var(--muted); text-transform: uppercase; }
  .bar { position: relative; height: 24px; background: #0009; border: 1px solid var(--line); border-radius: 5px; overflow: hidden; display: flex; align-items: center; justify-content: center; gap: 6px; }
  .bar i { position: absolute; inset: 0 auto 0 0; background: linear-gradient(90deg, #7d1f18, #b8352a); }
  .bar.load i { background: #4f6e35; }
  .bar.load.over i { background: #a3291f; }
  .bar b, .bar small { position: relative; text-shadow: 0 0 3px #000; }
  .bar b { font-size: 14px; } .bar small { color: #9fd3ff; font-size: 11px; }
  .shift { display: grid; grid-template-columns: 30px minmax(0, 1fr) 30px; gap: 4px; }
  .shift input { min-width: 0; width: 100%; box-sizing: border-box; text-align: center; }
  .shift button { width: 30px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 4px; color: var(--text); font-weight: 700; cursor: pointer; }
  .chips { display: flex; flex-wrap: wrap; gap: 4px; margin: 2px 0 6px; }
  .chip { font-size: 11px; border: 1px solid var(--line-hi); border-radius: 10px; padding: 1px 8px; color: var(--text); background: #ffffff0a; }
  .note { margin: 0 0 6px 24px; padding: 6px 8px; border-left: 2px solid var(--brass); background: #ffffff06; font-size: 12.5px; white-space: pre-line; }
</style>
