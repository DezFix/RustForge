<!-- Стол героев: список, конструктор и лист. Открывается поверх стола. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { TableLink, TableState } from '../table/state.svelte'
  import Builder from './Builder.svelte'
  import { HeroActions, type HeroView } from './heroes'
  import LevelUp from './LevelUp.svelte'
  import Medallion from './Medallion.svelte'
  import RestDialog from './RestDialog.svelte'
  import { srd } from './srd'
  import Sheet from './Sheet.svelte'

  let {
    table,
    link,
    view = $bindable(),
    current = null,
    onChoose,
  }: {
    table: TableState
    link: TableLink
    view: HeroView | null
    /** Герой, которым сейчас играет игрок (для отметки в списке). */
    current?: string | null
    /** Игрок выбрал, кем играть. */
    onChoose?: (id: string) => void
  } = $props()

  const actions = $derived(new HeroActions(table, link))
  const me = $derived(table.me)
  const isMaster = $derived(!!me?.isMaster)
  const open = $derived(view && view.screen !== 'list' ? table.character(view.id) : undefined)
  const readOnly = $derived(!isMaster && !!open?.masterControlled)
  let levelUp = $state(false)
  let resting = $state(false)
  const nextXp = $derived(open ? srd.meta.xp[open.sheet.level] : undefined)
  const levelReady = $derived(!!open && nextXp !== undefined && open.sheet.xp >= nextXp)
  $effect(() => {
    if (readOnly && open) {
      levelUp = false
      resting = false
      if (view?.screen === 'builder' || (view?.screen === 'sheet' && view.levelUp)) view = { screen: 'sheet', id: open.id }
    } else if (view?.screen === 'sheet' && view.levelUp && levelReady) {
      levelUp = true
      view = { screen: 'sheet', id: view.id }
    }
  })
  let importer: HTMLInputElement
  let confirmDelete = $state<string | null>(null)

  // Героя удалили или отдали другому — назад к списку.
  $effect(() => {
    if (view && view.screen !== 'list' && !open) {
      const id = view.id
      // Только что созданный герой ещё в пути — подождём ответа сервера.
      const t = setTimeout(() => {
        if (view && view.screen !== 'list' && view.id === id && !table.character(id)) view = { screen: 'list' }
      }, 2000)
      return () => clearTimeout(t)
    }
  })

  function create(kind: 'blank' | 'random') {
    const id = actions.create(kind)
    view = { screen: 'builder', id }
    if (!isMaster) onChoose?.(id)
  }

  async function importFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    const sheet = await actions.readFile(file)
    if (!sheet) return table.flash('Это не похоже на файл героя.')
    const id = actions.import(sheet)
    view = { screen: 'sheet', id }
    if (!isMaster) onChoose?.(id)
  }

  function remove(id: string) {
    link.send({ type: 'deleteCharacter', id })
    confirmDelete = null
    if (view && view.screen !== 'list' && view.id === id) view = { screen: 'list' }
  }

  const ownerName = (owner: string | null) => (owner ? table.playerName(owner) : 'свободен')
</script>

<input class="hidden" type="file" accept="application/json,.json" bind:this={importer} onchange={importFile} />

