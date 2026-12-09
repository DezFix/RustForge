<!-- Главная мастера в виде Foundry (макет foundry.html, экран «Главная мастера»):
     вкладки «Миры», «Игровые системы», «Модули», «Медиатека». -->
<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import Modal from '../ui/Modal.svelte'
  import { APP_NAME } from '../brand'
  import { isDevMaster } from '../env'
  import type { WorldInfo } from '../protocol/WorldInfo'
  import type { LanOffer } from '../protocol/LanOffer'
  import type { SystemEntry } from '../protocol/SystemEntry'
  import type { ModuleEntry } from '../protocol/ModuleEntry'
  import type { MasterTable } from './link'
  import AssetLibrary from './AssetLibrary.svelte'
  import GateChip from './GateChip.svelte'
  import UpdateBar from './UpdateBar.svelte'
  import { gate } from './gate.svelte'
  import {
    confirmDanger, exportWorld, importWorld, installModule, installSystem, moduleRemove, modulesList, shareDiscover, shareImport, shareStart, shareStop,
    systemRemove, systemsList, worldCreate, worldDelete, worldOpen, worldPicture, worldsList,
  } from './worlds'

  let { master, onPlay }: { master: MasterTable; onPlay: () => void } = $props()

  const table = $derived(master.table)
  const lib = $derived(table.library)
  type Tab = 'worlds' | 'systems' | 'modules' | 'media'
  let tab = $state<Tab>('worlds')
  let worlds = $state<WorldInfo[]>([])
  let systems = $state<SystemEntry[]>([])
  let modules = $state<ModuleEntry[]>([])
  let pictures = $state<Record<string, string>>({})
  let query = $state('')
  let sort = $state<'recent' | 'name'>('recent')
  let busy = $state(false)

  // Окна.
  let newWorld = $state<{ name: string; campaign: string; system: string; picture: File | null } | null>(null)
  let editing = $state<{ name: string } | null>(null)
  let lan = $state(false)
  let published = $state<LanOffer | null>(null)
  let offers = $state<LanOffer[] | null>(null)

  async function refresh() {
    ;[worlds, systems, modules] = await Promise.all([worldsList(), systemsList(), modulesList()])
    for (const w of worlds) {
      const key = `${w.id}/${w.picture}`
      if (w.picture && !pictures[key]) worldPicture(w).then((url) => url && (pictures = { ...pictures, [key]: url }), () => {})
    }
  }
  onMount(() => {
    gate.start()
    void refresh()
  })
  // Название, картинка или состав открытого мира поменялись — обновить карточки.
  $effect(() => {
    void lib?.worldName
    void lib?.worldPicture
    void lib?.scenes.length
    void lib?.campaigns.length
    void refresh()
  })

  const shown = $derived(
    worlds
      .filter((w) => w.name.toLowerCase().includes(query.trim().toLowerCase()))
      .sort((a, b) => (sort === 'name' ? a.name.localeCompare(b.name, 'ru') : b.modified - a.modified)),
  )
  const usable = $derived(systems.filter((s) => !s.problem))
  const picture = (w: WorldInfo) => (w.picture ? pictures[`${w.id}/${w.picture}`] : undefined)

  async function run(f: () => Promise<unknown>) {
    busy = true
    try {
      await f()
    } catch (e) {
      table.flash(String(e))
    } finally {
      busy = false
      await refresh()
    }
  }

  /** Действие над миром, которому нужен открытый мир (архив, обмен, правка). */
  async function ensureOpen(w: WorldInfo) {
    if (!w.open) await worldOpen(w.id)
  }

  const play = (w: WorldInfo) => run(async () => {
    await ensureOpen(w)
    onPlay()
  })
  async function remove(w: WorldInfo) {
    if (await confirmDanger(`Удалить мир «${w.name}» со всеми сценами и картинками? Это нельзя отменить. Сохраните архив, если сомневаетесь.`))
      await run(() => worldDelete(w.id))
  }
  const archive = (w: WorldInfo) => run(async () => {
    await ensureOpen(w)
    if (await exportWorld(w.name)) table.flash('Архив мира сохранён.')
  })
  const share = (w: WorldInfo) => run(async () => {
    await ensureOpen(w)
    published = await shareStart(null)
    lan = true
  })
  const edit = (w: WorldInfo) => run(async () => {
    await ensureOpen(w)
    editing = { name: w.name }
  })

  function openNewWorld() {
    newWorld = { name: 'Новый мир', campaign: 'Первая кампания', system: usable[0]?.id ?? '', picture: null }
  }
  const create = () => {
    const form = newWorld
    if (!form || !form.system) return
    newWorld = null
    run(async () => {
      const w = await worldCreate(form.name.trim() || 'Новый мир', form.system, form.campaign)
      await worldOpen(w.id)
      if (form.picture) await setPicture(form.picture)
    })
  }

  async function setPicture(file: File) {
    const ext = file.name.split('.').pop()?.toLowerCase() || 'png'
    const asset = await master.link.uploadImage(file, ext)
    if (!asset) throw new Error('Не удалось загрузить картинку.')
    master.link.send({ type: 'setWorldPicture', asset })
  }
  function pickFile(e: Event, then: (f: File) => void) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (file) then(file)
  }
  function saveEdit() {
    const name = editing?.name.trim()
    if (name && name !== lib?.worldName) master.link.send({ type: 'renameWorld', name })
    editing = null
  }

  const doImport = () => run(async () => {
    const w = await importWorld()
    if (w) table.flash(`Мир «${w.name}» добавлен в библиотеку.`)
  })
  const discover = () => run(async () => {
    offers = await shareDiscover()
  })
  const openLan = () => {
    lan = true
    void discover()
  }
  const receive = (offer: LanOffer) => run(async () => {
    const w = await shareImport(offer)
    table.flash(`Копия «${w.name}» добавлена в библиотеку.`)
  })

  const install = (folder: boolean) => run(async () => {
    const s = await installSystem(folder)
    if (s) table.flash(`Система «${s.title}» установлена.`)
  })
  async function uninstall(s: SystemEntry) {
    if (await confirmDanger(`Удалить систему «${s.title}»?`)) await run(() => systemRemove(s.id))
  }
  const installMod = (folder: boolean) => run(async () => {
    const m = await installModule(folder)
    if (m) table.flash(`Модуль «${m.title}» установлен. Включите его в мире: «Управление модулями».`)
  })
  async function uninstallMod(m: ModuleEntry) {
    if (await confirmDanger(`Удалить модуль «${m.title}»? В мирах, где он включён, он перестанет работать; данные миров не пропадут.`)) {
      await run(() => moduleRemove(m.id))
    }
  }
  const systemTitle = (id: string) => systems.find((s) => s.id === id)?.title ?? id
  const permLabel: Record<string, string> = { board: 'доска', sound: 'звук', scenes: 'сцены', chat: 'чат', rules: 'правила' }

  const used = (id: string) => worlds.filter((w) => w.systemId === id).length

  const covers = ['/art/world-keep.webp', '/art/world-city.webp', '/art/world-ruins.webp']
  const cover = (id: string) => covers[[...id].reduce((sum, char) => sum + char.charCodeAt(0), 0) % covers.length]
  const plural = (n: number, one: string, few: string, many: string) =>
    `${n} ${n % 10 === 1 && n % 100 !== 11 ? one : n % 10 >= 2 && n % 10 <= 4 && (n % 100 < 10 || n % 100 >= 20) ? few : many}`
  function when(ms: number) {
    const days = Math.floor((Date.now() - ms) / 86_400_000)
    return days <= 0 ? 'сегодня' : days === 1 ? 'вчера' : days < 14 ? `${plural(days, 'день', 'дня', 'дней')} назад` : new Date(ms).toLocaleDateString('ru')
  }
