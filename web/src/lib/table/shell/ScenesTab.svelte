<!-- Вкладка «Сцены» мастера: кампании, в них папки сцен — как каталог
     персонажей. Сцену перетаскивают на другую сцену (встанет перед ней и в её
     папку), на заголовок папки или на «Вынуть из папки».
     «⋯» у кампании: переименовать, в архив, поделиться по сети, удалить.
     В шапке — генератор подземелий. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import SceneThumb from '../../master/SceneThumb.svelte'
  import { exportWorld, shareStart } from '../../master/worlds'
  import { confirmAction } from '../../ui/ask.svelte'
  import { isDevMaster } from '../../env'
  import type { Library } from '../../protocol/Library'
  import type { SceneSummary } from '../../protocol/SceneSummary'
  import { newId, type TableLink, type TableState } from '../state.svelte'
  import DungeonForm from './DungeonForm.svelte'
  import { movePlayers } from '../battle'
  import type { MasterCtl } from '../TableScreen.svelte'

  let { table, link, master, lib, onScene }: {
    table: TableState; link: TableLink; master: MasterCtl; lib: Library; onScene: () => void
  } = $props()

  let menu = $state<string | null>(null)
  let adding = $state(false)
  let renaming = $state<{ kind: 'campaign' | 'scene'; id: string; name: string } | null>(null)
  /** Свёрнутые папки сцен и пустые папки, ещё не привязанные к сцене. */
  let collapsed = $state<Record<string, boolean>>({})
  let folderEdit = $state<{ campaign: string; old?: string; name: string } | null>(null)
  const folderKey = (campaign: string, folder: string) => `${campaign}:${folder}`
  const foldersOf = (campaign: string) => [...new Set([
    ...lib.scenes.filter((s) => s.campaignId === campaign && s.folder).map((s) => s.folder!),
    ...(lib.campaigns.find(c => c.id === campaign)?.sceneFolders ?? []),
  ])]
  function saveFolder(e: SubmitEvent) {
    e.preventDefault()
    const f = folderEdit
    folderEdit = null
    const name = f?.name.trim()
    if (!f || !name) return
    if (name !== f.old) link.send({ type: 'editSceneFolder', campaignId: f.campaign, previous: f.old ?? null, name })
  }
  const MOVE = 'text/x-scene'
  /** Перетаскиваемая сцена и то, над чем она сейчас. */
  let dragging = $state<string | null>(null)
  let over = $state<string | null>(null)
  function overIt(e: DragEvent, key: string, campaign: string) {
    const s = lib.scenes.find((x) => x.id === dragging)
    if (!s || s.campaignId !== campaign) return
    e.preventDefault()
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
    over = key
  }
  /** Бросили сцену: перед `before` (или в конец) и в папку `folder`. */
  function dropScene(e: DragEvent, folder: string | null, before: string | null) {
    e.preventDefault()
    e.stopPropagation()
    const id = e.dataTransfer?.getData(MOVE) || dragging
    dragging = null
    over = null
    if (!id || id === before) return
    link.send({ type: 'moveScene', sceneId: id, before, folder })
  }
  /** Открыта форма генератора подземелий. */
  let dungeonOpen = $state(false)
  const currentCampaign = $derived(lib.scenes.find((s) => s.id === table.scene?.id)?.campaignId ?? lib.campaigns[0]?.id ?? '')
  /** Сцены до генератора подземелий: новую показать у себя. */
  let scenesBefore = $state<Set<string> | null>(null)
  let pending = $state<string | null>(null)
  /** Кампании до «В новую кампанию»: первую сцену новой (её создаёт сервер) показать у себя. */
  let before = $state<Set<string> | null>(null)

  // Новая сцена или подземелье появились в библиотеке — показать их у себя.
  $effect(() => {
    if (pending && lib.scenes.some((s) => s.id === pending)) {
      master.view(pending)
      pending = null
    }
  })

  $effect(() => {
    const fresh = scenesBefore && lib.scenes.find((s) => !scenesBefore!.has(s.id))
    if (fresh) {
      scenesBefore = null
      master.view(fresh.id)
    }
  })

  $effect(() => {
    const fresh = before && lib.campaigns.find((c) => !before!.has(c.id))
    const first = fresh && lib.scenes.find((s) => s.campaignId === fresh.id)
    if (first) {
      before = null
      master.view(first.id)
    }
  })

  const sceneCount = (campaignId: string) => lib.scenes.filter((s) => s.campaignId === campaignId).length

  /** Форма новой сцены: название, карта из медиатеки, размер клетки. */
  let draft = $state<{ campaign: string; name: string; map: string; size: number } | null>(null)
  const images = $derived((table.media?.files ?? []).filter((f) => f.kind === 'image' || f.kind === 'video'))
  /** Что сделать с новой сценой, когда она откроется у мастера. */
  let setup = $state<{ id: string; map: string; size: number } | null>(null)
  function newScene(campaignId: string) {
    adding = false
    draft = { campaign: campaignId, name: `Сцена ${sceneCount(campaignId) + 1}`, map: '', size: 70 }
  }
  function createScene(e: SubmitEvent) {
    e.preventDefault()
    const d = draft
    draft = null
    if (!d) return
    const id = newId()
    pending = id
    setup = { id, map: d.map, size: d.size }
    link.send({ type: 'createScene', campaignId: d.campaign, id, name: d.name.trim() || `Сцена ${sceneCount(d.campaign) + 1}` })
  }
  // Новая сцена открылась у мастера — положить карту и размер клетки.
  $effect(() => {
    const s = setup
    const scene = table.scene
    if (!s || scene?.id !== s.id) return
    setup = null
    if (s.size !== scene.grid.size) link.send({ type: 'setGrid', sceneId: s.id, grid: { ...scene.grid, size: s.size } })
    if (s.map) link.send({ type: 'media', action: { kind: 'useAsMap', asset: s.map, scene: s.id } })
  })
  function newCampaign() {
    adding = false
    before = new Set(lib.campaigns.map((c) => c.id))
    link.send({ type: 'createCampaign', name: `Кампания ${lib.campaigns.length + 1}` })
  }
  function saveRename(e: SubmitEvent) {
    e.preventDefault()
    const r = renaming
    renaming = null
    const name = r?.name.trim()
    if (!r || !name) return
    if (r.kind === 'campaign') link.send({ type: 'renameCampaign', id: r.id, name })
    else link.send({ type: 'renameScene', sceneId: r.id, name })
  }
  async function run(f: () => Promise<unknown>) {
    menu = null
    try {
      await f()
    } catch (e) {
      table.flash(String(e))
    }
  }
  const archive = (c: { id: string; name: string }) => run(async () => {
    if (await exportWorld(c.name, c.id)) table.flash('Архив кампании сохранён.')
  })
  const share = (c: { id: string }) => run(async () => {
    const offer = await shareStart(c.id)
    table.flash(`Кампания «${offer.name}» открыта для обмена. Закрыть обмен — на главной, «Обмен по сети».`)
  })
  async function deleteCampaign(c: { id: string; name: string }) {
    menu = null
    if (await confirmAction(`Удалить кампанию «${c.name}» и все её сцены?`)) link.send({ type: 'deleteCampaign', id: c.id })
  }
  async function deleteScene(id: string, name: string) {
    if (await confirmAction(`Удалить сцену «${name}» со всеми токенами и заметками?`)) link.send({ type: 'deleteScene', sceneId: id })
  }

