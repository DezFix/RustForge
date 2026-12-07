<!-- Редактор статьи «Мой мир»: Markdown с панелью и живым предпросмотром. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { WikiDraft } from '../protocol/WikiDraft'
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
  }: { initial: WikiDraft; isNew: boolean; link: TableLink; table: TableState; onSave: (d: WikiDraft) => void; onDelete?: () => void; onCancel: () => void } = $props()

  // Черновик правки — копия, отдельная от пришедшей статьи.
  // svelte-ignore state_referenced_locally
  let d = $state<WikiDraft>({ ...initial, item: initial.item ? { ...initial.item } : undefined })
  let area: HTMLTextAreaElement
  let sure = $state(false)
  const preview = $derived(renderMarkdown(d.body))

  /** Обернуть выделение разметкой. */
  function wrap(before: string, after = before, placeholder = 'текст') {
    const { selectionStart: a, selectionEnd: b, value } = area
    const sel = value.slice(a, b) || placeholder
    d.body = value.slice(0, a) + before + sel + after + value.slice(b)
    requestAnimationFrame(() => {
      area.focus()
      area.setSelectionRange(a + before.length, a + before.length + sel.length)
    })
  }
  function linePrefix(prefix: string) {
    const { selectionStart: a, value } = area
    const start = value.lastIndexOf('\n', a - 1) + 1
    d.body = value.slice(0, start) + prefix + value.slice(start)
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
  <div class="tools">
    <button class="b ghost sq" onclick={() => wrap('**')} title="Жирный"><b>Ж</b></button>
    <button class="b ghost sq" onclick={() => wrap('*')} title="Курсив"><i>К</i></button>
    <button class="b ghost sq" onclick={() => linePrefix('### ')} title="Заголовок">H</button>
    <button class="b ghost sq" onclick={() => linePrefix('- ')} title="Список">•</button>
    <button class="b ghost" onclick={() => wrap('[[', ']]', 'Название статьи')} title="Ссылка на статью вики">[[ссылка]]</button>
    <span class="dim small">Ссылки: [[Огненный шар]] или [[Огненный шар|подпись]]</span>
  </div>
  <div class="split">
    <textarea class="f src" bind:this={area} bind:value={d.body} placeholder={d.item ? 'Описание и правила предмета…' : 'Текст статьи в Markdown…'}></textarea>
    <div class="prev parch">{@html preview}</div>
  </div>
  <div class="row end">
    {#if !isNew && onDelete}
      {#if sure}<button class="b ember" onclick={onDelete}><Icon name="trash" size={15} />Удалить навсегда</button>
      {:else}<button class="b ghost" onclick={() => (sure = true)}><Icon name="trash" size={15} />Удалить</button>{/if}
    {/if}
    <span class="sp"></span>
    <button class="b" onclick={onCancel}>Отмена</button>
    <button class="b gold" disabled={!d.title.trim()} onclick={() => onSave({ ...d })}><Icon name="check" size={15} />Сохранить</button>
  </div>
</div>

<style>
  .ed { display: flex; flex-direction: column; gap: 10px; height: 100%; overflow-y: auto; padding: 18px 22px; }
  .row { display: flex; gap: 12px; align-items: flex-end; }
  .row.end { align-items: center; }
  .grow { flex: 1; }
  .big { height: 40px; font: 20px var(--serif); }
  .vis { display: flex; align-items: center; gap: 6px; font: 14px var(--serif); color: var(--text); height: 34px; white-space: nowrap; }
  .tools { display: flex; align-items: center; gap: 4px; }
  .split { flex: 1; min-height: 120px; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .src { height: 100%; padding: 10px 12px; resize: none; font: 14px/1.55 var(--mono); }
  .prev { overflow-y: auto; padding: 16px 20px; border-radius: 3px; font: 15.5px/1.55 var(--serif); color: #2a1a0e; }
  .prev :global(a.wl) { color: #2a4a8a; border-bottom: 1px dashed #2a4a8a; }
  .prev :global(h3), .prev :global(h4) { color: var(--rubric); font-variant: small-caps; }
  .sp { flex: 1; }
</style>
