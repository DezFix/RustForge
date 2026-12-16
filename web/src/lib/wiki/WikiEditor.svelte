<!-- Редактор записи журнала «Мой мир»: страницы (секретные видит только
     мастер), Markdown с панелью, ссылки на статьи, персонажей и предметы,
     живой предпросмотр. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import { blankPage, type ItemDraft } from './item'
  import ItemFields from '../hero/ItemFields.svelte'
  import type { TableLink, TableState } from '../table/state.svelte'
  import { renderMarkdown } from './markdown'
  import { WORLD_SECTIONS } from './sections'

  let {
    initial,
    isNew,
    link,
    table,
    onSave,
    onDelete,
    onCancel,
  }: { initial: ItemDraft; isNew: boolean; link: TableLink; table: TableState; onSave: (d: ItemDraft) => void; onDelete?: () => void; onCancel: () => void } = $props()

  // Черновик правки — копия, отдельная от пришедшей статьи.
  // svelte-ignore state_referenced_locally
  let d = $state<ItemDraft>({
    ...initial,
    pages: initial.pages.length ? initial.pages.map((p) => ({ ...p })) : [{ ...blankPage(), body: initial.body }],
    body: '',
    item: initial.item ? { ...initial.item } : undefined,
  })
  let at = $state(0)
  const page = $derived(d.pages[Math.min(at, d.pages.length - 1)])
  let area = $state<HTMLTextAreaElement>() as unknown as HTMLTextAreaElement
  let sure = $state(false)
  let linkTo = $state('')
  const preview = $derived(renderMarkdown(page?.body ?? ''))
  /** На кого можно сослаться: персонажи и предметы мира. */
  const targets = $derived([
    ...table.heroes.map((h) => ({ ref: `@actor:${h.id}`, name: h.name, kind: 'Персонаж' })),
    ...(table.wikiCatalog ?? []).filter((a) => a.inventoryItem && a.id.startsWith('world/')).map((a) => ({ ref: `@item:${a.id}`, name: a.title, kind: 'Предмет' })),
  ])

  function insertLink() {
    const t = targets.find((x) => x.ref === linkTo)
    linkTo = ''
    if (!t || !page) return
    const { selectionStart: a, selectionEnd: b, value } = area
    page.body = value.slice(0, a) + `[[${t.ref}|${t.name}]]` + value.slice(b)
    requestAnimationFrame(() => area.focus())
  }

  function addPage() {
    d.pages.push(blankPage())
    at = d.pages.length - 1
  }
  function dropPage() {
    if (d.pages.length < 2) return
    d.pages.splice(at, 1)
    at = Math.max(0, at - 1)
  }
  function movePage(by: number) {
    const to = at + by
    if (to < 0 || to >= d.pages.length) return
    const [p] = d.pages.splice(at, 1)
    d.pages.splice(to, 0, p)
    at = to
  }

  /** Обернуть выделение разметкой. */
  function wrap(before: string, after = before, placeholder = 'текст') {
    const { selectionStart: a, selectionEnd: b, value } = area
    const sel = value.slice(a, b) || placeholder
    page.body = value.slice(0, a) + before + sel + after + value.slice(b)
    requestAnimationFrame(() => {
      area.focus()
      area.setSelectionRange(a + before.length, a + before.length + sel.length)
    })
  }
  function linePrefix(prefix: string) {
    const { selectionStart: a, value } = area
    const start = value.lastIndexOf('\n', a - 1) + 1
    page.body = value.slice(0, start) + prefix + value.slice(start)
    requestAnimationFrame(() => area.focus())
  }
</script>

