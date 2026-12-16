<!-- Медиатека мира: папки, миниатюры и просмотр. Обычное окно стола (только у мастера).
     В режиме выбора (`pick`) открывается вместо проводника: выбрать карту, картинку или звук. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { MediaFile } from '../../protocol/MediaFile'
  import type { TableLink, TableState } from '../state.svelte'
  import type { MasterCtl } from '../TableScreen.svelte'
  import { onMount } from 'svelte'
  import { migrateOldLibrary } from './migrate'
  import { storageInfo, storageMove, storageOpen, type StorageInfo } from '../../master/worlds'
  import { IMAGE_EXT, MEDIA_MIME, type MediaPick, SOUND_EXT, UVTT_EXT, VIDEO_EXT, extOf, label, sizeText, uploadFile, videoStill } from './media'

  let { table, link, master, pick, onClose, onBackground, onPlace, onShow, onPlaylist, onMapSound, onPreview, previewing }: {
    table: TableState; link: TableLink; master: MasterCtl
    pick?: MediaPick
    onClose: () => void
    onBackground?: (f: MediaFile) => void
    onPlace?: (f: MediaFile) => void
    onShow?: (f: MediaFile) => void
    onPlaylist?: (f: MediaFile) => void
    onMapSound?: (f: MediaFile) => void
    onPreview?: (f?: MediaFile) => void
    previewing?: string
  } = $props()

  /** Открытая папка: `null` — вся медиатека, пусто — «Без папки». */
  let current = $state<string | null>(null)
  let query = $state('')
  let filter = $state<'' | 'image' | 'sound'>('')
  let selected = $state('')
  let busy = $state(false)
  let message = $state('')
  let newFolder = $state<string | null>(null)
  let confirm = $state('')
  let fileInput = $state<HTMLInputElement>()
  let urls = $state<Record<string, string>>({})
  /** Место хранения (только в приложении мастера; в отладке команды нет). */
  let storage = $state<StorageInfo | null>(null)
  onMount(() => { storageInfo().then((s) => (storage = s)).catch(() => (storage = null)) })
  async function moveStorage() {
    try {
      const text = await storageMove()
      if (text) {
        message = text
        storage = await storageInfo()
      }
    } catch (e) {
      message = String(e)
    }
  }

  const lib = $derived(table.media ?? { folders: [], files: [] })
  const kind = $derived(pick?.accept ?? filter)
  const term = $derived(query.trim().toLowerCase())
  const results = $derived(lib.files.filter((f) => {
    if (kind && f.kind !== kind && !(kind === 'image' && f.kind === 'video' && (!pick || pick.video))) return false
    if (term) return [f.name, f.tags, f.folder].join(' ').toLowerCase().includes(term)
    return current === null || f.folder === current
  }))
  const file = $derived(lib.files.find((f) => f.asset === selected))
  const unfiled = $derived(lib.files.filter((f) => !f.folder && (!kind || f.kind === kind)).length)
  const accept = $derived(
    (pick?.accept === 'sound' ? SOUND_EXT : pick ? [...IMAGE_EXT, ...(pick.video ? VIDEO_EXT : []), ...(pick.uvttScene ? UVTT_EXT : [])] : [...IMAGE_EXT, ...VIDEO_EXT, ...SOUND_EXT])
      .map((e) => '.' + e).join(','),
  )
  /** Подходит ли файл; видео — когда для него снят кадр. */
  const fits = (f: MediaFile) => (f.kind === 'video' ? (!pick || !!pick.video) && !!f.still : !pick || f.kind === pick.accept)
  const depth = (path: string) => path.split('/').length - 1
  const leaf = (path: string) => path.split('/').pop() ?? path

  // Миниатюры: картинки мира читаются по мере показа.
  $effect(() => {
    for (const f of results) {
      const picture = f.kind === 'video' ? f.still : f.kind === 'image' ? f.asset : undefined
      if (!picture && f.kind === 'video') void snap(f)
      if (!picture || urls[f.asset] !== undefined) continue
      urls[f.asset] = ''
      link.mediaUrl(picture).then((u) => (urls[f.asset] = u)).catch(() => {})
    }
  })

  /** Видео положили в папку руками: кадр для него снимает это окно. */
  const snapped = new Set<string>()
  async function snap(f: MediaFile) {
    if (snapped.has(f.asset)) return
    snapped.add(f.asset)
    try {
      const still = await link.uploadImage?.(await videoStill(await link.mediaUrl(f.asset)), 'jpg')
      if (still) link.send({ type: 'media', action: { kind: 'still', asset: f.asset, still } })
    } catch (e) {
      message = `«${f.name}»: ${e instanceof Error ? e.message : String(e)}`
    }
  }

  // Старая медиатека из браузера мастера переезжает в мир при первом открытии.
  onMount(() => {
    if (pick) return
    void run(async () => {
      const n = await migrateOldLibrary(table, link, master)
      if (n) message = `Старая медиатека перенесена в мир: файлов — ${n}.`
    })
  })

  async function run(fn: () => Promise<void>) {
    if (busy) return
    busy = true
    message = ''
    try {
      await fn()
    } catch (e) {
      message = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }

  function go(path: string | null) {
    current = path
    query = ''
    confirm = ''
  }

  async function upload(files: File[]) {
    let last: string | null = null
    for (const f of files) {
      if (pick?.uvttScene && UVTT_EXT.includes(extOf(f.name))) {
        await master.upload(f, pick.uvttScene)
        onClose()
        return
      }
      last = await uploadFile(table, link, master, f, current ?? '')
    }
    if (last) {
      selected = last
      message = files.length > 1 ? `Загружено файлов: ${files.length}.` : ''
    }
  }

  function choose(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const files = [...(input.files ?? [])]
    input.value = ''
    void run(() => upload(files))
  }

  function addFolder(e: SubmitEvent) {
    e.preventDefault()
    const name = (newFolder ?? '').trim().replaceAll('/', ' ')
    if (!name) return
    const path = current ? `${current}/${name}` : name
    link.send({ type: 'media', action: { kind: 'newFolder', path } })
    newFolder = null
    go(path)
  }

  function edit(f: MediaFile, patch: Partial<Pick<MediaFile, 'name' | 'folder' | 'tags'>>) {
    const next = { ...f, ...patch }
    if (!next.name.trim()) return
    label(table, link, f.asset, next.name.trim(), next.folder, next.tags)
  }

  function dropOn(ev: DragEvent, folder: string) {
    ev.preventDefault()
    ev.stopPropagation()
    const data = ev.dataTransfer
    if (!data) return
    if (data.files.length) {
      const files = [...data.files]
      go(folder)
      void run(() => upload(files))
      return
    }
    const f = lib.files.find((x) => x.asset === data.getData(MEDIA_MIME))
    if (f && f.folder !== folder) edit(f, { folder })
  }

  function drag(ev: DragEvent, f: MediaFile) {
    ev.dataTransfer?.setData(MEDIA_MIME, f.asset)
    if (ev.dataTransfer) ev.dataTransfer.effectAllowed = 'copyMove'
  }

  function removeFolder(path: string) {
    if (confirm !== 'folder:' + path) return void (confirm = 'folder:' + path)
    link.send({ type: 'media', action: { kind: 'deleteFolder', path } })
    go(path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : null)
  }

  function remove(f: MediaFile) {
    if (confirm !== f.asset) return void (confirm = f.asset)
    link.send({ type: 'media', action: { kind: 'remove', asset: f.asset } })
    selected = ''
    confirm = ''
  }
</script>

<div class="lib" class:picking={!!pick}>
  <div class="tools">
    <input class="f grow" type="search" placeholder={pick ? 'Найти в медиатеке' : 'Найти по названию или тегу во всей медиатеке'} bind:value={query} aria-label="Поиск в медиатеке" />
    {#if !pick}
      <select class="f" bind:value={filter} aria-label="Тип файлов">
        <option value="">Все типы</option><option value="image">Картинки и карты</option><option value="sound">Звуки</option>
      </select>
    {/if}
    <button class="b sm" onclick={() => (newFolder = newFolder === null ? '' : null)}><Icon name="folder" size={14} />Папка</button>
    <button class="b sm primary" disabled={busy} onclick={() => fileInput?.click()}><Icon name="upload" size={14} />Загрузить с диска</button>
    <input class="hidden" type="file" multiple={!pick?.uvttScene} {accept} bind:this={fileInput} onchange={choose} />
  </div>
  {#if newFolder !== null}
    <form class="tools" onsubmit={addFolder}>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="f grow" bind:value={newFolder} maxlength="60" placeholder={current ? `Новая папка в «${leaf(current)}»` : 'Название папки'} aria-label="Название папки" autofocus />
      <button class="b sm primary" disabled={!newFolder.trim()}>Создать</button>
      <button type="button" class="b sm" onclick={() => (newFolder = null)}>Отмена</button>
    </form>
  {/if}

  <div class="ws" class:peeking={!pick && !!file}>
    <nav aria-label="Папки медиатеки">
      <button class:on={current === null} onclick={() => go(null)}><Icon name="image" size={14} />Вся медиатека</button>
      {#each lib.folders as path (path)}
        <button class:on={current === path} style:padding-left={8 + depth(path) * 14 + 'px'} title={path}
          ondragover={(e) => e.preventDefault()} ondrop={(e) => dropOn(e, path)} onclick={() => go(path)}>
          <Icon name="folder" size={14} /><span>{leaf(path)}</span>
        </button>
      {/each}
      <button class:on={current === ''} ondragover={(e) => e.preventDefault()} ondrop={(e) => dropOn(e, '')} onclick={() => go('')}
        title="Файлы мира, ещё не разложенные по папкам"><Icon name="box" size={14} /><span>Без папки</span><small>{unfiled}</small></button>
    </nav>

    <section aria-label="Файлы" ondragover={(e) => e.preventDefault()} ondrop={(e) => dropOn(e, current ?? '')}>
      <div class="where">
        <strong>{term ? 'Результаты поиска' : current === null ? 'Вся медиатека' : current || 'Без папки'}</strong>
        {#if current && !term}
          <button class="b sm ghost" class:ember={confirm === 'folder:' + current} onclick={() => current && removeFolder(current)}>
            <Icon name="trash" size={13} />{confirm === 'folder:' + current ? 'Удалить папку? Файлы останутся' : 'Удалить папку'}
          </button>
        {/if}
      </div>
      <div class="grid">
        {#each results as f (f.asset)}
          <button class="tile" class:on={selected === f.asset} draggable="true" ondragstart={(e) => drag(e, f)}
            onclick={() => { selected = f.asset; confirm = '' }} ondblclick={() => pick && fits(f) && pick.onPick(f)} title={f.name}>
            <span class="thumb">
              {#if urls[f.asset]}<img src={urls[f.asset]} alt="" loading="lazy" />{:else}<Icon name={f.kind === 'sound' ? 'music' : 'image'} size={30} />{/if}
              {#if f.kind === 'video'}<em class="vid">▶ видео</em>{/if}
            </span>
            <strong>{f.name}</strong><small>{term && f.folder ? f.folder : sizeText(f)}</small>
          </button>
        {:else}
          <p class="empty">{term || kind ? 'Подходящих файлов нет.' : 'Перетащите файлы с диска сюда или нажмите «Загрузить с диска».'}</p>
        {/each}
      </div>
      {#if !pick}<p class="hint">Картинку можно перетащить прямо на доску, а файл — в папку слева. Файлы, положенные в папку медиатеки на диске, появляются здесь сами.</p>{/if}
    </section>

    {#if !pick && file}
      {@const f = file}
      <aside aria-label="Выбранный файл">
        {#if f.kind !== 'sound'}
          <div class="big">{#if urls[f.asset]}<img src={urls[f.asset]} alt={f.name} />{/if}</div>
        {/if}
        <small class="dim">{sizeText(f)}</small>
        <div class="acts">
          {#if f.kind !== 'sound'}
            {#if onBackground}<button class="b sm primary" disabled={!fits(f)} onclick={() => onBackground(f)}>Фон сцены</button>{/if}
            {#if onPlace && f.kind === 'image'}<button class="b sm" onclick={() => onPlace(f)}>На сцену картинкой</button>{/if}
            {#if onShow}<button class="b sm" onclick={() => onShow(f)}>Показать всем</button>{/if}
          {:else}
            {#if onPreview}<button class="b sm" onclick={() => onPreview(previewing === f.asset ? undefined : f)}>{previewing === f.asset ? 'Стоп' : 'Прослушать'}</button>{/if}
            {#if onPlaylist}<button class="b sm primary" onclick={() => onPlaylist(f)}>В плейлист сцены</button>{/if}
            {#if onMapSound}<button class="b sm" onclick={() => onMapSound(f)}>Точкой на карте</button>{/if}
          {/if}
        </div>
        {#key f.asset}
          <label>Название<input class="f" value={f.name} maxlength="80" onchange={(e) => edit(f, { name: e.currentTarget.value })} /></label>
          <label>Папка<select class="f" value={f.folder} onchange={(e) => edit(f, { folder: e.currentTarget.value })}>
            <option value="">Без папки</option>{#each lib.folders as p (p)}<option value={p}>{p}</option>{/each}
          </select></label>
          <label>Теги<input class="f" value={f.tags} maxlength="200" placeholder="через запятую" onchange={(e) => edit(f, { tags: e.currentTarget.value })} /></label>
        {/key}
        <button class="b sm ghost" class:ember={confirm === f.asset} onclick={() => remove(f)}>
          <Icon name="trash" size={13} />{confirm === f.asset ? 'Точно удалить в корзину?' : 'Удалить'}
        </button>
        {#if confirm === f.asset}
          <small class="dim">{f.used?.length ? `Файл нужен: ${f.used.join(', ')}. Там он пропадёт. ` : ''}Файл уйдёт из папки мира в корзину; верните его из корзины — вернётся и сюда.</small>
        {/if}
      </aside>
    {/if}
  </div>

  {#if storage && !pick}
    <div class="foot store">
      <Icon name="folder" size={14} />
      <span class="dim grow path" title={storage.media}>Хранится: {storage.media}{storage.pending ? ` · после перезапуска миры — в ${storage.pending}` : ''}</span>
      <button class="b sm" onclick={() => storageOpen('media').catch((e) => (message = String(e)))} title="Открыть папку медиатеки в проводнике">Открыть папку</button>
      <button class="b sm ghost" onclick={moveStorage} title="Выбрать общую папку миров вместе с медиатеками; миры скопируются, старые останутся. Миры со своим местом не переносятся">Общая папка миров…</button>
    </div>
  {/if}
  {#if pick || busy || message}
    <div class="foot">
      <span class="dim grow">{busy ? 'Загрузка…' : message || (pick ? (file ? `Выбрано: ${file.name}` : 'Выберите файл или загрузите с диска.') : '')}</span>
      {#if pick}
        <button class="b sm" onclick={onClose}>Отмена</button>
        <button class="b sm primary" disabled={!file || !fits(file)} onclick={() => file && pick.onPick(file)}>{pick.button}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .lib { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .tools { display: flex; gap: 6px; align-items: center; padding: 8px 10px; flex-wrap: wrap; }
  .tools + .tools { padding-top: 0; }
  .tools select { width: auto; }
  .grow { flex: 1; min-width: 140px; }
  .hidden { display: none; }
  .ws { flex: 1; display: grid; grid-template-columns: minmax(130px, 22%) minmax(0, 1fr); min-height: 0; border-top: 1px solid var(--line); }
  .ws.peeking { grid-template-columns: minmax(130px, 22%) minmax(0, 1fr) minmax(190px, 30%); }
  nav, section, aside { min-width: 0; min-height: 0; overflow: auto; padding: 8px; }
  nav, aside { background: #0003; }
  nav { border-right: 1px solid var(--line); }
  aside { border-left: 1px solid var(--line); display: flex; flex-direction: column; gap: 8px; }
  nav button { display: flex; align-items: center; gap: 6px; width: 100%; padding: 6px 8px; border: 0; border-radius: 4px; background: none; color: var(--muted); cursor: pointer; text-align: left; font: inherit; }
  nav button span { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  nav button small { color: var(--dim); }
  nav button:hover, nav button.on { background: #ffffff10; color: var(--brass-hi); }
  .where { display: flex; justify-content: space-between; align-items: center; gap: 8px; min-height: 26px; margin-bottom: 8px; color: var(--muted); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(112px, 1fr)); gap: 8px; }
  .tile { display: grid; gap: 2px; min-width: 0; padding: 4px; border: 1px solid var(--line); border-radius: 5px; background: var(--panel-2); color: var(--text); cursor: pointer; text-align: left; font: inherit; }
  .tile:hover, .tile.on { border-color: var(--brass); }
  .tile.on { box-shadow: 0 0 0 1px var(--brass); }
  .tile strong, .tile small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }
  .tile small, .dim, .hint, .empty, aside label { color: var(--muted); }
  .vid { position: absolute; right: 3px; bottom: 3px; padding: 0 5px; border-radius: 3px; background: #000c; color: var(--brass-hi); font: 10.5px var(--sans); }
  .thumb { position: relative; display: grid; place-items: center; height: 76px; background: #0005; color: var(--brass); border-radius: 3px; overflow: hidden; }
  .thumb img { width: 100%; height: 100%; object-fit: cover; }
  .empty { grid-column: 1 / -1; padding: 30px 6px; text-align: center; }
  .hint { font-size: 12px; margin: 10px 0 0; }
  .big { height: 130px; background: #0005; border-radius: 4px; overflow: hidden; }
  .big img { width: 100%; height: 100%; object-fit: contain; }
  .acts { display: grid; gap: 4px; }
  aside label { display: grid; gap: 3px; font-size: 12px; }
  aside > .b { align-self: flex-start; }
  .ember { color: var(--ember, #e07a5f); }
  .store .path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; font-size: 12px; }
  .foot { display: flex; gap: 6px; align-items: center; padding: 8px 10px; border-top: 1px solid var(--line); background: #0005; }
  @media (max-width: 760px) {
    .ws, .ws.peeking { grid-template-columns: 120px minmax(0, 1fr); }
    aside { grid-column: 1 / -1; border-left: 0; border-top: 1px solid var(--line); }
  }
</style>