</script>

<svelte:window onpointerdown={(e) => (menu || adding) && !(e.target as HTMLElement).closest('.pop, .opener') && ((menu = null), (adding = false))} />

<header class="head">
  <div class="pop-wrap">
    <button class="b sm opener" onclick={() => (adding = !adding)} aria-expanded={adding}><Icon name="plus" size={13} />Сцена</button>
    {#if adding}
      <div class="pop" role="menu">
        {#each lib.campaigns as c (c.id)}
          <button role="menuitem" onclick={() => newScene(c.id)}>В «{c.name}»</button>
        {/each}
        <button role="menuitem" onclick={newCampaign}>В новую кампанию</button>
      </div>
    {/if}
  </div>
  <button class="b sm" onclick={() => (dungeonOpen = true)} title="Генератор подземелий"><Icon name="map" size={13} />Подземелье</button>
  <span class="sp"></span>
  <button class="b sm sq" onclick={onScene} title="Настройки этой сцены" aria-label="Настройки этой сцены"><Icon name="gear" size={14} /></button>
</header>

{#if draft}
  <form class="newscene" onsubmit={createScene}>
    <b>Новая сцена</b>
    <label>Название
      <!-- svelte-ignore a11y_autofocus -->
      <input class="f" bind:value={draft.name} maxlength="60" autofocus /></label>
    <label>Карта из медиатеки
      <select class="f" bind:value={draft.map}>
        <option value="">Без карты — пустое поле</option>
        {#each images as f (f.asset)}<option value={f.asset}>{f.folder ? `${f.folder} / ` : ''}{f.name}</option>{/each}
      </select></label>
    {#if !images.length}<small class="dim">В медиатеке нет картинок: загрузите карту в «Тайлы и картинки» → «Медиатека», потом выберите её в настройках сцены.</small>{/if}
    <label>Клетка на карте, пикселей
      <input class="f" type="number" min="10" max="500" step="1" bind:value={draft.size} /></label>
    <small class="dim">Одна клетка — 5 футов. Точно подогнать сетку к рисунку карты можно потом: «Калибровка сетки» в «Тайлах и картинках».</small>
    <div class="row">
      <button class="b primary">Создать</button>
      <button type="button" class="b ghost" onclick={() => (draft = null)}>Отмена</button>
    </div>
  </form>
{/if}

{#snippet sceneRow(s: SceneSummary)}
  <div class="item" class:cur={s.id === table.scene?.id} class:over={over === 'scene:' + s.id} draggable="true" role="listitem"
    ondragstart={(e) => { e.dataTransfer?.setData(MOVE, s.id); if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move'; dragging = s.id }}
    ondragend={() => { dragging = null; over = null }}
    ondragover={(e) => overIt(e, 'scene:' + s.id, s.campaignId)} ondragleave={() => (over = null)}
    ondrop={(e) => dropScene(e, s.folder ?? null, s.id)}>
    {#if renaming?.kind === 'scene' && renaming.id === s.id}
      <form class="ren" onsubmit={saveRename}>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="f" bind:value={renaming.name} maxlength="60" autofocus onblur={() => (renaming = null)} onkeydown={(e) => e.key === 'Escape' && (renaming = null)} />
      </form>
    {:else}
      <button class="lnk" onclick={() => master.view(s.id)} title="Показать у себя">
        <span class="av"><SceneThumb scene={s} {link} /></span>
        <span class="nm"><span translate="no">{s.name}</span><small>{s.mapKind === 'world' ? 'карта мира · путешествия' : 'тактическая'}{s.id === lib.activeSceneId ? ' · игроки здесь' : ''}</small></span>
      </button>
      <span class="acts">
        {#if s.id !== lib.activeSceneId}
          <button class="b sm ghost sq" onclick={() => movePlayers(table, link, s.id)} title="Перевести игроков сюда" aria-label="Перевести игроков сюда"><Icon name="broadcast" size={13} /></button>
        {/if}
        <button class="b sm ghost sq" onclick={() => (renaming = { kind: 'scene', id: s.id, name: s.name })} title="Переименовать" aria-label="Переименовать"><Icon name="edit" size={13} /></button>
        <button class="b sm ghost sq" onclick={() => deleteScene(s.id, s.name)} disabled={lib.scenes.length < 2} title="Удалить сцену" aria-label="Удалить сцену"><Icon name="trash" size={13} /></button>
      </span>
    {/if}
  </div>
{/snippet}

<div class="scroll">
  {#each lib.campaigns as c (c.id)}
    {@const scenes = lib.scenes.filter((s) => s.campaignId === c.id)}
    {@const loose = scenes.filter((s) => !s.folder)}
    {@const folders = foldersOf(c.id)}
    <div class="folder">
      {#if renaming?.kind === 'campaign' && renaming.id === c.id}
        <form class="ren" onsubmit={saveRename}>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="f" bind:value={renaming.name} maxlength="60" autofocus onblur={() => (renaming = null)} onkeydown={(e) => e.key === 'Escape' && (renaming = null)} />
        </form>
      {:else}
        <span class="fname">Кампания «{c.name}»</span>
        {#if scenes.some((s) => s.id === lib.activeSceneId)}<span class="tag">у игроков</span>{/if}
      {/if}
      <span class="sp"></span>
      <button class="b sm ghost sq" onclick={() => (folderEdit = { campaign: c.id, name: '' })} title="Новая папка сцен" aria-label="Новая папка сцен"><Icon name="plus" size={13} /></button>
      <div class="pop-wrap">
        <button class="b sm ghost sq opener" onclick={() => (menu = menu === c.id ? null : c.id)} title="Кампания: переименовать, в архив, поделиться по сети, удалить" aria-label="Меню кампании"><Icon name="more" size={15} /></button>
        {#if menu === c.id}
          <div class="pop right" role="menu">
            <button role="menuitem" onclick={() => { menu = null; renaming = { kind: 'campaign', id: c.id, name: c.name } }}>Переименовать</button>
            {#if !isDevMaster}
              <button role="menuitem" onclick={() => archive(c)}>Сохранить архивом</button>
              <button role="menuitem" onclick={() => share(c)}>Поделиться по сети</button>
            {/if}
            <button role="menuitem" class="danger" onclick={() => deleteCampaign(c)} disabled={lib.campaigns.length < 2}>Удалить кампанию</button>
          </div>
        {/if}
      </div>
    </div>

    {#if folderEdit?.campaign === c.id && folderEdit.old === undefined}
      <form class="ren folder-new" onsubmit={saveFolder}>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="f" bind:value={folderEdit.name} maxlength="40" placeholder="Название папки" autofocus onblur={() => (folderEdit = null)} onkeydown={(e) => e.key === 'Escape' && (folderEdit = null)} />
      </form>
    {/if}

    {#each folders as f (f)}
      {@const inFolder = scenes.filter((s) => s.folder === f)}
      {@const key = folderKey(c.id, f)}
      <div class="folder sub" class:over={over === key} data-open={!collapsed[key]} role="group" aria-label="Папка"
        ondragover={(e) => overIt(e, key, c.id)} ondragleave={() => (over = null)} ondrop={(e) => dropScene(e, f, null)}>
        {#if folderEdit?.campaign === c.id && folderEdit.old === f}
          <form class="ren" onsubmit={saveFolder}>
            <!-- svelte-ignore a11y_autofocus -->
            <input class="f" bind:value={folderEdit.name} maxlength="40" autofocus onblur={() => (folderEdit = null)} onkeydown={(e) => e.key === 'Escape' && (folderEdit = null)} />
          </form>
        {:else}
          <button class="fold" onclick={() => (collapsed = { ...collapsed, [key]: !collapsed[key] })}>
            <Icon name="chevr" size={12} /><Icon name="box" size={14} />{f}
          </button>
        {/if}
        <span class="sp"></span>
        <span class="fa">
          {#if !inFolder.length}
            <button class="b sm ghost sq" onclick={() => link.send({type: 'editSceneFolder', campaignId: c.id, previous: f, name: null})} title="Удалить пустую папку" aria-label="Удалить пустую папку"><Icon name="trash" size={12} /></button>
          {/if}
          <button class="b sm ghost sq" onclick={() => (folderEdit = { campaign: c.id, old: f, name: f })} title="Переименовать папку" aria-label="Переименовать папку"><Icon name="edit" size={12} /></button>
        </span>
        <span class="cnt">{inFolder.length}</span>
      </div>
      {#if !collapsed[key]}
        <div class="in">
          {#each inFolder as s (s.id)}{@render sceneRow(s)}{/each}
          {#if !inFolder.length}<p class="none">Пусто: перетащите сюда сцену.</p>{/if}
        </div>
      {/if}
    {/each}

    {#if dragging && folders.length && lib.scenes.some((s) => s.id === dragging && s.campaignId === c.id && s.folder)}
      <div class="folder root" class:over={over === 'root:' + c.id} role="group" aria-label="Вынуть из папки"
        ondragover={(e) => overIt(e, 'root:' + c.id, c.id)} ondragleave={() => (over = null)} ondrop={(e) => dropScene(e, null, null)}>
        <Icon name="close" size={14} />Вынуть из папки
      </div>
    {/if}
    <div class="loose" role="list" ondragover={(e) => overIt(e, 'end:' + c.id, c.id)} ondrop={(e) => dropScene(e, null, null)}>
      {#each loose as s (s.id)}{@render sceneRow(s)}{/each}
    </div>

    {#if !scenes.length}<p class="none">Сцен нет.</p>{/if}
  {/each}
</div>

{#if dungeonOpen}
  <DungeonForm {lib} {table} campaign={currentCampaign} {link}
    onRun={() => (scenesBefore = new Set(lib.scenes.map((s) => s.id)))} onClose={() => (dungeonOpen = false)} />
{/if}

<style>
  .head { display: flex; gap: 4px; align-items: center; padding: 6px 8px; border-bottom: 1px solid var(--line); }
  .sp { flex: 1; }
  .scroll { flex: 1; overflow: auto; padding: 6px 8px; }
  .folder { margin: 8px 0 2px; padding: 3px 4px 3px 6px; background: #ffffff0d; border-left: 3px solid var(--brass); font-weight: 600; display: flex; gap: 6px; align-items: center; min-height: 28px; }
  .folder.sub { margin-left: 10px; background: #ffffff08; border-left-color: var(--line-hi); font-weight: 500; }
  .fname { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .fold { display: flex; align-items: center; gap: 6px; background: none; border: 0; color: var(--text); font: inherit; cursor: pointer; min-width: 0; padding: 0; }
  .fold:hover { color: var(--brass-hi); }
  .folder.sub { padding-left: 0; }
  .folder.over, .item.over { background: #ff640030; outline: 1px dashed var(--brass); }
  .folder.root { padding: 5px 6px; font-weight: 400; color: var(--dim); border-left-style: dashed; margin-left: 10px; }
  .fold :global(svg:first-child) { transition: transform .12s; }
  .folder[data-open="true"] .fold :global(svg:first-child) { transform: rotate(90deg); }
  .cnt { font-size: 11px; color: var(--dim); font-weight: 400; }
  .fa { display: none; gap: 1px; }
  .folder:hover .fa, .folder:focus-within .fa { display: flex; }
  .in { padding-left: 12px; border-left: 1px solid #ffffff14; margin-left: 14px; }
  .loose { min-height: 8px; }
  .item[draggable='true'] { cursor: grab; }
  .folder-new { margin: 2px 0 2px 10px; }
  .folder-new .f { height: 26px; }
  .item { display: flex; align-items: center; gap: 4px; padding: 4px 6px; border-radius: 4px; }
  .item:hover { background: #ffffff10; }
  .item.cur { background: #ff640014; }
  .lnk { background: none; border: 0; color: var(--text); text-align: left; cursor: pointer; display: flex; align-items: center; gap: 8px; flex: 1; min-width: 0; padding: 0; font: inherit; }
  .av { width: 32px; height: 32px; border-radius: 4px; border: 1px solid var(--line); overflow: hidden; flex: none; }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nm small { display: block; color: var(--dim); font-size: 11.5px; overflow: hidden; text-overflow: ellipsis; }
  .acts { display: none; gap: 1px; }
  .item:hover .acts, .item:focus-within .acts { display: flex; }
  .none { color: var(--dim); font-size: 12px; margin: 4px 8px; }
  .ren { flex: 1; min-width: 0; }
  .ren .f { height: 26px; }
  .pop-wrap { position: relative; }
  .newscene { display: flex; flex-direction: column; gap: 6px; padding: 8px; border-bottom: 1px solid var(--line); background: #ffffff06; }
  .newscene label { display: flex; flex-direction: column; gap: 3px; font: 12.5px var(--sans); color: var(--muted); }
  .newscene .row { display: flex; gap: 6px; }
  .newscene small { font-size: 11.5px; line-height: 1.4; }
  .pop {
    position: absolute; top: calc(100% + 3px); left: 0; z-index: 20; min-width: 190px; display: flex; flex-direction: column; padding: 4px;
    background: var(--panel-solid); border: 1px solid var(--line-hi); border-radius: 5px; box-shadow: 0 6px 20px #000c;
  }
  .pop.right { left: auto; right: 0; }
  .pop button { background: none; border: 0; color: var(--text); text-align: left; padding: 5px 8px; border-radius: 3px; cursor: pointer; font: 13px var(--sans); font-weight: normal; }
  .pop button:hover:not(:disabled) { background: #ff640022; }
  .pop button:disabled { opacity: .4; cursor: default; }
  .pop .danger { color: #f0a8a0; }
</style>