<div class="ed">
  <div class="row">
    <label class="grow"><span class="lab">Название</span><input class="f big" bind:value={d.title} maxlength="80" placeholder={d.item ? 'Название предмета' : 'Кузня Вейлмора'} /></label>
    {#if !d.item}
    <label><span class="lab">Раздел</span>
      <select class="f" bind:value={d.section}>
        {#each WORLD_SECTIONS as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
      </select>
    </label>
    {/if}
    <label class="vis"><input type="checkbox" bind:checked={d.visible} /> Видна игрокам</label>
  </div>
  {#if d.item}
    <ItemFields bind:item={d.item} name={d.title} {link} {table} />
  {/if}
  <label><span class="lab">Кратко (для подсказки при наведении)</span><input class="f" bind:value={d.summary} maxlength="300" placeholder="Если пусто — первая фраза текста" /></label>
  <div class="pages">
    {#each d.pages as p, i (i)}
      <button class:on={i === at} class:secret={p.secret} onclick={() => (at = i)}>{p.title || `Страница ${i + 1}`}{p.secret ? ' · секрет' : ''}</button>
    {/each}
    <button class="b ghost sq" onclick={addPage} title="Новая страница"><Icon name="plus" size={14} /></button>
  </div>
  {#if page}
  <div class="row">
    <label class="grow"><span class="lab">Заголовок страницы</span><input class="f" bind:value={page.title} maxlength="80" placeholder="Можно без заголовка" /></label>
    <label class="vis" title="Секретную страницу видит только мастер: игрокам она не отправляется даже при показе записи"><input type="checkbox" bind:checked={page.secret} /> Секрет мастера</label>
    <button class="b ghost sq" onclick={() => movePage(-1)} disabled={at === 0} title="Раньше"><Icon name="chev" size={14} /></button>
    <button class="b ghost sq" onclick={() => movePage(1)} disabled={at === d.pages.length - 1} title="Позже"><Icon name="chevr" size={14} /></button>
    <button class="b ghost sq" onclick={dropPage} disabled={d.pages.length < 2} title="Удалить страницу"><Icon name="trash" size={14} /></button>
  </div>
  {/if}
  <div class="tools">
    <button class="b ghost sq" onclick={() => wrap('**')} title="Жирный"><b>Ж</b></button>
    <button class="b ghost sq" onclick={() => wrap('*')} title="Курсив"><i>К</i></button>
    <button class="b ghost sq" onclick={() => linePrefix('### ')} title="Заголовок">H</button>
    <button class="b ghost sq" onclick={() => linePrefix('- ')} title="Список">•</button>
    <button class="b ghost" onclick={() => wrap('[[', ']]', 'Название статьи')} title="Ссылка на статью вики">[[ссылка]]</button>
    <select class="f pick" bind:value={linkTo} onchange={insertLink} aria-label="Ссылка на персонажа или предмет">
      <option value="">Ссылка на…</option>
      {#each targets as t (t.ref)}<option value={t.ref}>{t.kind}: {t.name}</option>{/each}
    </select>
    <span class="dim small">[[Огненный шар]] — статья или запись компендиума по названию</span>
  </div>
  <div class="split">
    {#if page}<textarea class="f src" bind:this={area} bind:value={page.body} placeholder={d.item ? 'Описание и правила предмета…' : 'Текст страницы в Markdown…'}></textarea>{/if}
    <div class="prev parch">{@html preview}</div>
  </div>
  <div class="row end">
    {#if !isNew && onDelete}
      {#if sure}<button class="b ember" onclick={onDelete}><Icon name="trash" size={15} />Удалить навсегда</button>
      {:else}<button class="b ghost" onclick={() => (sure = true)}><Icon name="trash" size={15} />Удалить</button>{/if}
    {/if}
    <span class="sp"></span>
    <button class="b" onclick={onCancel}>Отмена</button>
    <button class="b primary" disabled={!d.title.trim()} onclick={() => onSave({ ...d })}><Icon name="check" size={15} />Сохранить</button>
  </div>
</div>

<style>
  .ed { display: flex; flex-direction: column; gap: 10px; height: 100%; overflow-y: auto; padding: 18px 22px; }
  .row { display: flex; gap: 12px; align-items: flex-end; }
  .row.end { align-items: center; }
  .grow { flex: 1; }
  .big { height: 40px; font: 20px var(--serif); }
  .vis { display: flex; align-items: center; gap: 6px; font: 13px var(--sans); color: var(--text); height: 34px; white-space: nowrap; }
  .tools { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; }
  .pick { width: auto; max-width: 220px; height: 30px; }
  .pages { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; border-bottom: 1px solid var(--line); padding-bottom: 4px; }
  .pages button:not(.b) { background: none; border: 0; border-bottom: 3px solid transparent; padding: 4px 10px; color: var(--muted); font: 13px var(--sans); cursor: pointer; }
  .pages button.on { color: var(--text); border-bottom-color: var(--brass); }
  .pages button.secret { font-style: italic; }
  .split { flex: 1; min-height: 120px; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .src { height: 100%; padding: 10px 12px; resize: none; font: 14px/1.55 var(--mono); }
  .prev { overflow-y: auto; padding: 16px 20px; border-radius: 3px; font: 15.5px/1.55 var(--serif); color: #2a1a0e; }
  .prev :global(a.wl) { color: #2a4a8a; border-bottom: 1px dashed #2a4a8a; }
  .prev :global(h3), .prev :global(h4) { color: var(--rubric); font-variant: small-caps; }
  .sp { flex: 1; }
</style>
