<!-- Компендиумы: пакеты системы, плагинов и мира. Поиск идёт на сервере по
     всем пакетам сразу (со словоформами) или по открытому пакету. Мастер
     загружает пакет мира из файла и переносит записи в «Мой мир». -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { ArticleMeta } from '../../protocol/ArticleMeta'
  import type { CompendiumPack } from '../../protocol/CompendiumPack'
  import type { PackFile } from '../../protocol/PackFile'
  import type { PackSource } from '../../protocol/PackSource'
  import type { TableLink, TableState } from '../state.svelte'
  import { dragItem } from './catalog'

  let { table, link, isMaster, onArticle, onWiki }: {
    table: TableState
    link: TableLink
    isMaster: boolean
    onArticle: (id: string, kind?: 'article' | 'item') => void
    onWiki: () => void
  } = $props()

  const SOURCES: { id: PackSource; name: string }[] = [
    { id: 'system', name: 'Система' },
    { id: 'plugin', name: 'Плагины' },
    { id: 'world', name: 'Мир' },
  ]
  const LIMIT = 300

  let pack = $state<CompendiumPack | null>(null)
  let query = $state('')
  let req = $state(0)
  let file = $state<HTMLInputElement>()

  // Поиск — на сервере (русский стеммер), с задержкой на набор.
  $effect(() => {
    const q = query.trim()
    const filter = pack ? { pack: pack.id } : {}
    if (!q) return
    const timer = setTimeout(() => {
      req = Math.max(req, table.wikiHits?.req ?? 0) + 1
      link.send({ type: 'wikiSearch', req, query: q, filter: { section: null, level: null, school: null, class: null, cr: null, ...filter } })
    }, 220)
    return () => clearTimeout(timer)
  })

  const searching = $derived(!!query.trim())
  const hits = $derived<ArticleMeta[]>(searching && table.wikiHits?.req === req ? table.wikiHits.hits.map((h) => h.meta) : [])
  const entries = $derived<ArticleMeta[]>(pack ? (table.wikiCatalog ?? []).filter((a) => a.pack === pack!.id) : [])
  const shown = $derived(searching ? hits : entries)
  const packName = (id?: string) => table.wikiPacks.find((p) => p.id === id)?.label ?? ''

  function open(a: ArticleMeta) {
    onArticle(a.id, a.inventoryItem ? 'item' : 'article')
  }

  async function load(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0]
    ;(e.currentTarget as HTMLInputElement).value = ''
    if (!f) return
    try {
      const data = JSON.parse(await f.text()) as PackFile
      if (!data || typeof data.id !== 'string' || !Array.isArray(data.entries)) throw new Error('format')
      link.send({ type: 'packSave', pack: data })
    } catch {
      table.flash('Это не файл пакета: нужен JSON с полями id, label и entries.')
    }
  }

  function remove(p: CompendiumPack) {
    if (!confirm(`Удалить пакет «${p.label}» из мира? Статьи, уже перенесённые в «Мой мир», останутся.`)) return
    link.send({ type: 'packDelete', id: p.id.replace(/^world-/, '') })
    pack = null
  }
</script>