</script>

<div class="home">
  <div class="topbar">
    <span class="logo">{APP_NAME}</span>
    <nav class="snav">
      <button class:on={tab === 'worlds'} onclick={() => (tab = 'worlds')}>Миры</button>
      <button class:on={tab === 'systems'} onclick={() => (tab = 'systems')}>Игровые системы</button>
      <button class:on={tab === 'modules'} onclick={() => (tab = 'modules')}>Модули</button>
      <button class:on={tab === 'media'} onclick={() => (tab = 'media')}>Медиатека</button>
    </nav>
    <span class="sp"></span>
    <GateChip />
    <button class="b sm" onclick={() => (gate.window = 'invite')}>Пригласить</button>
    <button class="b sm primary" onclick={onPlay} disabled={!lib}><Icon name="play" size={14} />К столу</button>
  </div>
  <UpdateBar />

  <div class="stage">
    {#if tab === 'worlds'}
      <div class="toolbar">
        <input class="f" type="search" placeholder="Поиск мира…" bind:value={query} />
        <select class="f sort" bind:value={sort}><option value="recent">Сначала недавние</option><option value="name">По названию</option></select>
        <span class="sp"></span>
        {#if !isDevMaster}
          <button class="b" onclick={openLan} disabled={busy}>Обмен по сети</button>
          <button class="b" onclick={doImport} disabled={busy}>Из архива</button>
        {/if}
        <button class="b primary" onclick={openNewWorld} disabled={busy}><Icon name="plus" size={14} />Новый мир</button>
      </div>
      <div class="worlds">
        {#each shown as w (w.id)}
          <div class="wcard" class:open={w.open} style:background-image={`url("${picture(w) ?? cover(w.id)}")`}>
            <span class="tag sys badge">{w.system}</span>
            {#if w.open}<span class="tag ok cur">открыт</span>{/if}
            {#if !isDevMaster}
              <div class="acts">
                <button class="b sm sq" onclick={() => edit(w)} disabled={busy} title="Правка: название, картинка"><Icon name="edit" size={13} /></button>
                <button class="b sm sq" onclick={() => archive(w)} disabled={busy} title="Сохранить архивом (мир откроется)"><Icon name="download" size={13} /></button>
                <button class="b sm sq" onclick={() => share(w)} disabled={busy} title="Поделиться по сети (мир откроется)"><Icon name="broadcast" size={13} /></button>
                {#if !w.open}<button class="b sm sq" onclick={() => remove(w)} disabled={busy} title="Удалить мир"><Icon name="close" size={13} /></button>{/if}
              </div>
            {:else if w.open}
              <div class="acts"><button class="b sm sq" onclick={() => edit(w)} title="Правка: название, картинка"><Icon name="edit" size={13} /></button></div>
            {/if}
            <button class="b primary play" onclick={() => play(w)} disabled={busy}>Запустить</button>
            <div class="info">
              <h3>{w.name}</h3>
              <small>{plural(w.campaigns, 'кампания', 'кампании', 'кампаний')} · {plural(w.scenes, 'сцена', 'сцены', 'сцен')} · {w.open ? 'открыт сейчас' : when(w.modified)}</small>
            </div>
          </div>
        {/each}
        <button class="wcard new" onclick={openNewWorld} disabled={busy}>
          <span>+ Новый мир</span><small>система выбирается при создании</small>
        </button>
      </div>
    {:else if tab === 'systems'}
      <div class="toolbar">
        <p class="note grow">Система задаёт лист, броски, бой, предметы и компендиумы. Её нельзя сменить у готового мира.</p>
        {#if !isDevMaster}
          <button class="b" onclick={() => install(true)} disabled={busy}>Установить из папки</button>
          <button class="b primary" onclick={() => install(false)} disabled={busy}>Установить из архива (.zip)</button>
        {/if}
      </div>
      {#each systems as s (s.id)}
        {@const n = used(s.id)}
        <div class="sysrow" class:bad={s.problem}>
          <div class="art" style:background-image={`url("${cover(s.id)}")`}></div>
          <div class="t">
            <b>{s.title}</b>
            {#if s.version}<span class="tag">{s.version}</span>{/if}
            {#if s.builtin}<span class="tag">встроенная</span>{/if}
            {#if s.problem}<span class="tag warn">не работает</span>{/if}
            <p>{s.problem ?? s.description}</p>
            <p class="dim">{[s.author && `автор: ${s.author}`, n ? plural(n, 'мир', 'мира', 'миров') : 'миров нет'].filter(Boolean).join(' · ')}</p>
          </div>
          {#if !s.builtin && !isDevMaster}
            <button class="b sm" onclick={() => uninstall(s)} disabled={busy || n > 0}
              title={n ? 'Удалить можно, когда систему не использует ни один мир' : 'Удалить систему'}>Удалить</button>
          {/if}
        </div>
      {:else}
        <p class="note">Систем не найдено.</p>
      {/each}
    {:else if tab === 'modules'}
      <div class="toolbar">
        <p class="note grow">Установленные модули. Включаются в каждом мире отдельно — в окне «Управление модулями» на столе.</p>
        {#if !isDevMaster}
          <button class="b" onclick={() => installMod(true)} disabled={busy}>Установить из папки</button>
          <button class="b primary" onclick={() => installMod(false)} disabled={busy}>Установить из архива (.zip)</button>
        {/if}
      </div>
      {#each modules as m (m.id)}
        <div class="sysrow" class:bad={m.problem}>
          <div class="t">
            <b>{m.title}</b>
            {#if m.version}<span class="tag">{m.version}</span>{/if}
            {#if m.builtin}<span class="tag">встроенный</span>{/if}
            {#if m.problem}<span class="tag warn">не работает</span>{/if}
            <p>{m.problem ?? m.description}</p>
            <p class="dim">{[
              m.systems.length ? `системы: ${m.systems.map(systemTitle).join(', ')}` : 'любая система',
              m.permissions.length ? `права: ${m.permissions.map((p) => permLabel[p] ?? p).join(', ')}` : 'без особых прав',
              m.author && `автор: ${m.author}`,
            ].filter(Boolean).join(' · ')}</p>
          </div>
          {#if !m.builtin && !isDevMaster}
            <button class="b sm" onclick={() => uninstallMod(m)} disabled={busy} title="Удалить модуль">Удалить</button>
          {/if}
        </div>
      {:else}
        <p class="note">Модулей не найдено.</p>
      {/each}
    {:else if lib}
      <AssetLibrary inline table={master.table} link={master.link} {master} center={() => undefined} close={() => {}} />
    {/if}
  </div>
  {#if table.notice}<div class="notice" role="status">{table.notice}</div>{/if}
</div>

{#if newWorld}
  <Modal title="Новый мир" width={560} onClose={() => (newWorld = null)}>
    <div class="grid2">
      <label class="lbl">Название мира<input class="f" bind:value={newWorld.name} maxlength="60" /></label>
      <label class="lbl">Первая кампания<input class="f" bind:value={newWorld.campaign} maxlength="60" /></label>
    </div>
    <div class="lbl">Игровая система — выбирается один раз, при создании</div>
    <div class="syslist">
      {#each usable as s (s.id)}
        <button class="syscard" class:on={newWorld.system === s.id} onclick={() => newWorld && (newWorld.system = s.id)}>
          <span class="art" style:background-image={`url("${cover(s.id)}")`}></span>
          <b>{s.title}</b><small>{s.version}{s.description ? ` · ${s.description}` : ''}</small>
        </button>
      {/each}
      {#if !isDevMaster}
        <button class="syscard" onclick={() => (newWorld = null, tab = 'systems')}>
          <span class="art add"></span><b>+ Установить систему</b><small>из папки или архива</small>
        </button>
      {/if}
    </div>
    <div class="lbl">Картинка мира
      <span class="pick">
        <input class="f" value={newWorld.picture?.name ?? 'не выбрана: карта первой сцены'} readonly />
        <label class="b sm file">Выбрать<input type="file" accept=".png,.jpg,.jpeg,.webp,.gif" onchange={(e) => pickFile(e, (f) => newWorld && (newWorld.picture = f))} /></label>
      </span>
    </div>
    {#snippet foot()}
      <button class="b" onclick={() => (newWorld = null)}>Отмена</button>
      <button class="b primary" onclick={create} disabled={!newWorld?.system}>Создать мир</button>
    {/snippet}
  </Modal>
{/if}

{#if editing && lib}
  <Modal title="Мир: правка" width={560} onClose={() => (editing = null)}>
    <label class="lbl">Название<input class="f" bind:value={editing.name} maxlength="60" /></label>
    <div class="lbl">Картинка — карта сцены или свой файл</div>
    <div class="pics">
      <button class="pic none" class:on={!lib.worldPicture} onclick={() => master.link.send({ type: 'setWorldPicture', asset: null })}>
        <span>Карта первой сцены</span>
      </button>
      {#each lib.scenes.filter((s) => s.map) as s (s.id)}
        {@const asset = s.map!.asset}
        <button class="pic" class:on={lib.worldPicture === asset} onclick={() => master.link.send({ type: 'setWorldPicture', asset })} title={s.name}>
          {#await master.link.mediaUrl(asset) then url}<img src={url} alt="" />{/await}
          <span>{s.name}</span>
        </button>
      {/each}
      <label class="pic none file">
        <span>Свой файл…</span>
        <input type="file" accept=".png,.jpg,.jpeg,.webp,.gif" onchange={(e) => pickFile(e, (f) => run(() => setPicture(f)))} />
      </label>
    </div>
    {#snippet foot()}
      <button class="b" onclick={() => (editing = null)}>Отмена</button>
      <button class="b primary" onclick={saveEdit}>Сохранить</button>
    {/snippet}
  </Modal>
{/if}

{#if lan}
  <Modal title="Обмен по сети" width={560} onClose={() => (lan = false)}>
    <p class="note">Миры и кампании, которые мастера в этой сети открыли для обмена. Забирается копия: свой мир останется нетронутым.</p>
    {#if published}<p class="note">Открыто для обмена: <b class="hl">«{published.name}»</b></p>{/if}
    <div class="list">
      {#if offers === null}
        <p class="note">Поиск…</p>
      {:else}
        {#each offers.filter((o) => o.id !== published?.id) as offer (offer.id)}
          <div class="li">
            <span class="online-dot"></span>
            <div class="n">{offer.campaign ? `Кампания «${offer.name}»` : offer.name}<small>{offer.campaign ? 'кампания' : 'мир'} · {offer.host}</small></div>
            <button class="b sm" onclick={() => receive(offer)} disabled={busy}>Забрать копию</button>
          </div>
        {:else}
          <p class="note">Открытых для обмена миров и кампаний не найдено.</p>
        {/each}
      {/if}
    </div>
    {#snippet foot()}
      <button class="b" onclick={discover} disabled={busy}><Icon name="refresh" size={13} />Найти снова</button>
      <span class="sp"></span>
      {#if published}
        <button class="b" onclick={() => run(async () => { await shareStop(); published = null })} disabled={busy}>Закрыть обмен</button>
      {:else}
        <button class="b" onclick={() => run(async () => { published = await shareStart(null) })} disabled={busy || !lib}>Поделиться открытым миром</button>
      {/if}
    {/snippet}
  </Modal>
{/if}

<style>
  .home { flex: 1; display: flex; flex-direction: column; min-height: 0; min-width: 0; background: var(--ink); position: relative; }
  .topbar { display: flex; align-items: center; gap: 8px; padding: 6px 12px; background: #000a; border-bottom: 1px solid var(--line); min-height: 44px; flex: none; }
  .logo { font: 700 19px var(--serif); letter-spacing: 1px; color: var(--brass-hi); margin-right: 10px; }
  .snav { display: flex; gap: 2px; }
  .snav button { background: none; border: 1px solid transparent; border-radius: 4px; padding: 5px 12px; color: var(--muted); font-weight: 600; cursor: pointer; }
  .snav button:hover { color: var(--text); }
  .snav button.on { color: #fff; border-color: var(--accent); background: #ff640018; }

  .stage { flex: 1; min-height: 0; overflow: auto; padding: 14px 18px; }
  .toolbar { display: flex; gap: 6px; align-items: center; margin-bottom: 12px; flex-wrap: wrap; }
  .toolbar .f { max-width: 260px; }
  .toolbar .sort { max-width: 170px; }
  .grow { flex: 1; }
  .note { color: var(--muted); font-size: 12.5px; margin: 0; }

  .worlds { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 12px; }
  .wcard {
    position: relative; height: 170px; border: 1px solid var(--line); border-radius: 6px; overflow: hidden; color: var(--text);
    background: #222 center / cover; display: flex; flex-direction: column; justify-content: flex-end; text-align: left; padding: 0;
  }
  .wcard::before { content: ''; position: absolute; inset: 0; background: linear-gradient(#0000 30%, #000d); }
  .wcard > * { position: relative; }
  .wcard.open { border-color: var(--brass); }
  .wcard:hover { border-color: var(--accent); }
  .info { padding: 8px 10px; }
  .info h3 { margin: 0; font: 600 19px var(--serif); letter-spacing: .5px; }
  .info small { color: #cfc6bb; font-size: 12px; }
  .badge { position: absolute; top: 8px; left: 8px; }
  .cur { position: absolute; top: 8px; left: auto; right: 8px; }
  .wcard:hover .cur, .wcard:focus-within .cur { display: none; }
  .acts { position: absolute; top: 8px; right: 8px; display: none; gap: 4px; }
  .wcard:hover .acts, .wcard:focus-within .acts { display: flex; }
  .play { position: absolute; inset: 0; margin: auto; width: 120px; height: 34px; display: none; background: #000b; }
  .wcard:hover .play, .wcard:focus-within .play { display: inline-flex; }
  .wcard.new { border-style: dashed; justify-content: center; align-items: center; color: var(--muted); background: #0003; cursor: pointer; font: inherit; gap: 2px; }
  .wcard.new::before { display: none; }
  .wcard.new small { color: var(--dim); }

  .sysrow { display: flex; gap: 12px; align-items: center; padding: 10px; border: 1px solid var(--line); border-radius: 6px; margin-bottom: 8px; background: #0003; }
  .sysrow.bad { border-color: #c9473b88; }
  .sysrow.bad .art { opacity: .5; }
  .sysrow .art, .syscard .art { background: #222 center / cover; }
  .sysrow .art { width: 84px; height: 56px; border-radius: 4px; flex: none; }
  .sysrow .t { flex: 1; min-width: 0; }
  .sysrow .t b { font-size: 15px; margin-right: 4px; }
  .sysrow .t p { margin: 2px 0 0; color: var(--muted); font-size: 12.5px; }
  .sysrow .t p.dim { color: var(--dim); }
  .tag.warn { color: #e9a23b; }

  .syslist { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 8px; }
  .syscard { border: 1px solid var(--line); border-radius: 6px; padding: 10px; background: #0004; cursor: pointer; text-align: left; color: var(--text); font: inherit; }
  .syscard:hover { border-color: var(--line-hi); }
  .syscard.on { border-color: var(--accent); box-shadow: 0 0 10px #ff640044 inset; }
  .syscard b { display: block; }
  .syscard small { color: var(--dim); font-size: 12px; }
  .syscard .art { display: block; height: 60px; border-radius: 4px; margin-bottom: 6px; }
  .syscard .art.add { background: #2228; border: 1px dashed var(--line); }
  .pick { display: flex; gap: 6px; }
  .file { position: relative; overflow: hidden; cursor: pointer; }
  .file input { position: absolute; inset: 0; opacity: 0; cursor: pointer; }

  .pics { display: grid; grid-template-columns: repeat(auto-fill, minmax(120px, 1fr)); gap: 8px; }
  .pic { height: 84px; border: 1px solid var(--line); border-radius: 6px; background: #0005; padding: 0; overflow: hidden; position: relative; cursor: pointer; color: var(--text); font: inherit; }
  .pic.on { border-color: var(--accent); box-shadow: 0 0 10px #ff640055; }
  .pic img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .pic span { position: absolute; left: 0; right: 0; bottom: 0; padding: 2px 6px; background: #000b; font-size: 11.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pic.none { display: grid; place-items: center; border-style: dashed; }
  .pic.none span { position: static; background: none; color: var(--muted); }

  .list { border: 1px solid var(--line); border-radius: 6px; }
  .li { display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-bottom: 1px solid #ffffff10; }
  .li:last-child { border-bottom: 0; }
  .li .n { flex: 1; min-width: 0; }
  .li small { display: block; color: var(--dim); font-size: 11.5px; }
  .list > .note { padding: 8px; }
  .hl { color: var(--text); }
  .sp { flex: 1; }

  .notice {
    position: absolute; top: 56px; left: 50%; transform: translateX(-50%); z-index: 6; padding: 8px 16px; border-radius: 4px;
    background: var(--panel-solid); border: 1px solid var(--brass); color: var(--text); box-shadow: 0 4px 14px #0009;
  }
</style>
