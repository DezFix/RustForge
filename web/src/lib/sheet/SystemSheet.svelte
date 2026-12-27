<!-- Лист персонажа по разметке системы: шапка с показателями, вкладки, поля,
     списки, отметки и действия. Один компонент для любой системы — смысл
     полей знает только она, здесь лишь чтение по путям и её же намерения.
     Щелчок по значению с броском шлёт бросок системе. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import Medallion from '../hero/Medallion.svelte'
  import type { Portrait } from '../protocol/Portrait'
  import type { SheetCell } from '../protocol/SheetCell'
  import type { SystemSheets } from '../protocol/SystemSheets'
  import type { Intent } from '../intent'
  import type { TableLink } from '../table/state.svelte'
  import ActionList from './ActionList.svelte'
  import SheetFields from './SheetFields.svelte'
  import { BAG_MIME, ITEM_MIME, TRADE_MIME, giveBag, readBag, readTrade } from '../table/shell/catalog'
  import { fill, get, render, set, toAct, tr, when, type Scope, type SheetAct, type SheetCtx } from './layout'

  let { record, sheets, link, readOnly = false, isMaster = false, heroes = [], acts: given, onAct, itemActs, itemTab, status, effects = [] }: {
    /** Запись персонажа целиком (поля ядра и данные системы). */
    record: { id: string; name: string; img?: string | null } & Record<string, unknown>
    sheets: SystemSheets
    link: TableLink
    readOnly?: boolean
    isMaster?: boolean
    /** Другие персонажи мира — для выбора «кому». */
    heroes?: { id: string; name: string }[]
    /** Действия, если система присылает их отдельно от записи. */
    acts?: SheetAct[]
    onAct?: (a: SheetAct) => void
    /** Кнопки карточки предмета от стола. */
    itemActs?: SheetCtx['itemActs']
    itemTab?: SheetCtx['itemTab']
    /** Состояния с токена: под именем в колонке листа. */
    status?: Snippet
    /** Эффекты на токене: какие переключатели умений включены. */
    effects?: string[]
  } = $props()

  const layout = $derived(sheets.actor!)
  let tab = $state('')
  const current = $derived(layout.tabs.find((t) => t.id === tab) ?? layout.tabs[0])
  const scope = $derived<Scope>({ record, lang: sheets.lang, lists: sheets.lists, vars: { actor: record.id } })
  const data = $derived(get(record, layout.data))
  const acts = $derived.by(() => {
    if (given) return given
    const list = layout.actions?.items ? get(record, layout.actions.items) : null
    return Array.isArray(list) ? list.map((x) => toAct(x as Record<string, unknown>)) : []
  })
  const portrait = $derived(layout.header.portrait ? get(record, layout.header.portrait) : record.img)
  const ctx = $derived<SheetCtx>({
    link, actor: record.id, readOnly, isMaster, heroes: heroes.filter((h) => h.id !== record.id),
    layout, item: sheets.item, acts, effects, onAct, itemActs, itemTab,
  })

  const t = (text: string) => tr(text, sheets.lang)
  const r = (template: string) => render(template, scope)

  /** Записать правку поля: система получает правимые данные целиком. */
  function edit(path: string, value: unknown) {
    if (readOnly || !layout.edit) return
    const next = set(data ?? {}, path, value)
    link.send(fill(layout.edit, { ...scope, vars: { ...scope.vars, data: next } }) as Intent)
  }

  /** Предмет из каталога брошен на лист: система получает свой шаблон `drop`. */
  let taking = $state(false)
  const takes = (e: DragEvent) => !readOnly && ((layout.drop !== undefined && !!e.dataTransfer?.types.includes(ITEM_MIME))
    || !!e.dataTransfer?.types.includes(BAG_MIME) || !!e.dataTransfer?.types.includes(TRADE_MIME))
  function over(e: DragEvent) {
    if (!takes(e)) return
    e.preventDefault()
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy'
    taking = true
  }
  function take(e: DragEvent) {
    taking = false
    const bag = readBag(e)
    if (bag) {
      // Предмет из сумки другого героя — передать этому.
      e.preventDefault()
      void giveBag(bag, record.id, link)
      return
    }
    const trade = readTrade(e)
    if (trade && !readOnly) {
      // Товар лавки или вещь из сундука — купить или взять этому герою.
      e.preventDefault()
      link.send(fill(trade, { ...scope, vars: { to: record.id } }) as Intent)
      return
    }
    const item = e.dataTransfer?.getData(ITEM_MIME)
    if (!takes(e) || !item) return
    e.preventDefault()
    link.send(fill(layout.drop, { ...scope, vars: { ...scope.vars, item } }) as Intent)
  }

  const cellClick = (c: SheetCell) => (c.click !== undefined && !readOnly ? () => link.send(fill(c.click, scope) as Intent) : undefined)
</script>

