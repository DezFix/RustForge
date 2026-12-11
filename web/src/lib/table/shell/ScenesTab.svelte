<!-- Вкладка «Сцены» мастера: кампании — папки сцен (макет foundry.html).
     «⋯» у кампании: переименовать, в архив, поделиться по сети, удалить.
     В шапке — кнопки включённых плагинов (например, «Подземелье»). -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import SceneThumb from '../../master/SceneThumb.svelte'
  import { confirmDanger, exportWorld, shareStart } from '../../master/worlds'
  import { isDevMaster } from '../../env'
  import type { Library } from '../../protocol/Library'
  import type { SceneSummary } from '../../protocol/SceneSummary'
  import { newId, type TableLink, type TableState } from '../state.svelte'
  import ToolForm from '../plugins/ToolForm.svelte'
  import type { PluginInfo } from '../../protocol/PluginInfo'
  import type { ToolDef } from '../../protocol/ToolDef'
  import type { MasterCtl } from '../TableScreen.svelte'

  let { table, link, master, lib, onScene }: {
    table: TableState; link: TableLink; master: MasterCtl; lib: Library; onScene: () => void
  } = $props()

  let menu = $state<string | null>(null)
  let adding = $state(false)
  let renaming = $state<{ kind: 'campaign' | 'scene'; id: string; name: string } | null>(null)
  /** Свёрнутые папки сцен и пустые папки, ещё не привязанные к сцене. */
  let collapsed = $state<Record<string, boolean>>({})
  let emptyFolders = $state<Record<string, string[]>>({})
  let folderEdit = $state<{ campaign: string; old?: string; name: string } | null>(null)
  const folderKey = (campaign: string, folder: string) => `${campaign}:${folder}`
  const foldersOf = (campaign: string) => [...new Set([
    ...lib.scenes.filter((s) => s.campaignId === campaign && s.folder).map((s) => s.folder!),
    ...(emptyFolders[campaign] ?? []),
  ])]
  function saveFolder(e: SubmitEvent) {
    e.preventDefault()
    const f = folderEdit
    folderEdit = null
    const name = f?.name.trim()
    if (!f || !name) return
    if (f.old === undefined) {
      emptyFolders = { ...emptyFolders, [f.campaign]: [...(emptyFolders[f.campaign] ?? []), name] }
      return
    }
    if (name === f.old) return
    for (const s of lib.scenes) {
      if (s.campaignId === f.campaign && s.folder === f.old) link.send({ type: 'setSceneFolder', sceneId: s.id, folder: name })
    }
    emptyFolders = { ...emptyFolders, [f.campaign]: (emptyFolders[f.campaign] ?? []).map((x) => (x === f.old ? name : x)) }
  }
  function moveToFolder(sceneId: string, folder: string | null) {
    link.send({ type: 'setSceneFolder', sceneId, folder })
  }
  function dropScene(e: DragEvent, campaign: string, folder: string | null) {
    e.preventDefault()
    const id = e.dataTransfer?.getData('text/x-scene')
    if (id) moveToFolder(id, folder)
  }
  /** Открытая форма кнопки плагина. */
  let tool = $state<{ plugin: PluginInfo; tool: ToolDef } | null>(null)
  /** Кнопки включённых плагинов в шапке вкладки. */
  const tools = $derived(table.plugins.filter((p) => p.enabled && !p.problem).flatMap((plugin) => plugin.tools.filter((t) => t.place === 'scenes').map((t) => ({ plugin, tool: t }))))
  const currentCampaign = $derived(lib.scenes.find((s) => s.id === table.scene?.id)?.campaignId ?? lib.campaigns[0]?.id ?? '')
  /** Сцены до команды плагина: новую (её создаёт плагин) показать у себя. */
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

  function newScene(campaignId: string) {
    adding = false
    const id = newId()
    pending = id
    link.send({ type: 'createScene', campaignId, id, name: `Сцена ${sceneCount(campaignId) + 1}` })
  }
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
    if (await confirmDanger(`Удалить кампанию «${c.name}» и все её сцены?`)) link.send({ type: 'deleteCampaign', id: c.id })
  }
  async function deleteScene(id: string, name: string) {
    if (await confirmDanger(`Удалить сцену «${name}» со всеми токенами и заметками?`)) link.send({ type: 'deleteScene', sceneId: id })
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
  {#each tools as t (t.plugin.id + t.tool.command)}
    <button class="b sm" onclick={() => (tool = t)} title="Модуль «{t.plugin.title}»"><Icon name="map" size={13} />{t.tool.label}</button>
  {/each}
  <span class="sp"></span>
  <button class="b sm sq" onclick={onScene} title="Настройки этой сцены" aria-label="Настройки этой сцены"><Icon name="gear" size={14} /></button>
</header>

{#snippet sceneRow(s: SceneSummary)}
  <div class="item" class:cur={s.id === table.scene?.id} draggable="true" role="listitem"
    ondragstart={(e) => e.dataTransfer?.setData('text/x-scene', s.id)}>
    {#if renaming?.kind === 'scene' && renaming.id === s.id}
      <form class="ren" onsubmit={saveRename}>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="f" bind:value={renaming.name} maxlength="60" autofocus onblur={() => (renaming = null)} onkeydown={(e) => e.key === 'Escape' && (renaming = null)} />
      </form>
    {:else}
      <button class="lnk" onclick={() => master.view(s.id)} title="Показать у себя">
        <span class="av"><SceneThumb scene={s} {link} /></span>
        <span class="nm">{s.name}<small>{s.mapKind === 'world' ? 'карта мира · путешествия' : 'тактическая'}{s.id === lib.activeSceneId ? ' · игроки здесь' : ''}</small></span>
      </button>
      <span class="acts">
        {#if s.id !== lib.activeSceneId}
          <button class="b sm ghost sq" onclick={() => link.send({ type: 'setActiveScene', sceneId: s.id })} title="Перевести игроков сюда" aria-label="Перевести игроков сюда"><Icon name="broadcast" size={13} /></button>
        {/if}
        {#if s.folder}
          <button class="b sm ghost sq" onclick={() => moveToFolder(s.id, null)} title="Убрать из папки" aria-label="Убрать из папки"><Icon name="back" size={13} /></button>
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

    {#if loose.length || folders.length}
      <div class="drop" role="group" ondrop={(e) => dropScene(e, c.id, null)} ondragover={(e) => e.preventDefault()} title="Перетащите сюда, чтобы убрать из папки">
        <span class="dim">Без папки</span>
      </div>
      {#each loose as s (s.id)}{@render sceneRow(s)}{/each}
    {/if}

    {#each folders as f (f)}
      {@const inFolder = scenes.filter((s) => s.folder === f)}
      <div class="folder sub" role="group" ondrop={(e) => dropScene(e, c.id, f)} ondragover={(e) => e.preventDefault()}>
        {#if folderEdit?.campaign === c.id && folderEdit.old === f}
          <form class="ren" onsubmit={saveFolder}>
            <!-- svelte-ignore a11y_autofocus -->
            <input class="f" bind:value={folderEdit.name} maxlength="40" autofocus onblur={() => (folderEdit = null)} onkeydown={(e) => e.key === 'Escape' && (folderEdit = null)} />
          </form>
        {:else}
          <button class="fold" onclick={() => (collapsed = { ...collapsed, [folderKey(c.id, f)]: !collapsed[folderKey(c.id, f)] })}>
            <Icon name={collapsed[folderKey(c.id, f)] ? 'chevr' : 'chev'} size={13} />{f}
          </button>
        {/if}
        <span class="sp"></span>
        {#if !inFolder.length}
          <button class="b sm ghost sq" onclick={() => (emptyFolders = { ...emptyFolders, [c.id]: (emptyFolders[c.id] ?? []).filter((x) => x !== f) })} title="Удалить пустую папку" aria-label="Удалить пустую папку"><Icon name="trash" size={12} /></button>
        {/if}
        <button class="b sm ghost sq" onclick={() => (folderEdit = { campaign: c.id, old: f, name: f })} title="Переименовать папку" aria-label="Переименовать папку"><Icon name="edit" size={12} /></button>
      </div>
      {#if !collapsed[folderKey(c.id, f)]}
        {#each inFolder as s (s.id)}{@render sceneRow(s)}{/each}
      {/if}
    {/each}

    {#if !scenes.length}<p class="none">Сцен нет.</p>{/if}
  {/each}
</div>

{#if tool}
  <ToolForm plugin={tool.plugin} tool={tool.tool} {lib} {table} campaign={currentCampaign} {link}
    onRun={() => (scenesBefore = new Set(lib.scenes.map((s) => s.id)))} onClose={() => (tool = null)} />
{/if}

<style>
  .head { display: flex; gap: 4px; align-items: center; padding: 6px 8px; border-bottom: 1px solid var(--line); }
  .sp { flex: 1; }
  .scroll { flex: 1; overflow: auto; padding: 6px 8px; }
  .folder { margin: 8px 0 2px; padding: 3px 4px 3px 6px; background: #ffffff0d; border-left: 3px solid var(--brass); font-weight: 600; display: flex; gap: 6px; align-items: center; min-height: 28px; }
  .folder.sub { margin-left: 10px; background: #ffffff08; border-left-color: var(--line-hi); font-weight: 500; }
  .fname { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .fold { display: flex; align-items: center; gap: 4px; background: none; border: 0; color: var(--text); font: inherit; cursor: pointer; min-width: 0; padding: 0; }
  .fold:hover { color: var(--brass-hi); }
  .drop { margin: 2px 0 2px 10px; padding: 2px 6px; border: 1px dashed var(--line); border-radius: 4px; font-size: 11.5px; }
  .drop:hover { border-color: var(--brass); }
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
