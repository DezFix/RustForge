<!-- Главная мастера: полка миров, кампании, галерея сцен (экран 1 макета). -->
<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import InlineEdit from '../ui/InlineEdit.svelte'
  import Vista from '../ui/Vista.svelte'
  import type { WorldInfo } from '../protocol/WorldInfo'
  import type { MasterTable } from './link'
  import SceneThumb from './SceneThumb.svelte'
  import { confirmDanger, exportWorld, importWorld, worldCreate, worldDelete, worldOpen, worldsList } from './worlds'

  let { master, onOpenScene }: { master: MasterTable; onOpenScene: (sceneId: string, edit: boolean) => void } = $props()

  const table = $derived(master.table)
  const lib = $derived(table.library)
  let worlds = $state<WorldInfo[]>([])
  let campaignId = $state('')
  let busy = $state(false)
  let newWorld = $state<string | null>(null)

  const SPINES = ['#5a2a38', '#2a3a5a', '#2a5a3a', '#5a4a2a', '#3a2a5a', '#2a5a5a']
  const spine = (id: string) => SPINES[[...id].reduce((a, c) => a + c.charCodeAt(0), 0) % SPINES.length]

  async function refresh() {
    worlds = await worldsList()
  }
  onMount(() => void refresh())

  // Кампания по умолчанию — та, где активная сцена.
  $effect(() => {
    if (!lib) return
    if (!lib.campaigns.some((c) => c.id === campaignId)) {
      const active = lib.scenes.find((s) => s.id === lib.activeSceneId)
      campaignId = active?.campaignId ?? lib.campaigns[0]?.id ?? ''
    }
  })
  // Название открытого мира меняется — обновить полку.
  $effect(() => {
    void lib?.worldName
    void lib?.scenes.length
    void lib?.campaigns.length
    void refresh()
  })

  const scenes = $derived(lib?.scenes.filter((s) => s.campaignId === campaignId) ?? [])
  const campaign = $derived(lib?.campaigns.find((c) => c.id === campaignId))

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

  const open = (w: WorldInfo) => run(() => worldOpen(w.id))
  async function remove(w: WorldInfo) {
    if (await confirmDanger(`Удалить мир «${w.name}» со всеми сценами и картинками? Это нельзя отменить. Сохраните архив, если сомневаетесь.`))
      await run(() => worldDelete(w.id))
  }
  async function create() {
    const name = newWorld?.trim() || 'Новый мир'
    newWorld = null
    await run(async () => {
      const w = await worldCreate(name)
      await worldOpen(w.id)
    })
  }
  const doImport = () =>
    run(async () => {
      const w = await importWorld()
      if (w) table.flash(`Мир «${w.name}» добавлен на полку.`)
    })
  const doExport = () =>
    run(async () => {
      if (lib && (await exportWorld(lib.worldName))) table.flash('Архив мира сохранён.')
    })

  function newScene() {
    if (!campaignId) return
    master.link.send({ type: 'createScene', campaignId, id: null, name: `Сцена ${scenes.length + 1}` })
  }
  async function deleteScene(id: string, name: string) {
    if (await confirmDanger(`Удалить сцену «${name}» со всеми токенами и заметками?`)) master.link.send({ type: 'deleteScene', sceneId: id })
  }
  async function deleteCampaign() {
    if (campaign && (await confirmDanger(`Удалить кампанию «${campaign.name}» и все её сцены?`)))
      master.link.send({ type: 'deleteCampaign', id: campaign.id })
  }
</script>

