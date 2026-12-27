<!-- Каталог боковой панели (как в Foundry): поиск, папки, перетаскивание.
     Мастер раскладывает записи по папкам, перетаскивая их на заголовок папки;
     пустая папка живёт, пока в неё что-нибудь не положат. Записи `group`
     (справочник системы) лежат в своей неподвижной папке. -->
<script lang="ts" generics="E extends CatalogEntry">
  import { both } from '../../i18n/screen'
  import type { Snippet } from 'svelte'
  import Icon from '../../ui/Icon.svelte'
  import type { CatalogEntry } from './catalog'

  let { entries, label, filing = false, onFile, onOpen, onDrag, row, tools, empty }: {
    entries: E[]
    /** Подпись поиска: «Поиск персонажа». */
    label: string
    /** Можно раскладывать по папкам (мастер). */
    filing?: boolean
    onFile?: (id: string, folder: string | null) => void
    onOpen: (e: E) => void
    /** Что уносит запись при перетаскивании (на карту, в лист, в хотбар). */
    onDrag?: (ev: DragEvent, e: E) => void
    row: Snippet<[E]>
    /** Кнопки рядом с поиском. */
    tools?: Snippet
    empty: string
  } = $props()

  const MOVE = 'application/x-rustforge-catalog'
  const LIMIT = 400

  let query = $state('')
  let made = $state<string[]>([])
  let naming = $state(false)
  let fresh = $state('')
  /** Свёрнутые папки; справочники свёрнуты сразу. */
  let shut = $state<Record<string, boolean>>({})
  let dragging = $state(false)
  let over = $state<string | null>(null)

  const norm = (s: string) => s.toLowerCase().replaceAll('ё', 'е')
  const found = $derived.by(() => {
    const q = norm(query.trim())
    return q ? entries.filter((e) => norm(`${both(e.name)} ${both(e.sub ?? '')}`).includes(q)) : entries
  })
  const folders = $derived.by(() => {
    const names = new Set(made)
    for (const e of entries) if (e.folder && !e.group) names.add(e.folder)
    return [...names].sort((a, b) => a.localeCompare(b, 'ru'))
  })
  const groups = $derived([...new Set(entries.flatMap((e) => (e.group ? [e.group] : [])))])
  const inFolder = (f: string) => found.filter((e) => !e.group && e.folder === f)
  const loose = $derived(found.filter((e) => !e.group && !e.folder))
  const inGroup = (g: string) => found.filter((e) => e.group === g)
  /** При поиске папки раскрыты, пустые — спрятаны. */
  const isOpen = (key: string, fixed: boolean) => !!query.trim() || !(shut[key] ?? fixed)

  function addFolder() {
    const name = fresh.trim().slice(0, 40)
    if (name && !folders.includes(name)) made = [...made, name]
    fresh = ''
    naming = false
  }

  function start(ev: DragEvent, e: E) {
    onDrag?.(ev, e)
    if (filing && !e.group) {
      ev.dataTransfer?.setData(MOVE, e.id)
      dragging = true
    }
    if (ev.dataTransfer) ev.dataTransfer.effectAllowed = 'copyMove'
  }

  function over_(ev: DragEvent, key: string) {
    if (!ev.dataTransfer?.types.includes(MOVE)) return
    ev.preventDefault()
    ev.dataTransfer.dropEffect = 'move'
    over = key
  }

  function drop(ev: DragEvent, folder: string | null) {
    const id = ev.dataTransfer?.getData(MOVE)
    over = null
    dragging = false
    if (!id) return
    ev.preventDefault()
    const e = entries.find((x) => x.id === id)
    if (!e || (e.folder ?? null) === folder) return
    onFile?.(id, folder)
    if (folder) made = made.filter((m) => m !== folder)
  }
</script>

