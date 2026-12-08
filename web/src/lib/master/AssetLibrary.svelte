<script lang="ts">
  import { onMount } from 'svelte'
  import { entries, folders, keepFolder, folderPicker, payload, restoreCard, saveCard, saveImage, setTags, supported, walk, type CardKind, type Entry, type Folder } from './assetLibrary'
  import { newId, type TableLink, type TableState } from '../table/state.svelte'
  import { tokenDraft } from '../table/actions'
  import type { MasterCtl } from '../table/TableScreen.svelte'
  import type { TokenDraft } from '../protocol/TokenDraft'
  import { wikiArtUrl } from '../wiki/art'

  // `inline` — вкладка «Медиатека» на главной: без окна, без карточек героев и без «на сцену».
  let { table, link, master, center, close, inline = false }: {
    table: TableState; link: TableLink; master: MasterCtl; close: () => void
    center: () => { at: { x: number; y: number }; cell: { col: number; row: number } } | undefined
    inline?: boolean
  } = $props()
  let dialog = $state<HTMLDialogElement>()
  let folderInput: HTMLInputElement
  let list = $state<Entry[]>([])
  let sources = $state<Folder[]>([])
  let query = $state('')
  let kind = $state<CardKind>('Герой')
  let source = $state('')
  let busy = $state(false)
  let message = $state('')
  const found = $derived(list.filter(e => [e.name, e.tags, e.kind, e.path].join(' ').toLowerCase().includes(query.trim().toLowerCase())).sort((a,b) => a.name.localeCompare(b.name, 'ru')))
  async function reload() { list = await entries(); sources = await folders() }
  onMount(() => { if (!inline) dialog?.showModal(); void run(reload) })
  async function run(fn: () => Promise<void>) {
    if (busy) return
    busy = true
    message = ''
    try { await fn() } catch (e) {
      if (!(e instanceof DOMException && e.name === 'AbortError')) message = String(e)
    } finally { busy = false }
  }
  async function importFiles(files: AsyncIterable<{file: File; path: string}> | Iterable<{file: File; path: string}>, id: string) {
    let count = 0
    const failed: string[] = []
    try {
      for await (const {file, path} of files) {
        if (!supported(file.name)) continue
        try { await saveImage(file, path, id); count++ }
        catch { failed.push(file.name) }
      }
    } finally { await reload() }
    message = `Добавлено или обновлено: ${count}.` + (failed.length ? ' Не удалось импортировать: ' + failed.join(', ') : '')
  }
  function chooseFiles(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const files = [...(input.files ?? [])].map(file => ({ file, path: file.webkitRelativePath }))
    input.value = ''
    void run(() => importFiles(files, input.webkitdirectory ? 'folder' : ''))
  }
  async function scan(folder: Folder) {
    if (await folder.handle.requestPermission() !== 'granted') throw new Error('Нужен доступ к выбранной папке.')
    await importFiles(walk(folder.handle), folder.id)
  }
  async function connect() {
    if (!folderPicker) { folderInput.click(); return }
    let handle
    try { handle = await folderPicker.call(window) } catch (e) {
      if (e instanceof DOMException && ['NotSupportedError', 'SecurityError'].includes(e.name)) {
        folderInput.click()
        return
      }
      throw e
    }
    for (const folder of sources) {
      if (await handle.isSameEntry(folder.handle)) { await scan(folder); return }
    }
    const folder = { id: newId(), handle }
    await keepFolder(folder)
    await scan(folder)
  }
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
  <input hidden type="file" webkitdirectory bind:this={folderInput} onchange={chooseFiles} />
  <fieldset disabled={busy}>
    <div class="inputs">
      <label class="file b">Импорт изображений<input type="file" multiple accept=".png,.jpg,.jpeg,.webp,.gif" onchange={chooseFiles} /></label>
      <button class="b" onclick={() => run(connect)}>Подключить папку</button>
      {#each sources as folder (folder.id)}<button class="b" onclick={() => run(() => scan(folder))}>Обновить · {folder.handle.name}</button>{/each}
    </div>
    {#if !inline}<div class="inputs">
      <select class="f" aria-label="Источник карточки" bind:value={source}>
        <option value="">Выберите персонажа</option>
        <optgroup label="Готовые герои">{#each table.characters.filter(h => !h.draft) as h (h.id)}<option value={'h:' + h.id}>{h.sheet.name}</option>{/each}</optgroup>
        <optgroup label="Токены сцены">{#each table.tokens.filter(t => !t.character || !table.character(t.character)?.draft) as t (t.id)}<option value={'t:' + t.id}>{t.name}</option>{/each}</optgroup>
      </select>
      <select class="f" aria-label="Тип карточки" bind:value={kind}><option>Герой</option><option>NPC</option><option>Злодей</option></select>
      <button class="b" disabled={!source} onclick={() => run(capture)}>Сохранить карточку</button>
    </div>{/if}
    <input class="f search" type="search" aria-label="Поиск в библиотеке мастера" placeholder="Название, тег или папка" bind:value={query} />
    <div class="cards">
      {#each found as e (e.id)}
        <article>
          {#if e.thumb}<img src={e.thumb} alt="" />{:else}<div class="letter">{e.name[0]}</div>{/if}
          <div><strong>{e.name}</strong><small>{e.path || e.kind}</small>
            {#if e.details}<small>{e.details}</small>{/if}
            <input class="f" value={e.tags} aria-label={'Теги ' + e.name} placeholder="Теги через запятую" onchange={(ev) => { const tags = ev.currentTarget.value.trim(); void run(async () => { await setTags(e, tags); await reload() }) }} />
          </div>
          {#if !inline}<div class="actions">
            <button class="b" disabled={table.scene?.mapKind === 'world'} onclick={() => run(() => place(e))}>{e.kind === 'Изображение' ? 'Объект на сцену' : 'Копию на сцену'}</button>
            {#if e.kind === 'Изображение'}<button class="b" onclick={() => run(() => place(e, true))}>Фон сцены</button>{/if}
          </div>{/if}
        </article>
      {:else}<p>{query ? 'Совпадений нет.' : 'В библиотеке пока нет изображений и карточек.'}</p>{/each}
    </div>
  </fieldset>
  {#if busy || message}<p role="status">{busy ? 'Обработка…' : message}</p>{/if}
{/snippet}

{#if inline}
  <div class="inline" aria-label="Медиатека">{@render content()}</div>
{:else}
  <dialog bind:this={dialog} onclose={close} aria-label="Библиотека мастера">
    <header><h2>Библиотека мастера</h2><button class="b" onclick={close}>Закрыть</button></header>
    {@render content()}
  </dialog>
{/if}

<style>
  dialog { margin: auto; width: min(760px, 94vw); max-height: 85vh; overflow: auto; padding: 20px; background: var(--panel, #1f1e1d); color: var(--text); border: 1px solid var(--seam2); border-radius: 6px; }
  dialog::backdrop { background: #000a; }
  .inline { padding: 0; }
  header,.inputs,.actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  header { justify-content: space-between; margin-bottom: 14px; }
  h2 { font: 600 15px var(--sans); color: var(--text); }
  strong { color: var(--text); font-weight: 600; }
  .letter { font-family: var(--serif); color: var(--brass); }
  fieldset { min-width: 0; padding: 0; border: 0; display: grid; gap: 12px; }
  .file { position: relative; overflow: hidden; }
  .file input { position: absolute; inset: 0; width: 100%; opacity: 0; cursor: pointer; }
  .file:focus-within { outline: 2px solid currentColor; }
  .inputs .f { max-width: 100%; width: auto; }
  .search { width: 100%; }
  .cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(270px, 100%), 1fr)); gap: 8px; }
  article { padding: 8px; border: 1px solid var(--line); border-radius: 6px; background: #0003; display: grid; grid-template-columns: 64px minmax(0,1fr); align-items: center; gap: 8px; }
  img,.letter { width: 64px; height: 64px; object-fit: contain; background: #0006; border-radius: 4px; }
  .letter { display: grid; place-items: center; font-size: 30px; }
  strong,small { display: block; overflow-wrap: anywhere; }
  small,p { color: var(--muted); margin: 4px 0; }
  article input { width: 100%; }
  .actions { grid-column: 1/-1; }
</style>
