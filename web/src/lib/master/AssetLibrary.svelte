<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import {
    createFolder, deleteEntry, deleteFolder, entries, moveEntry, payload,
    restoreCard, saveCard, saveImage, setTags, supported, type CardKind, type Entry,
  } from './assetLibrary'
  import { newId, type TableLink, type TableState } from '../table/state.svelte'
  import { tokenDraft } from '../table/actions'
  import type { MasterCtl } from '../table/TableScreen.svelte'
  import type { TokenDraft } from '../protocol/TokenDraft'
  import { wikiArtUrl } from '../wiki/art'

  let { table, link, master, center, close, inline = false }: {
    table: TableState; link: TableLink; master: MasterCtl; close: () => void
    center: () => { at: { x: number; y: number }; cell: { col: number; row: number } } | undefined
    inline?: boolean
  } = $props()

  let dialog = $state<HTMLDialogElement>()
  let fileInput: HTMLInputElement
  let list = $state<Entry[]>([])
  let query = $state('')
  let kind = $state<CardKind>('Герой')
  let source = $state('')
  let busy = $state(false)
  let message = $state('')
  let current = $state('')
  let newFolder = $state(false)
  let newName = $state('')
  let viewing = $state<{ entry: Entry; url: string } | null>(null)

  const folders = $derived(list.filter((e) => e.kind === 'Папка' && (e.folder ?? '') === current).sort((a, b) => a.name.localeCompare(b.name, 'ru')))
  const files = $derived(list.filter((e) => e.kind !== 'Папка' && (e.folder ?? '') === current).sort((a, b) => a.name.localeCompare(b.name, 'ru')))
  const found = $derived(query.trim()
    ? list.filter((e) => e.kind !== 'Папка' && [e.name, e.tags, e.kind, e.path].join(' ').toLowerCase().includes(query.trim().toLowerCase())).sort((a, b) => a.name.localeCompare(b.name, 'ru'))
    : files)
  const crumbs = $derived(current ? current.split('/') : [])
  const icon = (e: Entry) => e.kind === 'Аудио' ? 'music' : e.kind === 'Видео' ? 'image' : e.kind === 'Папка' ? 'book' : e.kind === 'Изображение' ? 'image' : 'user'

  async function reload() { list = await entries() }
  onMount(() => { if (!inline) dialog?.showModal(); void run(reload) })
  async function run(fn: () => Promise<void>) {
    if (busy) return
    busy = true
    message = ''
    try { await fn() } catch (e) {
      if (!(e instanceof DOMException && e.name === 'AbortError')) message = String(e)
    } finally { busy = false }
  }
  async function importFiles(files: Iterable<File>) {
    let count = 0
    const failed: string[] = []
    try {
      for (const file of files) {
        if (!supported(file.name)) continue
        try { await saveImage(file, file.name, '', current); count++ }
        catch { failed.push(file.name) }
      }
    } finally { await reload() }
    message = `Добавлено или обновлено: ${count}.` + (failed.length ? ' Не удалось импортировать: ' + failed.join(', ') : '')
  }
  function chooseFiles(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const files = [...(input.files ?? [])]
    input.value = ''
    void run(() => importFiles(files))
  }
  function openFolder(e: Entry) { current = e.folder ? `${e.folder}/${e.name}` : e.name; query = '' }
  function up() { current = current.split('/').slice(0, -1).join('/'); query = '' }
  function go(path: string) { current = path; query = '' }
  async function addFolder(e: SubmitEvent) {
    e.preventDefault()
    const name = newName.trim()
    if (!name) return
    await createFolder(name, current)
    newFolder = false
    newName = ''
    await reload()
  }
  async function remove(e: Entry) {
    if (!confirm(`Удалить «${e.name}»?`)) return
    await (e.kind === 'Папка' ? deleteFolder(e) : deleteEntry(e))
    await reload()
  }
  async function view(e: Entry) {
    const data = await payload(e.id)
    if (!(data instanceof File)) return
    const url = URL.createObjectURL(data)
    viewing = { entry: e, url }
  }
  function closeViewer() {
    if (viewing) URL.revokeObjectURL(viewing.url)
    viewing = null
  }
  async function drop(ev: DragEvent, folder: string) {
    ev.preventDefault()
    const id = ev.dataTransfer?.getData('text/x-library')
    const entry = id ? list.find((e) => e.id === id) : undefined
    if (!entry) return
    await moveEntry(entry, folder)
    await reload()
  }
  function start(ev: DragEvent, e: Entry) { ev.dataTransfer?.setData('text/x-library', e.id) }
  async function capture() {
    const t = source.startsWith('t:') ? table.tokens.find(t => t.id === source.slice(2)) : undefined
    const hero = table.characters.find(h => h.id === (t?.character ?? (source.startsWith('h:') ? source.slice(2) : '')))
    if ((!t && !hero) || hero?.draft) throw new Error('Выберите готового персонажа или токен сцены.')
    const sheet = hero && $state.snapshot(hero.sheet)
    const token: TokenDraft = t ? $state.snapshot(tokenDraft(t)) : { name: sheet!.name, color: sheet!.color, col: 0, row: 0, size: 1, hidden: false, resources: {}, bars: [], conditions: [], stat: null, owner: null, character: null }
    token.owner = null
    token.character = null
    const portrait = sheet?.portrait
    const asset = token.image ?? (token.stat ? table.monsterArt[token.stat] : undefined)
    const url = portrait?.kind === 'gallery' ? `/portraits/${portrait.id}.webp` : portrait?.kind === 'upload' ? await link.mediaUrl(portrait.asset) : asset ? await link.mediaUrl(asset) : token.stat ? wikiArtUrl('monster/' + token.stat) : undefined
    const details = hero && `${hero.derived.line} · КЗ ${hero.derived.ac} · Хиты ${hero.derived.hp}/${hero.derived.hpMax}`
    await saveCard(kind, token, sheet, url, link, details)
    await reload()
    message = 'Карточка сохранена.'
  }
  async function show(entry: Entry) {
    const data = await payload(entry.id)
    if (!(data instanceof File)) throw new Error('Это не картинка.')
    const img = await master.upload(data)
    if (!img) throw new Error('Не удалось загрузить картинку в мир.')
    link.send({ type: 'showImage', asset: img.asset })
  }

  async function place(entry: Entry, map = false) {
    const scene = table.scene
    if (!scene) return
    const point = center()
    if (!map && !point) throw new Error('Откройте тактическую сцену.')
    const data = await payload(entry.id)
    if (data instanceof File) {
      const img = await master.upload(data, map ? scene.id : undefined)
      if (!img) throw new Error('Не удалось загрузить картинку в мир.')
      if (!map && point && table.scene?.id === scene.id) {
        const k = Math.min(1, scene.grid.size * 2 / Math.max(img.width, img.height))
        const w = Math.max(4, Math.round(img.width * k)), h = Math.max(4, Math.round(img.height * k))
        master.actions.createObject({asset: img.asset, x: Math.round(point.at.x - w/2), y: Math.round(point.at.y - h/2), w, h})
      }
    } else if (point) {
      const {token, sheet} = await restoreCard(data, link)
      if (table.scene?.id !== scene.id) throw new Error('Сцена изменилась. Выберите место ещё раз.')
      Object.assign(token, point.cell)
      if (sheet) link.send({type: 'placeLibraryHero', sceneId: scene.id, id: newId(), sheet, token})
      else master.actions.createToken(token)
    }
    close()
  }
