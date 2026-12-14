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
  let list = $state<Entry[]>([])
  let query = $state('')
  let kind = $state<CardKind>('Герой')
  let source = $state('')
  let busy = $state(false)
  let message = $state('')
  let current = $state('')
  let newFolder = $state(false)
  let newName = $state('')
  let selectedId = $state('')
  let filter = $state('')
  let previewUrl = $state('')
  const pathOf = (e: Entry) => [e.folder, e.name].filter(Boolean).join('/')
  const allFolders = $derived(list.filter(e => e.kind === 'Папка').sort((a,b) => pathOf(a).localeCompare(pathOf(b), 'ru')))
  const folderEntry = $derived(allFolders.find(e => pathOf(e) === current))
  const selected = $derived(list.find(e => e.id === selectedId))
  const media = (e: Entry) => ['Изображение', 'Аудио', 'Видео'].includes(e.kind)
  const categories = [['', 'Все типы'], ['Изображение', 'Изображения'], ['Аудио', 'Аудио'], ['Видео', 'Видео'], ['card', 'Персонажи']]
  const results = $derived(list.filter(e => {
    if (e.kind === 'Папка' || (filter && (filter === 'card' ? media(e) : e.kind !== filter))) return false
    const term = query.trim().toLowerCase()
    return term ? [e.name, e.tags, e.folder, e.kind].join(' ').toLowerCase().includes(term) : (e.folder ?? '') === current
  }).sort((a,b) => a.name.localeCompare(b.name, 'ru')))
  const icon = (e: Entry) => e.kind === 'Аудио' ? 'music' : media(e) ? 'image' : 'user'

  $effect(() => {
    const item = selected
    previewUrl = ''
    if (!item || !media(item)) return
    let active = true
    let url = ''
    payload(item.id).then(data => {
      if (active && data instanceof File) previewUrl = url = URL.createObjectURL(data)
    }).catch(error => { if (active) message = String(error) })
    return () => { active = false; if (url) URL.revokeObjectURL(url) }
  })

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
  function go(path: string) {
    current = path
    selectedId = ''
    query = ''
  }
  async function addFolder(e: SubmitEvent) {
    e.preventDefault()
    const name = newName.trim()
    if (!name) return
    await run(async () => {
      const path = await createFolder(name, current)
      go(path)
      newFolder = false
      newName = ''
      await reload()
    })
  }
  async function remove(e: Entry) {
    if (!confirm(e.kind === 'Папка' ? `Удалить папку «${e.name}»? Содержимое останется в родительской папке.` : `Удалить «${e.name}»?`)) return
    await (e.kind === 'Папка' ? deleteFolder(e) : deleteEntry(e))
    if (e.kind === 'Папка') go(e.folder ?? '')
    else selectedId = ''
    await reload()
  }
  async function move(e: Entry, folder: string) {
    await moveEntry(e, folder)
    await reload()
    go(folder)
    if (e.kind !== 'Папка') selectedId = e.id
  }
  function drop(ev: DragEvent, folder: string) {
    ev.preventDefault()
    ev.stopPropagation()
    const data = ev.dataTransfer
    if (!data) return
    if (data.files.length) {
      const files = [...data.files]
      go(folder)
      void run(() => importFiles(files))
    } else {
      const entry = list.find(e => e.id === data.getData('text/x-library'))
      if (entry) void run(() => move(entry, folder))
    }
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
    await saveCard(kind, token, sheet, url, link, details, current)
    await reload()
    message = 'Карточка сохранена.'
  }
  async function show(entry: Entry) {
    const data = await payload(entry.id)
    if (!(data instanceof File)) throw new Error('Это не картинка.')
    const img = await master.upload(data)
    if (!img) throw new Error('Не удалось загрузить картинку в мир.')
    link.send({ type: 'showImage', asset: img.asset })
    if (inline) message = 'Изображение показано игрокам.'
    else close()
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
  <fieldset disabled={busy}>
    <div class="tools">
      <input class="f search" type="search" aria-label="Поиск по всей медиатеке" placeholder="Найти по имени или тегу" bind:value={query} oninput={() => (selectedId = '')} />
      <select class="f type" aria-label="Тип файла" bind:value={filter} onchange={() => (selectedId = '')}>
        {#each categories as [value, label]}<option {value}>{label}</option>{/each}
      </select>
      <button class="b sm" onclick={() => (newFolder = !newFolder)}><Icon name="folder" size={15} />Новая папка</button>
      <label class="b sm primary upload"><Icon name="upload" size={15} />Загрузить
        <input type="file" multiple accept=".png,.jpg,.jpeg,.webp,.gif,.mp3,.wav,.ogg,.oga,.m4a,.mp4,.webm,.ogv" onchange={chooseFiles} />
      </label>
    </div>
    {#if newFolder}
      <form class="tools" onsubmit={addFolder}>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="f search" bind:value={newName} maxlength="60" aria-label="Название папки" placeholder="Название папки" autofocus />
        <button class="b sm primary" disabled={!newName.trim()}>Создать</button>
        <button type="button" class="b sm" onclick={() => (newFolder = false)}>Отмена</button>
      </form>
    {/if}
    <div class="workspace" class:inspecting={selected}>
      <nav aria-label="Папки медиатеки">
        <button class:active={!current} onclick={() => go('')} ondragover={e => e.preventDefault()} ondrop={e => drop(e, '')}><Icon name="folder" size={15} />Медиатека</button>
        {#each allFolders as f (f.id)}
          {@const path = pathOf(f)}
          <button class:active={current === path} style:padding-left={Math.min(5, path.split('/').length) * 10 + 8 + 'px'} title={path}
            draggable="true" ondragstart={e => start(e, f)} ondragover={e => e.preventDefault()} ondrop={e => drop(e, path)} onclick={() => go(path)}>
            <Icon name="folder" size={14} /><span>{f.name}</span>
          </button>
        {/each}
      </nav>
      <section class="browser" aria-label="Файлы папки" ondragover={e => e.preventDefault()} ondrop={e => drop(e, current)}>
        <div class="location"><strong>{query.trim() ? 'Результаты поиска' : current || 'Все файлы в корне'}</strong>
          {#if folderEntry && !query.trim()}<button class="b sm ghost" aria-label="Удалить папку" title="Удалить папку" onclick={() => folderEntry && run(() => remove(folderEntry!))}><Icon name="trash" size={14} /></button>{/if}
        </div>
        <div class="grid">
          {#each results as e (e.id)}
            <button class="tile" class:active={selectedId === e.id} aria-pressed={selectedId === e.id} draggable="true" ondragstart={ev => start(ev, e)} onclick={() => (selectedId = e.id)}>
              <span class="thumb">{#if e.thumb}<img src={e.thumb} alt="" />{:else}<Icon name={icon(e)} size={32} />{/if}</span>
              <strong>{e.name}</strong><small>{query.trim() && e.folder ? e.folder : e.kind}</small>
            </button>
          {:else}
            <p class="empty">{query.trim() || filter ? 'Подходящих файлов нет.' : 'Перетащите файлы сюда или нажмите «Загрузить».'}</p>
          {/each}
        </div>
      </section>
      {#if selected}
        {@const item = selected}
        <aside aria-label="Выбранный файл">
          <header><h3>{item.name}</h3><button class="b sm ghost" aria-label="Закрыть просмотр" onclick={() => (selectedId = '')}><Icon name="close" size={14} /></button></header>
          {#if item.kind === 'Аудио' && previewUrl}<audio src={previewUrl} controls></audio>
          {:else if item.kind === 'Видео' && previewUrl}<video src={previewUrl} controls><track kind="captions" /></video>
          {:else if item.thumb}<img class="art" src={previewUrl || item.thumb} alt={item.name} />{/if}
          {#if item.details}<p>{item.details}</p>{/if}
          {#if table.scene}
            <div class="actions">
              {#if item.kind === 'Изображение'}<button class="b sm primary" onclick={() => run(() => show(item))}>Показать всем</button>{/if}
              {#if !inline && item.kind !== 'Аудио' && item.kind !== 'Видео'}
                <button class="b sm" disabled={table.scene?.mapKind === 'world'} onclick={() => run(() => place(item))}>На сцену</button>
                {#if item.kind === 'Изображение'}<button class="b sm" onclick={() => run(() => place(item, true))}>Фон сцены</button>{/if}
              {/if}
            </div>
          {/if}
          <label>Папка<select class="f" aria-label="Папка" value={item.folder ?? ''} onchange={ev => { const dest = ev.currentTarget.value; void run(() => move(item, dest)) }}>
            <option value="">Медиатека</option>{#each allFolders as f (f.id)}<option value={pathOf(f)}>{pathOf(f)}</option>{/each}
          </select></label>
          <label>Теги<input class="f" value={item.tags} onchange={ev => { const tags = ev.currentTarget.value.trim(); void run(async () => { await setTags(item, tags); await reload() }) }} /></label>
          <button class="b sm ghost remove" onclick={() => run(() => remove(item))}><Icon name="trash" size={14} />Удалить файл</button>
        </aside>
      {/if}
    </div>
    {#if !inline}
      <details><summary>Сохранить персонажа в медиатеку</summary>
        <div class="tools">
          <select class="f" aria-label="Источник карточки" bind:value={source}>
            <option value="">Выберите героя или токен</option>
            <optgroup label="Герои">{#each table.characters.filter(h => h.sheet && !h.draft) as h (h.id)}<option value={'h:' + h.id}>{h.sheet.name}</option>{/each}</optgroup>
            <optgroup label="Токены">{#each table.tokens.filter(t => !t.character || !table.character(t.character)?.draft) as t (t.id)}<option value={'t:' + t.id}>{t.name}</option>{/each}</optgroup>
          </select>
          <select class="f" aria-label="Тип карточки" bind:value={kind}><option>Герой</option><option>NPC</option><option>Злодей</option></select>
          <button class="b sm" disabled={!source} onclick={() => run(capture)}>Сохранить</button>
        </div>
      </details>
    {/if}
    {#if table.shownImage}<button class="b sm" onclick={() => link.send({ type: 'showImage', asset: null })}>Завершить показ игрокам</button>{/if}
  </fieldset>
  {#if busy || message}<p role="status">{busy ? 'Обработка…' : message}</p>{/if}
{/snippet}

{#if inline}
  <div>{@render content()}</div>
{:else}
  <dialog bind:this={dialog} onclose={close} aria-label="Медиатека">
    <header><h2>Медиатека</h2><button class="b sm" onclick={close}>Закрыть</button></header>
    {@render content()}
  </dialog>
{/if}

<style>
  dialog { width: min(1140px, 94vw); max-height: 90vh; margin: auto; overflow: auto; padding: 16px; background: var(--panel-solid); color: var(--text); border: 1px solid var(--line-hi); border-radius: 6px; }
  dialog::backdrop { background: #000a; }
  header, .tools, .location, .actions { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  header, .location { justify-content: space-between; }
  header { margin-bottom: 10px; }
  h2, h3, p { margin: 0; }
  h2 { font: 600 22px var(--serif); }
  h3 { font-size: 15px; overflow-wrap: anywhere; }
  fieldset { min-width: 0; padding: 0; border: 0; display: grid; gap: 12px; }
  .tools .f { width: auto; max-width: 100%; }
  .tools .search { flex: 1; min-width: 160px; }
  .upload { position: relative; overflow: hidden; }
  .upload input { position: absolute; inset: 0; width: 100%; opacity: 0; cursor: pointer; }
  .upload:focus-within { outline: 2px solid currentColor; }
  .workspace { display: grid; grid-template-columns: minmax(116px, 17%) minmax(0, 1fr); border: 1px solid var(--line); border-radius: 5px; min-height: 280px; overflow: hidden; }
  .workspace.inspecting { grid-template-columns: minmax(116px, 17%) minmax(0, 1fr) minmax(200px, 26%); }
  nav, aside, .browser { padding: 10px; min-width: 0; max-height: 55vh; overflow: auto; }
  nav, aside { background: #0003; }
  nav { border-right: 1px solid var(--line); }
  nav button { display: flex; align-items: center; gap: 6px; width: 100%; text-align: left; color: var(--muted); cursor: pointer; background: transparent; border: 0; border-radius: 4px; padding: 7px; }
  nav span, .tile strong, .tile small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  nav button:hover, nav .active { background: #ffffff10; color: var(--brass-hi); }
  .location { margin-bottom: 10px; color: var(--muted); min-height: 26px; overflow-wrap: anywhere; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill,minmax(min(118px,100%),1fr)); gap: 8px; }
  .tile { min-width: 0; padding: 5px; display: grid; gap: 3px; background: var(--panel-2); color: var(--text); border: 1px solid var(--line); border-radius: 5px; cursor: pointer; text-align: left; }
  .tile:hover, .tile.active { border-color: var(--brass); }
  .thumb { display: grid; place-items: center; height: 80px; background: #0004; color: var(--brass); }
  .thumb img, .art { width: 100%; height: 100%; object-fit: contain; }
  .thumb img { max-height: 80px; }
  small, .empty, label, aside p { color: var(--muted); }
  .empty { grid-column: 1/-1; padding: 30px 5px; text-align: center; }
  aside { display: flex; flex-direction: column; gap: 10px; border-left: 1px solid var(--line); }
  aside header { flex-wrap: nowrap; margin: 0; }
  aside label { display: grid; gap: 3px; font-size: 12px; }
  .art, video, audio { width: 100%; max-height: 230px; height: auto; }
  .remove { align-self: start; }
  summary { cursor: pointer; color: var(--muted); }
  details .tools { margin-top: 8px; }
  @media(max-width: 760px) {
    .workspace, .workspace.inspecting { grid-template-columns: 116px minmax(0,1fr); }
    aside { grid-column: 1/-1; border-left: 0; border-top: 1px solid var(--line); }
    .browser, nav { max-height: 38vh; }
  }
</style>