<div class="sheet" class:taking class:split={(layout.side ?? []).length > 0} role="region" aria-label="Лист персонажа" ondragover={over} ondragleave={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) taking = false }} ondrop={take}>
  {#snippet face(size: number)}
    <div class="face">
      {#if portrait && typeof portrait === 'object'}
        <Medallion portrait={portrait as Portrait} color={String(get(data, 'color') || '#5b1d13')} name={record.name} {link} {size} ring="#7a6f68" />
      {:else}
        <div class="portrait" style:width={`${size}px`} style:height={`${size}px`}>{(record.name || '?').slice(0, 1)}</div>
      {/if}
      {#if layout.header.badge && r(layout.header.badge)}<span class="badge" title={layout.header.badgeHint ? r(layout.header.badgeHint) : undefined}>{r(layout.header.badge)}</span>{/if}
    </div>
  {/snippet}
  {#snippet stats(list: SheetCell[])}
    <div class="stats">
      {#each list.filter((c) => when(c.when, scope)) as c (c.label)}
        {@const click = cellClick(c)}
        <div class="stat" title={r(c.hint)}>
          {#if click}<button class="v clk" onclick={click}>{r(c.value)}</button>{:else}<b class="v">{r(c.value)}</b>{/if}
          <small>{t(c.label)}</small>
          {#if c.sub}<i>{r(c.sub)}</i>{/if}
        </div>
      {/each}
    </div>
  {/snippet}

  {#if (layout.side ?? []).length}
    <aside class="side">
      {@render face(150)}
      <h1>{record.name || 'Безымянный'}</h1>
      {#if layout.header.subtitle}<div class="sub">{r(layout.header.subtitle)}</div>{/if}
      <SheetFields fields={layout.side ?? []} {scope} {data} {ctx} edit={layout.edit ? edit : undefined} />
      {@render status?.()}
      {@render stats(layout.header.stats)}
    </aside>
  {:else}
    <header class="top">
      {@render face(84)}
      <div class="who">
        <h1>{record.name || 'Безымянный'}</h1>
        {#if layout.header.subtitle}<div class="sub">{r(layout.header.subtitle)}</div>{/if}
        {@render stats(layout.header.stats)}
        {@render status?.()}
      </div>
    </header>
  {/if}

  <div class="main">
    {#if layout.tabs.length > 1}
      <nav>
        {#each layout.tabs as tb (tb.id)}
          <button class:on={current?.id === tb.id} onclick={() => (tab = tb.id)}>{t(tb.label)}</button>
        {/each}
      </nav>
    {/if}

    {#if current}
      <div class="pane">
        <SheetFields fields={current.fields} {scope} {data} {ctx} edit={layout.edit ? edit : undefined} />
        {#if current.actions}
          <h5>Действия</h5>
          <ActionList actor={record.id} {acts} {effects} {readOnly} onUse={onAct} groups={layout.actions?.groups ?? []} />
          {#if !acts.length}<p class="dim">Действий нет.</p>{/if}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .sheet { background: var(--panel-solid); color: var(--text); min-height: 100%; display: flex; flex-direction: column; }
  .sheet.split { flex-direction: row; align-items: stretch; }
  .sheet.taking { outline: 3px dashed var(--accent); outline-offset: -3px; }
  .side { width: 220px; flex: none; padding: 10px; border-right: 1px solid var(--line); background: #0003; display: flex; flex-direction: column; gap: 6px; }
  .side .face { align-self: center; }
  .side h1 { font-size: 18px; text-align: center; }
  .side .sub { text-align: center; }
  .side .stats { display: grid; grid-template-columns: repeat(4, 1fr); gap: 4px; margin-top: 2px; }
  .side .stat { min-width: 0; padding: 2px 0; }
  .side .stat:first-child { border-color: var(--brass); border-radius: 5px 5px 14px 14px; }
  .top { display: flex; gap: 10px; padding: 10px; border-bottom: 1px solid var(--line); align-items: flex-start; }
  .face { position: relative; flex: none; }
  .portrait { border: 1px solid var(--line-hi); border-radius: 6px; background: radial-gradient(circle at 50% 35%, #6b4a32, #1d1612); display: grid; place-items: center; font: 700 40px var(--serif); color: #e8d5b0; }
  .badge { position: absolute; right: -4px; bottom: -4px; min-width: 26px; height: 26px; padding: 0 4px; border-radius: 13px; background: var(--accent); color: #fff; font: 700 13px var(--sans); display: grid; place-items: center; border: 2px solid var(--panel-solid); }
  .who { flex: 1; min-width: 0; }
  h1 { margin: 0; font: 700 21px var(--serif); color: var(--brass); }
  .sub { color: var(--muted); font-size: 12px; }
  .stats { display: flex; gap: 5px; margin-top: 6px; flex-wrap: wrap; }
  .stat { border: 1px solid var(--line); border-radius: 5px; padding: 2px 8px; background: var(--panel-2); text-align: center; min-width: 54px; display: flex; flex-direction: column; align-items: center; }
  .stat small { font-size: 9.5px; color: var(--muted); text-transform: uppercase; }
  .stat i { font-size: 11px; color: var(--muted); font-style: normal; }
  .v { font-size: 17px; font-weight: 700; color: var(--text); }
  button.v { background: none; border: 0; padding: 0; font: inherit; font-size: 17px; font-weight: 700; color: var(--brass-hi); cursor: pointer; border-bottom: 1px dotted var(--brass); }
  .main { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  nav { display: flex; border-bottom: 1px solid var(--line); padding: 0 8px; flex-wrap: wrap; }
  nav button { background: none; border: 0; border-bottom: 3px solid transparent; padding: 7px 10px; color: var(--muted); font-weight: 600; cursor: pointer; }
  nav button:hover { color: var(--text); }
  nav button.on { color: #fff; border-bottom-color: var(--accent); }
  .pane { padding: 8px 10px 14px; }
  h5 { margin: 12px 0 2px; font: 600 12px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; }
  .dim { color: var(--muted); font-size: 12.5px; }
  .side :global(.r) { font-size: 12.5px; padding: 3px 0; }
  @media (max-width: 620px) {
    .sheet.split { flex-direction: column; }
    .side { width: auto; border-right: 0; border-bottom: 1px solid var(--line); }
  }
</style>