</script>

{#snippet content()}
  <input hidden type="file" multiple accept=".png,.jpg,.jpeg,.webp,.gif,.mp3,.wav,.ogg,.m4a,.mp4,.webm,.ogv" bind:this={fileInput} onchange={chooseFiles} />
  <fieldset disabled={busy}>
    <div class="toolbar">
      <button class="b sm" onclick={up} disabled={!current} title="На уровень выше"><Icon name="back" size={14} />Назад</button>
      <nav class="crumbs" aria-label="Путь">
        <button onclick={() => go('')} ondragover={(e) => e.preventDefault()} ondrop={(e) => drop(e, '')}>Медиатека</button>
        {#each crumbs as c, i (i)}
          <span>/</span><button onclick={() => go(crumbs.slice(0, i + 1).join('/'))} ondragover={(e) => e.preventDefault()} ondrop={(e) => drop(e, crumbs.slice(0, i + 1).join('/'))}>{c}</button>
        {/each}
      </nav>
      <span class="sp"></span>
      {#if table.shownImage}<button class="b sm" onclick={() => link.send({ type: 'showImage', asset: null })}>Скрыть показ</button>{/if}
      <button class="b sm" onclick={() => (newFolder = !newFolder)}><Icon name="plus" size={13} />Папка</button>
      <label class="file b sm">Загрузить<input type="file" multiple accept=".png,.jpg,.jpeg,.webp,.gif,.mp3,.wav,.ogg,.m4a,.mp4,.webm,.ogv" onchange={chooseFiles} /></label>
    </div>
    {#if newFolder}
      <form class="new" onsubmit={addFolder}>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="f" bind:value={newName} maxlength="60" placeholder="Название папки" autofocus />
        <button class="b sm primary" disabled={!newName.trim()}>Создать</button>
        <button type="button" class="b sm" onclick={() => (newFolder = false)}>Отмена</button>
      </form>
    {/if}
    <input class="f search" type="search" aria-label="Поиск в библиотеке мастера" placeholder="Поиск по имени, тегу или типу" bind:value={query} />
    {#if !inline}
      <div class="inputs">
        <select class="f" aria-label="Источник карточки" bind:value={source}>
          <option value="">Карточка героя…</option>
          <optgroup label="Готовые герои">{#each table.characters.filter(h => !h.draft) as h (h.id)}<option value={'h:' + h.id}>{h.sheet.name}</option>{/each}</optgroup>
          <optgroup label="Токены сцены">{#each table.tokens.filter(t => !t.character || !table.character(t.character)?.draft) as t (t.id)}<option value={'t:' + t.id}>{t.name}</option>{/each}</optgroup>
        </select>
        <select class="f" aria-label="Тип карточки" bind:value={kind}><option>Герой</option><option>NPC</option><option>Злодей</option></select>
        <button class="b" disabled={!source} onclick={() => run(capture)}>Сохранить карточку</button>
      </div>
    {/if}
    <div class="grid">
      {#each folders as f (f.id)}
        <!-- svelte-ignore a11y_no_noninteractive_element_to_interactive_role -->
        <article class="folder" role="button" tabindex="0" ondragover={(e) => e.preventDefault()} ondrop={(e) => drop(e, current ? `${current}/${f.name}` : f.name)}
          onclick={() => openFolder(f)} onkeydown={(e) => e.key === 'Enter' && openFolder(f)} draggable="true" ondragstart={(e) => start(e, f)}>
          <div class="thumb"><Icon name="book" size={40} /></div>
          <strong>{f.name}</strong>
          <span class="acts"><button class="mini" onclick={(e) => { e.stopPropagation(); void run(() => remove(f)) }} title="Удалить папку" aria-label="Удалить папку"><Icon name="trash" size={14} /></button></span>
        </article>
      {/each}
      {#each found as e (e.id)}
        <article draggable="true" ondragstart={(ev) => start(ev, e)}>
          {#if e.thumb}<button class="thumb pic" onclick={() => run(() => view(e))} title="Открыть"><img src={e.thumb} alt="" /></button>
          {:else}<button class="thumb" onclick={() => e.kind === 'Изображение' || e.kind === 'Аудио' || e.kind === 'Видео' ? run(() => view(e)) : undefined} title={e.kind}><Icon name={icon(e)} size={34} /></button>{/if}
          <strong>{e.name}</strong>
          <small>{e.path || e.kind}</small>
          {#if e.details}<small>{e.details}</small>{/if}
          <input class="f tags" value={e.tags} aria-label={'Теги ' + e.name} placeholder="Теги" onchange={(ev) => { const tags = ev.currentTarget.value.trim(); void run(async () => { await setTags(e, tags); await reload() }) }} />
          <span class="acts">
            {#if e.kind === 'Изображение'}<button class="mini" onclick={() => run(() => show(e))}>Показать всем</button>{/if}
            {#if !inline && e.kind !== 'Аудио' && e.kind !== 'Видео'}
              <button class="mini" disabled={table.scene?.mapKind === 'world'} onclick={() => run(() => place(e))}>{e.kind === 'Изображение' ? 'На сцену' : 'Копию'}</button>
              {#if e.kind === 'Изображение'}<button class="mini" onclick={() => run(() => place(e, true))}>Фон</button>{/if}
            {/if}
            <button class="mini" onclick={() => void run(() => remove(e))} title="Удалить" aria-label="Удалить"><Icon name="trash" size={14} /></button>
          </span>
        </article>
      {:else}
        <p class="empty">{query ? 'Совпадений нет.' : 'В папке пусто. Загрузите картинку, музыку или видео.'}</p>
      {/each}
    </div>
  </fieldset>
  {#if busy || message}<p role="status">{busy ? 'Обработка…' : message}</p>{/if}
{/snippet}

{#if inline}
  <div class="inline" aria-label="Медиатека">{@render content()}</div>
{:else}
  <dialog bind:this={dialog} onclose={close} aria-label="Библиотека мастера">
    <header><h2>Медиатека</h2><button class="b" onclick={close}>Закрыть</button></header>
    {@render content()}
  </dialog>
{/if}

{#if viewing}
  <div class="viewer" role="dialog" tabindex="-1" aria-label={viewing.entry.name}
    onclick={(e) => e.target === e.currentTarget && closeViewer()} onkeydown={(e) => e.key === 'Escape' && closeViewer()}>
    <div class="viewer-box">
      <header><b>{viewing.entry.name}</b><button class="b sm" onclick={closeViewer}>Закрыть</button></header>
      {#if viewing.entry.kind === 'Изображение'}
        <img src={viewing.url} alt={viewing.entry.name} />
      {:else if viewing.entry.kind === 'Аудио'}
        <audio src={viewing.url} controls autoplay></audio>
      {:else if viewing.entry.kind === 'Видео'}
        <video src={viewing.url} controls autoplay><track kind="captions" /></video>
      {/if}
    </div>
  </div>
{/if}

<style>
  dialog { margin: auto; width: min(980px, 94vw); max-height: 88vh; overflow: auto; padding: 20px; background: var(--panel, #1f1e1d); color: var(--text); border: 1px solid var(--seam2); border-radius: 6px; }
  dialog::backdrop { background: #000a; }
  .inline { padding: 0; }
  header, .toolbar, .inputs, .acts, .new { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  header { justify-content: space-between; margin-bottom: 14px; }
  h2 { font: 600 15px var(--sans); color: var(--text); }
  .sp { flex: 1; }
  fieldset { min-width: 0; padding: 0; border: 0; display: grid; gap: 12px; }
  .crumbs { display: flex; align-items: center; gap: 3px; min-width: 0; overflow: hidden; }
  .crumbs button { background: none; border: 0; color: var(--brass); cursor: pointer; font: inherit; padding: 2px 4px; }
  .crumbs button:hover { color: var(--text); }
  .crumbs span { color: var(--dim); }
  .file { position: relative; overflow: hidden; }
  .file input { position: absolute; inset: 0; width: 100%; opacity: 0; cursor: pointer; }
  .file:focus-within { outline: 2px solid currentColor; }
  .inputs .f { max-width: 100%; width: auto; }
  .new .f { flex: 1; min-width: 180px; }
  .search { width: 100%; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(148px, 1fr)); gap: 8px; }
  article { position: relative; padding: 8px; border: 1px solid var(--line); border-radius: 6px; background: #0003; display: flex; flex-direction: column; align-items: center; gap: 4px; min-width: 0; }
  article.folder { cursor: pointer; border-color: var(--brass); }
  article.folder:hover { background: #ffffff0c; }
  .thumb { width: 100%; height: 86px; display: grid; place-items: center; background: #0006; border: 0; border-radius: 4px; overflow: hidden; color: var(--brass); padding: 0; }
  .thumb.pic { cursor: pointer; }
  .thumb img { width: 100%; height: 100%; object-fit: contain; }
  strong, small { display: block; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  strong { color: var(--text); font-weight: 600; }
  small { color: var(--muted); font-size: 11.5px; }
  .tags { width: 100%; font-size: 11.5px; }
  .acts { justify-content: center; }
  .mini { background: none; border: 1px solid var(--line); border-radius: 3px; color: var(--dim); font-size: 11.5px; padding: 2px 6px; cursor: pointer; white-space: nowrap; }
  .mini:hover { color: var(--text); border-color: var(--brass); }
  .empty { color: var(--dim); text-align: center; margin: 20px 0; grid-column: 1 / -1; }
  .viewer { position: fixed; inset: 0; z-index: 100; display: grid; place-items: center; padding: 24px; background: #000c; }
  .viewer-box { display: flex; flex-direction: column; gap: 8px; max-width: min(1100px, 96vw); max-height: 92vh; padding: 12px; background: var(--panel-solid, #1f1e1d); border: 1px solid var(--line-hi); border-radius: 6px; }
  .viewer-box header { margin: 0; }
  .viewer-box img, .viewer-box video { max-width: 100%; max-height: 78vh; object-fit: contain; }
  .viewer-box audio { width: min(620px, 80vw); }
</style>
