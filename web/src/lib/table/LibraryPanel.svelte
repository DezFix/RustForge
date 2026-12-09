<!-- Библиотека токенов мира: поиск, перетаскивание на карту, новые заготовки. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import { TEMPLATE_MIME } from './Board.svelte'
  import type { TableLink, TableState } from './state.svelte'

  let { table, link, onPlace }: { table: TableState; link: TableLink; onPlace: (templateId: string) => void } = $props()

  let query = $state('')
  let adding = $state(false)
  let name = $state('')
  let note = $state('')
  let size = $state(1)
  let color = $state('#7a2a1f')

  const COLORS = ['#7a2a1f', '#5a1f18', '#4a2a6a', '#2c4f8a', '#1f4a55', '#2f6a3e', '#8a6a1f', '#4a4a52']

  const found = $derived.by(() => {
    const q = query.trim().toLowerCase()
    const list = [...table.templates].sort((a, b) => a.name.localeCompare(b.name, 'ru'))
    return q ? list.filter((t) => t.name.toLowerCase().includes(q) || t.note.toLowerCase().includes(q)) : list
  })

  function save(e: SubmitEvent) {
    e.preventDefault()
    if (!name.trim()) return
    link.send({ type: 'saveTemplate', id: null, template: { name, size, color, note } })
    name = ''
    note = ''
    adding = false
  }

  function dragStart(e: DragEvent, id: string) {
    e.dataTransfer?.setData(TEMPLATE_MIME, id)
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy'
  }
</script>

<div class="ph">Заготовки</div>
<div class="body">
  <div class="search">
    <Icon name="search" size={15} />
    <input bind:value={query} placeholder="поиск заготовки…" aria-label="Поиск по библиотеке" />
    <button class="add" onclick={() => (adding = !adding)} title="Новая заготовка"><Icon name={adding ? 'close' : 'plus'} size={15} /></button>
  </div>

  {#if adding}
    <form class="new" onsubmit={save}>
      <input class="f" bind:value={name} placeholder="Имя: Гоблин" maxlength="40" required />
      <input class="f" bind:value={note} placeholder="Подпись: ПО ¼ · маленький" maxlength="60" />
      <div class="row">
        <select class="f" bind:value={size} aria-label="Размер">
          <option value={1}>1×1</option><option value={2}>2×2</option><option value={3}>3×3</option><option value={4}>4×4</option>
        </select>
        {#each COLORS as c (c)}
          <button type="button" class="sw" class:on={c === color} style="background:{c}" onclick={() => (color = c)} aria-label="Цвет {c}"></button>
        {/each}
      </div>
      <button class="b cy">Сохранить заготовку</button>
    </form>
  {/if}

  <div class="items">
    {#each found as t (t.id)}
      <div class="li" draggable="true" ondragstart={(e) => dragStart(e, t.id)} role="listitem" title="Перетащите на карту">
        <span class="med sm" style="--c:{t.color};--ring:#8f2a20">{(t.name.trim()[0] ?? '?').toUpperCase()}</span>
        <div class="txt"><div>{t.name}</div><div class="dim small">{t.note || `${t.size}×${t.size}`}</div></div>
        <button class="mini" onclick={() => onPlace(t.id)} title="Поставить в центр экрана"><Icon name="plus" size={14} /></button>
        <button class="mini" onclick={() => link.send({ type: 'deleteTemplate', id: t.id })} title="Удалить заготовку"><Icon name="trash" size={14} /></button>
      </div>
    {:else}
      <p class="empty">{query ? 'Ничего не нашлось.' : 'Пусто. Добавьте заготовку кнопкой «+» или из карточки токена.'}</p>
    {/each}
  </div>
  {#if found.length}<div class="dim small hint">перетащите на карту</div>{/if}
</div>

<style>
  .body { display: flex; flex-direction: column; min-height: 0; flex: 1; padding: 0 10px 10px; }
  .search { display: flex; align-items: center; gap: 6px; height: 32px; padding: 0 8px; border-radius: 3px; background: #0006; border: 1px solid var(--seam); color: var(--muted); margin-bottom: 8px; }
  .search input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--text); font: 13px var(--sans); }
  .add, .mini { background: none; border: 0; color: var(--muted); cursor: pointer; display: grid; place-items: center; padding: 2px; }
  .add:hover, .mini:hover { color: var(--accent); }
  .new { display: flex; flex-direction: column; gap: 6px; margin-bottom: 10px; padding: 8px; border: 1px dashed var(--accent-lo); border-radius: 4px; }
  .row { display: flex; align-items: center; gap: 5px; }
  .row .f { width: 64px; height: 28px; font-size: 12px; padding: 0 6px; }
  .sw { width: 16px; height: 16px; border-radius: 50%; border: 0; cursor: pointer; box-shadow: 0 0 0 1px #000; }
  .sw.on { box-shadow: 0 0 0 1px #000, 0 0 0 3px var(--accent); }
  .items { overflow-y: auto; min-height: 0; flex: 1; }
  .li { display: flex; align-items: center; gap: 10px; padding: 6px; border-radius: 3px; cursor: grab; }
  .li:hover { background: rgba(255, 255, 255, .04); }
  .li .mini { opacity: 0; }
  .li:hover .mini { opacity: 1; }
  .txt { flex: 1; min-width: 0; }
  .txt div:first-child { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .empty { font: italic 13.5px var(--serif); color: var(--muted); text-align: center; margin: 14px 4px; }
  .hint { text-align: center; padding-top: 6px; }
</style>