<div class="home">
  <aside class="pnl l shelf">
    <div class="ph">Библиотека миров</div>
    <div class="tomes">
      {#each worlds as w (w.id)}
        <div class="tome" class:on={w.open}>
          <button class="spine" style="--s:{spine(w.id)}" onclick={() => !w.open && open(w)} disabled={busy} aria-label="Открыть мир {w.name}"></button>
          <div class="ti">
            <button class="t" onclick={() => !w.open && open(w)} disabled={busy}>{w.name}</button>
            <div class="muted small">{w.campaigns} камп. · {w.scenes} сцен</div>
            <div class="dim small">{w.open ? 'открыт' : new Date(w.modified).toLocaleDateString('ru')}</div>
          </div>
          {#if !w.open}<button class="del" onclick={() => remove(w)} title="Удалить мир"><Icon name="trash" size={14} /></button>{/if}
        </div>
      {/each}
      {#if newWorld !== null}
        <form class="tome new" onsubmit={(e) => { e.preventDefault(); create() }}>
          <span class="spine ghost"></span>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="f" bind:value={newWorld} placeholder="Название мира" maxlength="60" autofocus onblur={() => !newWorld && (newWorld = null)} />
        </form>
      {:else}
        <button class="tome new" onclick={() => (newWorld = '')} disabled={busy}><span class="spine ghost"></span><span class="t mut">Новый мир…</span></button>
      {/if}
    </div>
    <div class="shelf-actions">
      <button class="b" onclick={doImport} disabled={busy}><Icon name="upload" size={15} />Из архива</button>
      <button class="b" onclick={doExport} disabled={busy || !lib}><Icon name="download" size={15} />В архив</button>
    </div>
  </aside>

  <main class="main">
    {#if lib}
      <div class="hero">
        <Vista />
        <div class="cap">
          <h1 class="sc"><InlineEdit value={lib.worldName} onSave={(name) => master.link.send({ type: 'renameWorld', name })} /></h1>
          <div class="meta">{lib.campaigns.length} камп. · {lib.scenes.length} сцен · D&amp;D 5e (2024)</div>
        </div>
      </div>

      <div class="campaigns">
        {#each lib.campaigns as c (c.id)}
          <button class="camp" class:on={c.id === campaignId} onclick={() => (campaignId = c.id)}>
            <Icon name="scroll" size={15} />
            {#if c.id === campaignId}
              <InlineEdit value={c.name} onSave={(name) => master.link.send({ type: 'renameCampaign', id: c.id, name })} />
            {:else}{c.name}{/if}
          </button>
        {/each}
        <button class="camp add" onclick={() => master.link.send({ type: 'createCampaign', name: 'Новая кампания' })}><Icon name="plus" size={15} />Кампания</button>
        <span class="sp"></span>
        {#if lib.campaigns.length > 1}
          <button class="b ghost" onclick={deleteCampaign} title="Удалить кампанию"><Icon name="trash" size={15} /></button>
        {/if}
      </div>

      <div class="gallery">
        {#each scenes as s (s.id)}
          {@const active = s.id === lib.activeSceneId}
          <div class="pic" class:act={active}>
            {#if active}<span class="badge">у игроков</span>{/if}
            <button class="fr" onclick={() => onOpenScene(s.id, true)} title="Открыть в редакторе">
              <SceneThumb scene={s} link={master.link} />
            </button>
            <div class="pl">
              <InlineEdit value={s.name} onSave={(name) => master.link.send({ type: 'renameScene', sceneId: s.id, name })} />
              <small>{s.map ? `${s.map.width}×${s.map.height}` : `${s.grid.cols}×${s.grid.rows} клеток`} · {s.tokens} токенов</small>
            </div>
            <div class="acts">
              <button class="b sq" onclick={() => onOpenScene(s.id, true)} title="Редактировать"><Icon name="quill" size={15} /></button>
              <button class="b sq" onclick={() => onOpenScene(s.id, false)} title="Играть на этой сцене"><Icon name="swords" size={15} /></button>
              {#if !active}<button class="b sq" onclick={() => master.link.send({ type: 'setActiveScene', sceneId: s.id })} title="Сцена для всех"><Icon name="broadcast" size={15} /></button>{/if}
              <button class="b sq" onclick={() => deleteScene(s.id, s.name)} title="Удалить сцену" disabled={lib.scenes.length < 2}><Icon name="trash" size={15} /></button>
            </div>
          </div>
        {/each}
        <button class="pic new" onclick={newScene}><span class="fr"><Icon name="plus" size={30} /></span><span class="pl">Новая сцена</span></button>
      </div>
    {/if}
  </main>
</div>

<style>
  .home { flex: 1; display: flex; min-height: 0; min-width: 0; }
  .shelf { width: 270px; flex: none; box-shadow: 1px 0 0 #000, 2px 0 0 var(--seam), 6px 0 14px rgba(0, 0, 0, .5); }
  .tomes { flex: 1; overflow-y: auto; padding: 4px 12px; }
  .tome { display: flex; gap: 12px; padding: 10px; border-radius: 4px; margin-bottom: 8px; border: 1px solid transparent; width: 100%; background: none; text-align: left; color: inherit; position: relative; }
  .tome.on { background: linear-gradient(90deg, rgba(240, 211, 136, .1), transparent); border-color: var(--seam2); }
  .spine { width: 30px; height: 62px; border-radius: 2px 4px 4px 2px; flex: none; position: relative; border: 0; cursor: pointer;
    background: linear-gradient(90deg, color-mix(in srgb, var(--s) 70%, #000), var(--s), color-mix(in srgb, var(--s) 70%, #000));
    box-shadow: inset -4px 0 6px rgba(0, 0, 0, .5), inset 2px 0 0 rgba(255, 255, 255, .1), 2px 2px 4px #000; }
  .spine::before, .spine::after { content: ''; position: absolute; left: 0; right: 0; height: 2px; background: var(--brass); }
  .spine::before { top: 10px; } .spine::after { bottom: 10px; }
  .spine.ghost { background: none; border: 1px dashed var(--seam2); box-shadow: none; }
  .spine.ghost::before, .spine.ghost::after { display: none; }
  .ti { flex: 1; min-width: 0; }
  .t { font: 16px var(--serif); background: none; border: 0; color: inherit; padding: 0; cursor: pointer; text-align: left; }
  .t.mut { color: var(--muted); align-self: center; }
  .del { position: absolute; right: 6px; top: 8px; background: none; border: 0; color: var(--dim); cursor: pointer; opacity: 0; }
  .tome:hover .del { opacity: 1; }
  .del:hover { color: #f0a8a0; }
  .new { cursor: pointer; align-items: center; }
  .new .f { height: 30px; }
  .shelf-actions { display: flex; gap: 8px; padding: 10px 12px 14px; }
  .shelf-actions .b { flex: 1; font-size: 13px; padding: 0 8px; }

  .main { flex: 1; min-width: 0; padding: 24px 30px; overflow-y: auto; }
  .hero { position: relative; height: 250px; border-radius: 6px; overflow: hidden; box-shadow: 0 0 0 1px #000, 0 0 0 3px var(--seam2), 0 0 0 4px #000, 0 14px 30px rgba(0, 0, 0, .6); }
  .cap { position: absolute; left: 30px; bottom: 22px; right: 30px; }
  .cap h1 { font-size: 42px; color: #f6e7c4; text-shadow: 0 2px 14px #000; display: flex; align-items: center; gap: 8px; }
  .meta { margin-top: 4px; font: 15px var(--serif); color: #d9c6a0; text-shadow: 0 1px 6px #000; }

  .campaigns { display: flex; align-items: center; gap: 6px; margin: 26px 0 18px; flex-wrap: wrap; }
  .camp { display: flex; align-items: center; gap: 7px; padding: 7px 14px; border-radius: 3px; border: 1px solid var(--seam); background: linear-gradient(#241b15, #18120e); color: var(--muted); font: 15px var(--serif); cursor: pointer; }
  .camp.on { border-color: var(--brass); color: var(--brass-hi); background: linear-gradient(#3a2c1c, #211810); }
  .camp.add { border-style: dashed; font-size: 14px; }
  .sp { flex: 1; }

  .gallery { display: grid; grid-template-columns: repeat(auto-fill, minmax(210px, 1fr)); gap: 26px 22px; }
  .pic { position: relative; display: flex; flex-direction: column; background: none; border: 0; padding: 0; color: inherit; }
  .fr { display: block; width: 100%; height: 140px; padding: 7px; border: 0; cursor: pointer; border-radius: 3px; background: linear-gradient(135deg, #7a5520, #f0d388 30%, #8f6427 55%, #d9b468 80%, #6b4a1c); box-shadow: 0 8px 18px rgba(0, 0, 0, .7); }
  .pic.act .fr { box-shadow: 0 0 0 2px #000, 0 0 24px 4px rgba(240, 160, 70, .45), 0 8px 18px rgba(0, 0, 0, .7); }
  .pl { margin: -12px auto 0; position: relative; width: 84%; text-align: center; padding: 5px 8px; background: linear-gradient(#2b2119, #18120e); border: 1px solid var(--brass-lo); border-radius: 2px; font: 14px var(--serif); box-shadow: 0 3px 6px #000; }
  .pl small { display: block; font: 10.5px var(--sans); color: var(--muted); }
  .badge { position: absolute; top: -9px; left: 50%; transform: translateX(-50%); z-index: 2; padding: 2px 10px; background: linear-gradient(#8a3420, #5a1d10); color: #ffe0c8; border: 1px solid #c0583a; border-radius: 2px; font: 12px var(--serif); font-variant: small-caps; letter-spacing: .08em; }
  .acts { display: flex; justify-content: center; gap: 5px; margin-top: 8px; opacity: 0; transition: opacity .15s; }
  .pic:hover .acts, .pic:focus-within .acts { opacity: 1; }
  .acts .b { width: 30px; height: 28px; }
  .pic.new { cursor: pointer; }
  .pic.new .fr { background: none; border: 1px dashed var(--seam2); box-shadow: none; display: grid; place-items: center; color: var(--dim); }
  .pic.new .pl { color: var(--muted); }
</style>