<div class="search">
  {#if pack}<button class="b sm ghost" onclick={() => { pack = null; query = '' }} aria-label="Ко всем пакетам" title="Ко всем пакетам"><Icon name="back" size={14} /></button>{/if}
  <input class="f" placeholder={pack ? `Поиск: ${pack.label}` : 'Поиск по всем пакетам'} bind:value={query} aria-label="Поиск в компендиуме" />
  <button class="b sm" onclick={onWiki} title="Полная вики: фильтры по кругу, школе, классу, опасности (K)">Вики</button>
</div>

<div class="scroll">
  {#if !pack && !searching}
    {#each SOURCES as s (s.id)}
      {@const list = table.wikiPacks.filter((p) => p.source === s.id)}
      <div class="folder"><Icon name={s.id === 'system' ? 'book' : s.id === 'plugin' ? 'box' : 'map'} size={14} />{s.name}
        {#if s.id === 'world' && isMaster}
          <span class="sp"></span>
          <button class="b sm" onclick={() => file?.click()} title="Пакет — JSON-файл: id, label, source, entries">
            <Icon name="upload" size={13} />Загрузить
          </button>
        {/if}
      </div>
      {#each list as p (p.id)}
        <div class="row">
          <button class="item" onclick={() => (pack = p)}>
            <span class="av"><Icon name="book" size={15} /></span><span class="nm">{p.label}</span><span class="badge">{p.count}</span>
          </button>
          {#if isMaster && p.source === 'world'}
            <button class="mini" onclick={() => remove(p)} title="Удалить пакет" aria-label="Удалить пакет {p.label}"><Icon name="trash" size={14} /></button>
          {/if}
        </div>
      {:else}
        <p class="hint">{s.id === 'plugin' ? 'Плагинов с пакетами нет.' : s.id === 'world' ? 'Своих пакетов в мире нет.' : 'Система не принесла пакетов.'}</p>
      {/each}
    {/each}
    {#if !table.wikiCatalog}<p class="empty">Загружаем…</p>{/if}
  {:else}
    {#each shown.slice(0, LIMIT) as a (a.id)}
      <div class="row">
        <button class="item" draggable={!!a.inventoryItem} ondragstart={(e) => a.inventoryItem && dragItem(e, a.id)} onclick={() => open(a)}>
          <span class="nm">{a.title}<small>{searching && !pack ? `${packName(a.pack) || 'Мой мир'} · ` : ''}{a.subtitle}</small></span>
        </button>
        {#if isMaster && a.pack}
          <button class="mini" onclick={() => link.send({ type: 'wikiImport', id: a.id })} title="Скопировать в «Мой мир»: статью можно править, игроки её пока не видят">В мир</button>
        {/if}
      </div>
    {:else}
      <p class="empty">{searching ? (table.wikiHits?.req === req ? 'Ничего не нашлось.' : 'Ищем…') : 'Пакет пуст.'}</p>
    {/each}
    {#if shown.length > LIMIT}<p class="hint">Показаны первые {LIMIT} — уточните поиск.</p>{/if}
  {/if}
</div>
<input type="file" accept=".json,application/json" bind:this={file} onchange={load} hidden />

<style>
  .scroll { flex: 1; overflow: auto; padding: 6px 8px; }
  .search { display: flex; gap: 4px; padding: 6px 8px; }
  .search .f { flex: 1; min-width: 0; }
  .folder { margin: 8px 0 2px; padding: 3px 6px; background: #ffffff0d; border-left: 3px solid var(--brass); font-weight: 600; display: flex; gap: 6px; align-items: center; }
  .sp { flex: 1; }
  .row { display: flex; align-items: center; gap: 4px; }
  .item { display: flex; align-items: center; gap: 8px; padding: 4px 6px; border-radius: 4px; flex: 1; min-width: 0; background: none; border: 0; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .item:hover { background: #ffffff10; }
  .av { width: 28px; height: 28px; border-radius: 4px; border: 1px solid var(--line); background: #333; display: grid; place-items: center; flex: none; color: var(--brass); }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .nm small { display: block; color: var(--dim); font-size: 11.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .badge { font-size: 11px; padding: 0 6px; border-radius: 9px; background: #ffffff14; color: var(--dim); }
  .mini { background: none; border: 1px solid var(--line); border-radius: 3px; color: var(--dim); font-size: 11.5px; padding: 2px 6px; cursor: pointer; white-space: nowrap; }
  .mini:hover { color: var(--text); border-color: var(--brass); }
  .empty { color: var(--dim); text-align: center; margin: 20px 0; }
  .hint { color: var(--dim); font-size: 12px; margin: 4px 6px; }
</style>