{#snippet item(e: E)}
  <button class="item lnk" draggable={!!onDrag || filing} ondragstart={(ev) => start(ev, e)} ondragend={() => { dragging = false; over = null }}
    onclick={() => onOpen(e)}>
    {@render row(e)}
  </button>
{/snippet}

<div class="search">
  <input class="f" placeholder={label} aria-label={label} bind:value={query} />
  {#if filing}<button class="b sm" onclick={() => (naming = !naming)} title="Новая папка">Папка</button>{/if}
  {@render tools?.()}
</div>
{#if naming}
  <form class="search" onsubmit={(ev) => { ev.preventDefault(); addFolder() }}>
    <input class="f" placeholder="Имя папки" aria-label="Имя новой папки" maxlength="40" bind:value={fresh} />
    <button class="b sm primary">Создать</button>
  </form>
{/if}

<div class="scroll">
  {#each folders as f (f)}
    {@const list = inFolder(f)}
    {#if list.length || !query.trim()}
      <div class="folder" class:over={over === f} role="group" aria-label="Папка" data-open={isOpen(f, false)}
        ondragover={(ev) => over_(ev, f)} ondragleave={() => (over = null)} ondrop={(ev) => drop(ev, f)}>
        <button class="fold" onclick={() => (shut[f] = isOpen(f, false))}>
          <Icon name="chevr" size={12} /><Icon name="box" size={14} />{f}
        </button>
        <span class="sp"></span><span class="cnt">{list.length}</span>
      </div>
      {#if isOpen(f, false)}
        <div class="in">
          {#each list.slice(0, LIMIT) as e (e.id)}{@render item(e)}{/each}
          {#if !list.length}<p class="hint">Пусто: перетащите сюда запись.</p>{/if}
        </div>
      {/if}
    {/if}
  {/each}

  {#if filing && dragging && folders.length}
    <div class="folder root" class:over={over === ''} role="group" aria-label="Вынуть из папки"
      ondragover={(ev) => over_(ev, '')} ondragleave={() => (over = null)} ondrop={(ev) => drop(ev, null)}>
      <Icon name="close" size={14} />Вынуть из папки
    </div>
  {/if}
  {#each loose.slice(0, LIMIT) as e (e.id)}{@render item(e)}{/each}

  {#each groups as g (g)}
    {@const list = inGroup(g)}
    {#if list.length}
      <div class="folder fixed" role="group" aria-label="Папка" data-open={isOpen(g, true)}>
        <button class="fold" onclick={() => (shut[g] = isOpen(g, true))}>
          <Icon name="chevr" size={12} /><Icon name="book" size={14} />{g}
        </button>
        <span class="sp"></span><span class="cnt">{list.length}</span>
      </div>
      {#if isOpen(g, true)}
        <div class="in">
          {#each list.slice(0, LIMIT) as e (e.id)}{@render item(e)}{/each}
          {#if list.length > LIMIT}<p class="hint">Ещё {list.length - LIMIT} — уточните поиск.</p>{/if}
        </div>
      {/if}
    {/if}
  {/each}

  {#if !found.length}<p class="empty">{query.trim() ? 'Ничего не нашлось.' : empty}</p>{/if}
</div>

<style>
  .scroll { flex: 1; overflow: auto; padding: 6px 8px; }
  .search { display: flex; flex-wrap: wrap; gap: 4px; padding: 6px 8px; }
  .search .f { flex: 1 1 150px; min-width: 0; }
  .folder { margin: 8px 0 2px; padding: 0 6px 0 0; background: #ffffff0d; border-left: 3px solid var(--brass); font-weight: 600; display: flex; gap: 6px; align-items: center; }
  .folder.fixed { border-left-color: var(--dim); }
  .folder.over { background: #ff640030; outline: 1px dashed var(--brass); }
  .folder.root { padding: 5px 6px; font-weight: 400; color: var(--dim); border-left-style: dashed; }
  .fold { display: flex; align-items: center; gap: 6px; padding: 3px 6px; background: none; border: 0; color: inherit; font: inherit; cursor: pointer; text-align: left; }
  .fold :global(svg:first-child) { transition: transform .12s; }
  .folder[data-open="true"] .fold :global(svg:first-child) { transform: rotate(90deg); }
  .sp { flex: 1; }
  .cnt { font-size: 11px; color: var(--dim); font-weight: 400; }
  .in { padding-left: 12px; border-left: 1px solid #ffffff14; margin-left: 4px; }
  .item { display: flex; align-items: center; gap: 8px; padding: 4px 6px; border-radius: 4px; width: 100%; background: none; border: 0; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .item:hover { background: #ffffff10; }
  .item[draggable='true'] { cursor: grab; }
  .empty { color: var(--dim); text-align: center; margin: 20px 0; }
  .hint { color: var(--dim); font-size: 12px; margin: 4px 2px; }
</style>
