<!-- Компендиум: пакеты игровой системы (у D&D — разделы SRD). Поиск идёт
     на сервере по всем пакетам сразу (со словоформами) или по открытому.
     Игрокам открыт целиком, только для чтения; мастер копирует запись в
     «Мой мир», чтобы править. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { ArticleMeta } from '../../protocol/ArticleMeta'
  import type { CompendiumPack } from '../../protocol/CompendiumPack'
  import type { TableLink, TableState } from '../state.svelte'
  import { dragItem } from './catalog'
  import { copyText, shownMeta } from '../../i18n/wiki'
  import { locale } from '../../i18n/lang'

  let { table, link, isMaster, onArticle, onWiki, onOwn }: {
    table: TableState
    link: TableLink
    isMaster: boolean
    onArticle: (id: string, kind?: 'article' | 'item') => void
    onWiki: () => void
    /** Свои подклассы, виды, предыстории и черты (мастер). */
    onOwn?: () => void
  } = $props()

  const LIMIT = 300
  const isSystem = (pack?: string | null) => !!pack?.startsWith('system-')

  let pack = $state<CompendiumPack | null>(null)
  let query = $state('')
  let req = $state(0)

  // Поиск — на сервере (русский стеммер), с задержкой на набор.
  $effect(() => {
    const q = query.trim()
    const filter = pack ? { pack: pack.id } : {}
    if (!q) return
    const timer = setTimeout(() => {
      req = Math.max(req, table.wikiHits?.req ?? 0) + 1
      const ask = { section: null, level: null, school: null, class: null, cr: null, ...filter }
      table.wikiAsk = { req, query: q, filter: ask }
      link.send({ type: 'wikiSearch', req, query: q, filter: ask })
    }, 220)
    return () => clearTimeout(timer)
  })

  const packs = $derived(table.wikiPacks.filter((p) => p.source === 'system'))
  const searching = $derived(!!query.trim())
  const hits = $derived<ArticleMeta[]>(searching && table.wikiHits?.req === req ? table.wikiHits.hits.map((h) => h.meta).filter((m) => isSystem(m.pack)) : [])
  const entries = $derived<ArticleMeta[]>(pack ? (table.wikiCatalog ?? []).filter((a) => a.pack === pack!.id).map(shownMeta).sort((a, b) => a.title.localeCompare(b.title, locale)) : [])
  const shown = $derived(searching ? hits : entries)
  const packName = (id?: string | null) => table.wikiPacks.find((p) => p.id === id)?.label ?? ''

  function open(a: ArticleMeta) {
    onArticle(a.id, a.inventoryItem ? 'item' : 'article')
  }
</script>

<div class="search">
  {#if pack}<button class="b sm ghost" onclick={() => { pack = null; query = '' }} aria-label="Ко всем пакетам" title="Ко всем пакетам"><Icon name="back" size={14} /></button>{/if}
  <input class="f" placeholder={pack ? `Поиск: ${pack.label}` : 'Поиск по компендиуму'} bind:value={query} aria-label="Поиск в компендиуме" />
  <button class="b sm" onclick={onWiki} title="Полная вики: фильтры по кругу, школе, классу, опасности (K)">Вики</button>
</div>

<div class="scroll">
  {#if !pack && !searching}
    {#if onOwn}
      <div class="row">
        <button class="item" onclick={onOwn} title="Свои подклассы, виды, предыстории и черты">
          <span class="av"><Icon name="quill" size={15} /></span><span class="nm">Своё содержимое</span><span class="badge">{table.own.length}</span>
        </button>
      </div>
    {/if}
    {#each packs as p (p.id)}
      <div class="row">
        <button class="item" onclick={() => (pack = p)}>
          <span class="av"><Icon name="book" size={15} /></span><span class="nm">{p.label}</span><span class="badge">{p.count}</span>
        </button>
      </div>
    {:else}
      <p class="hint">Система не принесла пакетов.</p>
    {/each}
    {#if !table.wikiCatalog}<p class="empty">Загружаем…</p>{/if}
  {:else}
    {#each shown.slice(0, LIMIT) as a (a.id)}
      <div class="row">
        <button class="item" draggable={!!a.inventoryItem} ondragstart={(e) => a.inventoryItem && dragItem(e, a.id)} onclick={() => open(a)}>
          <span class="nm">{a.title}<small>{searching && !pack ? `${packName(a.pack)} · ` : ''}{a.subtitle}</small></span>
        </button>
        {#if isMaster}
          <button class="mini" onclick={() => link.send({ type: 'wikiImport', id: a.id, text: copyText(a.id) })} title="Скопировать в «Мой мир»: статью можно править, игроки её пока не видят">В мир</button>
        {/if}
      </div>
    {:else}
      <p class="empty">{searching ? (table.wikiHits?.req === req ? 'Ничего не нашлось.' : 'Ищем…') : 'Пакет пуст.'}</p>
    {/each}
    {#if shown.length > LIMIT}<p class="hint">Показаны первые {LIMIT} — уточните поиск.</p>{/if}
  {/if}
</div>

<style>
  .scroll { flex: 1; overflow: auto; padding: 6px 8px; }
  .search { display: flex; gap: 4px; padding: 6px 8px; }
  .search .f { flex: 1; min-width: 0; }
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
