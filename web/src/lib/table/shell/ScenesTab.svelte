<!-- Вкладка «Сцены» мастера: кампании — папки сцен (макет foundry.html).
     «⋯» у кампании: переименовать, в архив, поделиться по сети, удалить. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import Modal from '../../ui/Modal.svelte'
  import SceneThumb from '../../master/SceneThumb.svelte'
  import { confirmDanger, exportWorld, shareStart } from '../../master/worlds'
  import { isDevMaster } from '../../env'
  import type { Library } from '../../protocol/Library'
  import { newId, type TableLink, type TableState } from '../state.svelte'
  import type { MasterCtl } from '../TableScreen.svelte'

  let { table, link, master, lib, onScene }: {
    table: TableState; link: TableLink; master: MasterCtl; lib: Library; onScene: () => void
  } = $props()

  let menu = $state<string | null>(null)
  let adding = $state(false)
  let renaming = $state<{ kind: 'campaign' | 'scene'; id: string; name: string } | null>(null)
  let dungeon = $state<{ name: string; campaignId: string; rooms: number; seed: number | undefined } | null>(null)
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

  function openDungeon() {
    const campaignId = lib.scenes.find((s) => s.id === table.scene?.id)?.campaignId ?? lib.campaigns[0]?.id ?? ''
    dungeon = { name: `Подземелье ${sceneCount(campaignId) + 1}`, campaignId, rooms: 6, seed: undefined }
  }
  function generate() {
    const d = dungeon
    if (!d || !d.name.trim() || !d.campaignId) return
    const id = newId()
    pending = id
    link.send({ type: 'generateDungeon', campaignId: d.campaignId, id, name: d.name.trim(), rooms: d.rooms, seed: d.seed ?? null })
    dungeon = null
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
  <button class="b sm" onclick={openDungeon}><Icon name="map" size={13} />Подземелье</button>
  <span class="sp"></span>
  <button class="b sm sq" onclick={onScene} title="Настройки этой сцены" aria-label="Настройки этой сцены"><Icon name="gear" size={14} /></button>
</header>

<div class="scroll">
  {#each lib.campaigns as c (c.id)}
    {@const scenes = lib.scenes.filter((s) => s.campaignId === c.id)}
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
      <div class="pop-wrap">
        <button class="b sm ghost sq opener" onclick={() => (menu = menu === c.id ? null : c.id)} title="Кампания: переименовать, в архив, поделиться по сети, удалить" aria-label="Меню кампании">⋯</button>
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
    {#each scenes as s (s.id)}
      <div class="item" class:cur={s.id === table.scene?.id}>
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
            <button class="b sm ghost sq" onclick={() => (renaming = { kind: 'scene', id: s.id, name: s.name })} title="Переименовать" aria-label="Переименовать"><Icon name="edit" size={13} /></button>
            <button class="b sm ghost sq" onclick={() => deleteScene(s.id, s.name)} disabled={lib.scenes.length < 2} title="Удалить сцену" aria-label="Удалить сцену"><Icon name="trash" size={13} /></button>
          </span>
        {/if}
      </div>
    {:else}
      <p class="none">Сцен нет.</p>
    {/each}
  {/each}
</div>

{#if dungeon}
  <Modal title="Генератор подземелий" width={420} onClose={() => (dungeon = null)}>
    <label class="lbl">Название сцены<input class="f" bind:value={dungeon.name} maxlength="60" /></label>
    <div class="grid2">
      <label class="lbl">Код карты<input class="f" type="number" bind:value={dungeon.seed} min="0" max="4294967295" placeholder="Случайный" /></label>
      <label class="lbl">Число комнат<input class="f" type="number" bind:value={dungeon.rooms} min="3" max="12" /></label>
    </div>
    <label class="lbl">Кампания
      <select class="f" bind:value={dungeon.campaignId}>
        {#each lib.campaigns as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
      </select>
    </label>
    <p class="note">Одинаковый код и число комнат дают одну и ту же карту.</p>
    {#snippet foot()}
      <button class="b" onclick={() => (dungeon = null)}>Отмена</button>
      <button class="b primary" onclick={generate} disabled={!dungeon?.name.trim() || !dungeon?.rooms}>Создать сцену</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .head { display: flex; gap: 4px; align-items: center; padding: 6px 8px; border-bottom: 1px solid var(--line); }
  .sp { flex: 1; }
  .scroll { flex: 1; overflow: auto; padding: 6px 8px; }
  .folder { margin: 8px 0 2px; padding: 3px 4px 3px 6px; background: #ffffff0d; border-left: 3px solid var(--brass); font-weight: 600; display: flex; gap: 6px; align-items: center; min-height: 28px; }
  .fname { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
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
