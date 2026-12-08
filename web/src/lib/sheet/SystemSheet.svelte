<!-- Лист персонажа по разметке системы: шапка с показателями, вкладки, поля,
     списки, отметки и действия. Один компонент для любой системы — смысл
     полей знает только она, здесь лишь чтение по путям и её же намерения.
     Щелчок по значению с броском шлёт бросок системе. -->
<script lang="ts">
  import Medallion from '../hero/Medallion.svelte'
  import type { Portrait } from '../protocol/Portrait'
  import type { SheetCell } from '../protocol/SheetCell'
  import type { SystemSheets } from '../protocol/SystemSheets'
  import type { Intent } from '../intent'
  import type { TableLink } from '../table/state.svelte'
  import ActionList from './ActionList.svelte'
  import SheetFields from './SheetFields.svelte'
  import { ITEM_MIME } from '../table/shell/catalog'
  import { fill, get, render, set, toAct, tr, when, type Scope, type SheetAct, type SheetCtx } from './layout'

  let { record, sheets, link, readOnly = false, isMaster = false, heroes = [], acts: given, onAct }: {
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
    layout, item: sheets.item, acts, onAct,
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
  const takes = (e: DragEvent) => !readOnly && layout.drop !== undefined && !!e.dataTransfer?.types.includes(ITEM_MIME)
  function over(e: DragEvent) {
    if (!takes(e)) return
    e.preventDefault()
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy'
    taking = true
  }
  function take(e: DragEvent) {
    taking = false
    const item = e.dataTransfer?.getData(ITEM_MIME)
    if (!takes(e) || !item) return
    e.preventDefault()
    link.send(fill(layout.drop, { ...scope, vars: { ...scope.vars, item } }) as Intent)
  }

  const cellClick = (c: SheetCell) => (c.click !== undefined && !readOnly ? () => link.send(fill(c.click, scope) as Intent) : undefined)
</script>

<div class="sheet" class:taking role="region" aria-label="Лист персонажа" ondragover={over} ondragleave={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) taking = false }} ondrop={take}>
  <header class="top">
    {#if portrait && typeof portrait === 'object'}
      <Medallion portrait={portrait as Portrait} color={String(get(data, 'color') || '#5b1d13')} name={record.name} {link} size={84} ring="#8a7550" />
    {:else}
      <div class="portrait">{(record.name || '?').slice(0, 1)}</div>
    {/if}
    <div class="who">
      <h1>{record.name || 'Безымянный'}</h1>
      {#if layout.header.subtitle}<div class="sub">{r(layout.header.subtitle)}</div>{/if}
      <div class="stats">
        {#each layout.header.stats.filter((c) => when(c.when, scope)) as c (c.label)}
          {@const click = cellClick(c)}
          <div class="stat" title={r(c.hint)}>
            {#if click}<button class="v clk" onclick={click}>{r(c.value)}</button>{:else}<b class="v">{r(c.value)}</b>{/if}
            <small>{t(c.label)}</small>
            {#if c.sub}<i>{r(c.sub)}</i>{/if}
          </div>
        {/each}
      </div>
    </div>
  </header>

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
        <ActionList actor={record.id} {acts} {readOnly} onUse={onAct} groups={layout.actions?.groups ?? []} />
        {#if !acts.length}<p class="dim">Действий нет.</p>{/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .sheet { background: #ece3d2; color: #2a2420; min-height: 100%; display: flex; flex-direction: column; }
  .sheet.taking { outline: 3px dashed #8b2a1d; outline-offset: -3px; }
  .top { display: flex; gap: 10px; padding: 10px; border-bottom: 2px solid #b29a6e; align-items: flex-start; }
  .portrait { width: 84px; height: 84px; flex: none; border: 2px solid #8a7550; border-radius: 4px; background: radial-gradient(circle at 50% 35%, #b98a5a, #4c3222); display: grid; place-items: center; font: 700 34px var(--serif); color: #f3e5c8; }
  .who { flex: 1; min-width: 0; }
  h1 { margin: 0; font: 700 22px var(--serif); color: #5b1d13; }
  .sub { color: #6a5a48; font-size: 12.5px; }
  .stats { display: flex; gap: 6px; margin-top: 6px; flex-wrap: wrap; }
  .stat { border: 1px solid #b29a6e; border-radius: 4px; padding: 2px 8px; background: #f6efe2; text-align: center; min-width: 58px; display: flex; flex-direction: column; align-items: center; }
  .stat small { font-size: 10.5px; color: #6a5a48; text-transform: uppercase; }
  .stat i { font-size: 11px; color: #6a5a48; font-style: normal; }
  .v { font-size: 17px; font-weight: 700; color: #2a2420; }
  button.v { background: none; border: 0; padding: 0; font: inherit; font-size: 17px; font-weight: 700; color: #7a1a12; cursor: pointer; border-bottom: 1px dotted #8b2a1d; }
  nav { display: flex; border-bottom: 1px solid #b29a6e; padding: 0 8px; flex-wrap: wrap; }
  nav button { background: none; border: 0; border-bottom: 3px solid transparent; padding: 6px 10px; color: #6a5a48; font-weight: 600; cursor: pointer; }
  nav button.on { color: #5b1d13; border-bottom-color: #8b2a1d; }
  .pane { padding: 8px 10px 14px; }
  h5 { margin: 12px 0 2px; font: 700 12px var(--sans); color: #5b1d13; text-transform: uppercase; letter-spacing: .5px; }
  .dim { color: #6a5a48; font-size: 12.5px; }
  /* Список действий на пергаменте. */
  .pane :global(h5) { color: #5b1d13; }
  .pane :global(.r .n small) { color: #6a5a48; }
  .pane :global(.r svg) { color: #8b2a1d; }
</style>