<div class="desk">
  <div class="bar">
    <button class="b ghost" onclick={() => (view = null)} title="Вернуться к столу"><Icon name="back" size={16} />К столу</button>
    <div class="crumb">
      <button class="lnk" onclick={() => (view = { screen: 'list' })}>Герои</button>
      {#if open}<span class="sepc">›</span><b>{open.sheet.name || 'Новый герой'}</b>{/if}
    </div>
    <span class="sp"></span>
    {#if open && view?.screen === 'sheet'}
      {#if !open.draft && !readOnly}
        <button class="b gold" onclick={() => (levelUp = true)} disabled={open.sheet.level >= 20 || (!isMaster && !levelReady)}>
          <Icon name="star" size={16} />{levelReady ? 'Прокачать героя' : 'Повысить уровень'}
        </button>
        <button class="b" onclick={() => (resting = true)} disabled={open.derived.hp === 0}>Отдых</button>
      {/if}
      {#if !readOnly}
        <button class="b" onclick={() => (view = { screen: 'builder', id: open.id })}><Icon name="quill" size={16} />Конструктор</button>
      {/if}
      <button class="b" onclick={() => actions.export(open)}><Icon name="download" size={16} />Экспорт</button>
    {:else if open && view?.screen === 'builder'}
      {#if !open.draft}<button class="b" onclick={() => (view = { screen: 'sheet', id: open.id })}><Icon name="scroll" size={16} />Лист героя</button>{/if}
    {:else}
      <button class="b" onclick={() => importer.click()}><Icon name="upload" size={16} />Импорт</button>
      <button class="b" onclick={() => create('random')}><Icon name="dice" size={16} />Случайный герой</button>
      <button class="b gold" onclick={() => create('blank')}><Icon name="plus" size={16} />Новый герой</button>
    {/if}
  </div>

  <div class="main">
    {#if open && view?.screen === 'builder' && !readOnly}
      <Builder c={open} {table} {link} {actions} onSheet={() => (view = { screen: 'sheet', id: open.id })} />
    {:else if open && (view?.screen === 'sheet' || readOnly)}
      <Sheet c={open} {table} {link} {actions} onBuilder={(step) => (actions.edit(open, { step }), (view = { screen: 'builder', id: open.id }))} />
    {:else if view && view.screen !== 'list'}
      <p class="wait">Герой собирается…</p>
    {:else}
      <div class="list">
        {#each table.heroes as h (h.id)}
          {@const mine = !!me && h.owner === me.id}
          {@const full = table.character(h.id)}
          <div class="hero" class:mine class:cur={h.id === current}>
            <Medallion portrait={h.portrait} color={h.color} name={h.name} {link} size={64} />
            <div class="info">
              <div class="nm">{h.name}{#if h.draft}<span class="tag">черновик</span>{/if}{#if full?.masterControlled}<span class="tag">Героем управляет мастер</span>{:else if h.id === current}<span class="tag ok">играю</span>{/if}</div>
              <div class="ln">{h.line || '—'}</div>
              {#if isMaster}
                <select class="f own" value={h.owner ?? ''} onchange={(e) => link.send({ type: 'assignCharacter', id: h.id, owner: (e.currentTarget as HTMLSelectElement).value || null })}>
                  <option value="">свободен (у мастера)</option>
                  {#each table.roster as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
                </select>
              {:else}
                <div class="dim small">{mine ? 'ваш герой' : ownerName(h.owner)}</div>
              {/if}
            </div>
            <div class="acts">
              {#if full}
                <button class="b" onclick={() => (view = { screen: full.draft ? 'builder' : 'sheet', id: h.id })}>{full.draft ? 'Конструктор' : 'Лист'}</button>
              {/if}
              {#if !isMaster && mine && h.id !== current && onChoose}
                <button class="b gold" onclick={() => onChoose(h.id)}>Играть им</button>
              {/if}
              {#if !isMaster && !h.owner}
                <button class="b gold" onclick={() => (link.send({ type: 'claimCharacter', id: h.id }), onChoose?.(h.id))}>Взять себе</button>
              {/if}
              {#if !isMaster && mine && !full?.masterControlled}
                <button class="b ghost" onclick={() => link.send({ type: 'releaseCharacter', id: h.id })} title="Отдать мастеру">Отказаться</button>
              {/if}
              {#if full && (isMaster || !full.masterControlled)}
                {#if confirmDelete === h.id}
                  <button class="b ember" onclick={() => remove(h.id)}>Удалить навсегда</button>
                {:else}
                  <button class="b ghost sq" onclick={() => (confirmDelete = h.id)} title="Удалить героя"><Icon name="trash" size={15} /></button>
                {/if}
              {/if}
            </div>
          </div>
        {:else}
          <p class="wait">Героев пока нет. Создайте своего или доверьтесь кубам.</p>
        {/each}
      </div>
    {/if}
  </div>
</div>

{#if levelUp && open && !readOnly}
  <LevelUp c={open} {link} onClose={() => (levelUp = false)} />
{/if}
{#if resting && open && !readOnly}
  <RestDialog heroes={[open]} {link} onClose={() => (resting = false)} />
{/if}

<style>
  .hidden { display: none; }
  .desk { position: absolute; inset: 0; z-index: 8; display: flex; flex-direction: column; background: var(--noise), var(--leather); }
  .bar { height: 52px; flex: none; display: flex; align-items: center; gap: 10px; padding: 0 14px; background: linear-gradient(#211913, #17110d); box-shadow: 0 1px 0 #000, 0 2px 0 var(--seam); }
  .crumb { display: flex; align-items: center; gap: 6px; font: 16px var(--serif); color: var(--muted); }
  .crumb b { font-weight: normal; color: var(--text); }
  .lnk { background: none; border: 0; color: var(--muted); font: inherit; cursor: pointer; padding: 0; }
  .lnk:hover { color: var(--brass-hi); }
  .sepc { color: var(--dim); }
  .sp { flex: 1; }
  .main { flex: 1; min-height: 0; position: relative; }
  .wait { text-align: center; font: italic 17px var(--serif); color: var(--muted); margin-top: 60px; }
  .list { height: 100%; overflow-y: auto; padding: 24px; display: grid; grid-template-columns: repeat(auto-fill, minmax(420px, 1fr)); gap: 14px; align-content: start; }
  .hero { display: flex; align-items: center; gap: 16px; padding: 14px 16px; border: 1px solid var(--seam2); border-radius: 6px; background: linear-gradient(#211913, #17110d); }
  .hero.mine { border-color: var(--brass-lo); }
  .hero.cur { box-shadow: 0 0 0 1px var(--brass), 0 0 18px rgba(201, 154, 69, .2); }
  .info { flex: 1; min-width: 0; }
  .nm { font: 20px var(--serif); display: flex; align-items: center; gap: 8px; }
  .ln { color: var(--muted); font: italic 14px var(--serif); }
  .own { height: 28px; margin-top: 4px; max-width: 220px; font-size: 13px; }
  .acts { display: flex; flex-direction: column; gap: 6px; align-items: flex-end; }
</style>
