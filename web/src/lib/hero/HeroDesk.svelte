<!-- Стол героев: список, конструктор и лист. Открывается поверх стола. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { TableLink, TableState } from '../table/state.svelte'
  import Builder from './Builder.svelte'
  import { HeroActions, type HeroView } from './heroes'
  import LevelUp from './LevelUp.svelte'
  import OptionsRow from './OptionsRow.svelte'
  import Medallion from './Medallion.svelte'
  import RestDialog from './RestDialog.svelte'
  import { srd } from './srd'
  import SystemSheet from '../sheet/SystemSheet.svelte'
  import Modal from '../ui/Modal.svelte'
  import HeroCard from './HeroCard.svelte'
  import PortraitPicker from './PortraitPicker.svelte'
  import type { Play } from '../table/shell/play.svelte'
  import NpcEditor from './NpcEditor.svelte'
  import { npcPortrait } from './npc'
  import { newId } from '../table/state.svelte'

  let {
    table,
    link,
    view = $bindable(),
    current = null,
    onChoose,
    onPickHero,
    play,
  }: {
    table: TableState
    link: TableLink
    view: HeroView | null
    /** Герой, которым сейчас играет игрок (для отметки в списке). */
    current?: string | null
    /** Игрок выбрал, кем играть. */
    onPickHero?: () => void
    onChoose?: (id: string) => void
    /** Действия героя от системы (лист показывает их кнопками). */
    play?: Play
  } = $props()

  const actions = $derived(new HeroActions(table, link))
  const me = $derived(table.me)
  const isMaster = $derived(!!me?.isMaster)
  const open = $derived(view && view.screen !== 'list' && view.screen !== 'npc' ? table.character(view.id) : undefined)
  const npcId = $derived(isMaster && view?.screen === 'npc' ? view.id : null)
  const npcName = $derived(npcId ? table.templates.find((t) => t.id === npcId)?.name || 'Новый НПЦ' : '')
  const npcs = $derived(isMaster ? [...table.templates].sort((a, b) => a.name.localeCompare(b.name, 'ru')) : [])
  const readOnly = $derived(!isMaster && !!open?.masterControlled)
  const gearStep = $derived((table.gameSystem?.sheets?.builder?.steps.findIndex((s) => s.component === 'dnd5e.gear') ?? -1) + 1)
  const canBuild = $derived(!readOnly && (isMaster || open?.draft || !gearStep))
  let levelUp = $state(false)
  let resting = $state(false)
  const nextXp = $derived(open?.sheet ? srd.meta.xp[open.sheet.level] : undefined)
  // По SRD хватает опыта; домашнее правило мира требует ещё и долгого отдыха.
  const levelReady = $derived(!!open?.sheet && (open.sheet.levelReady
    || (!table.levelAfterRest && nextXp !== undefined && open.sheet.xp >= nextXp)))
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
  /** Чего не хватает кроме выбора умений: для него своя строка. */
  const blocking = $derived(open?.derived?.issues?.find((i) => open.draft || !i.later))
  let importer: HTMLInputElement
  let confirmDelete = $state<string | null>(null)
  let portrait = $state(false)
  $effect(() => {
    if (open && play) play.requestActs(open.id)
  })
  const summary = $derived(open ? table.heroes.find((h) => h.id === open.id) : undefined)
  const mine = $derived(!!me && open?.owner === me.id)

  // Героя удалили или отдали другому — назад к списку.
  $effect(() => {
    if (view && view.screen !== 'list' && view.screen !== 'npc' && !open) {
      const id = view.id
      // Только что созданный герой ещё в пути — подождём ответа сервера.
      const t = setTimeout(() => {
        if (view && view.screen !== 'list' && view.screen !== 'npc' && view.id === id && !table.character(id)) view = { screen: 'list' }
      }, 2000)
      return () => clearTimeout(t)
    }
  })

  function create(kind: 'blank' | 'random') {
    if (!isMaster && me && table.heroes.some((h) => h.owner === me.id)) {
      return table.flash('У вас уже есть герой. Удалите его, чтобы создать нового.')
    }
    const id = actions.create(kind)
    view = { screen: kind === 'random' ? 'sheet' : 'builder', id }
  }

  async function importFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    if (!isMaster && me && table.heroes.some((h) => h.owner === me.id)) {
      return table.flash('У вас уже есть герой. Удалите его, чтобы загрузить другого.')
    }
    const sheet = await actions.readFile(file)
    if (!sheet) return table.flash('Это не похоже на файл героя.')
    const id = actions.import(sheet)
    view = { screen: 'sheet', id }
  }

  function remove(id: string) {
    link.send({ type: 'deleteCharacter', id })
    confirmDelete = null
    if (view && view.screen !== 'list' && view.id === id) view = { screen: 'list' }
  }

  const ownerName = (owner: string | null) => (owner ? table.playerName(owner) : 'свободен')
  function status(h: { id: string; owner: string | null; draft: boolean; approved: boolean; line: string }) {
    const who = h.owner ? (h.owner === me?.id ? 'ваш герой' : `играет ${ownerName(h.owner)}`) : 'свободен (у мастера)'
    const state = h.draft ? 'черновик' : h.approved ? h.line.split(' · ').slice(1, 2).join('') || h.line || '—' : 'ждёт подтверждения мастера'
    return `${state} · ${who}`
  }
</script>

<input class="hidden" type="file" accept="application/json,.json" bind:this={importer} onchange={importFile} />

<div class="desk">
  <div class="topbar">
    <button class="b sm" onclick={() => (view = null)} title="Вернуться к столу"><Icon name="back" size={14} />К столу</button>
    <span class="crumbs">
      <button class="lnk" onclick={() => (view = { screen: 'list' })}>Герои</button>
      {#if open}<span class="sepc">›</span><b>{open.sheet?.name || open.name || 'Новый герой'}</b>{/if}
      {#if npcId}<span class="sepc">›</span><b>НПЦ: {npcName}</b>{/if}
    </span>
    <span class="sp"></span>
    {#if onPickHero}
      <button class="b sm" onclick={onPickHero}>Выбрать героя</button>
    {:else}
    <button class="b sm" onclick={() => importer.click()}><Icon name="upload" size={14} />Импорт</button>
    <button class="b sm" onclick={() => create('random')}><Icon name="dice" size={14} />Случайный герой</button>
    <button class="b sm primary" onclick={() => create('blank')}><Icon name="plus" size={14} />Новый герой</button>
    {/if}
    {#if isMaster}<button class="b sm" onclick={() => (view = { screen: 'npc', id: newId() })} title="Персонаж мастера без класса и уровней: из бестиария, сюжетный или неполный лист"><Icon name="user" size={14} />Новый НПЦ</button>{/if}
  </div>

  <div class="cols" class:picked={!!open || !!npcId}>
    <div class="heroes">
      {#each table.heroes as h (h.id)}
        {@const full = table.character(h.id)}
        <button class="hrow" class:on={open?.id === h.id} class:cur={h.id === current}
          onclick={() => full && (view = { screen: full.draft ? 'builder' : 'sheet', id: h.id })}>
          <Medallion portrait={h.portrait} color={h.color} name={h.name} {link} size={46} />
          <span class="n">{h.name || 'Без имени'}{#if h.id === current} <span class="tag ok">играю</span>{/if}<small>{status(h)}</small></span>
        </button>
      {:else}
        <p class="wait small">Героев пока нет.</p>
      {/each}
      {#if isMaster}
        <h4 class="sec">НПЦ мастера</h4>
        {#each npcs as n (n.id)}
          <button class="hrow" class:on={npcId === n.id} onclick={() => (view = { screen: 'npc', id: n.id })}>
            <Medallion portrait={npcPortrait(n)} color={n.color} name={n.name} {link} size={46} />
            <span class="n">{n.name}<small>{n.note || 'НПЦ'}{n.npc?.resources?.hp ? ` · хиты ${n.npc.resources.hp.max}` : ''}</small></span>
          </button>
        {:else}
          <p class="wait small">НПЦ пока нет: «Новый НПЦ» вверху.</p>
        {/each}
      {/if}
    </div>

    <div class="stage">
      {#if npcId}
        {#key npcId}<NpcEditor {table} {link} id={npcId} onDeleted={() => (view = { screen: 'list' })} />{/key}
      {:else if open && view?.screen === 'builder' && canBuild}
        <Builder c={open} {table} {link} {actions} onSheet={() => (view = { screen: 'sheet', id: open.id })} />
      {:else if open && (view?.screen === 'sheet' || !canBuild)}
        {#if table.gameSystem?.sheets?.actor}
          <div class="sheet-wrap">
            {#if !open.draft && !readOnly && open.sheet}<OptionsRow c={open} {link} {isMaster} inCombat={table.inCombat} />{/if}
            {#if blocking && canBuild}
              <button class="b sm todo" onclick={() => (actions.edit(open, { step: blocking.step }), (view = { screen: 'builder', id: open.id }))}>Не всё выбрано: {blocking.text} — открыть конструктор</button>
            {/if}
            <SystemSheet record={open as unknown as { id: string; name: string } & Record<string, unknown>} sheets={table.gameSystem.sheets} {link}
              readOnly={readOnly || (open.masterControlled && !table.me?.isMaster)} isMaster={!!table.me?.isMaster} heroes={table.heroes}
              acts={play && !table.gameSystem.sheets.actor.actions?.items ? play.acts(open.id) : undefined} onAct={play ? (a) => play.act(open.id, a) : undefined} effects={play?.effects(open.id)} />
          </div>
        {:else}
          <p class="wait">Система мира не прислала разметку листа.</p>
        {/if}
      {:else if view && view.screen !== 'list'}
        <p class="wait">Герой собирается…</p>
      {:else}
        <p class="wait">{table.heroes.length ? 'Выберите героя слева' : 'Создайте своего героя или доверьтесь кубам'}.</p>
      {/if}
    </div>

    <div class="side">
      {#if open}
        <div class="card"><HeroCard c={open} line={summary?.line} {link} onPortrait={open.sheet && !readOnly ? () => (portrait = true) : undefined} /></div>
        <h4 class="sec">Действия с героем</h4>
        <div class="acts">
          {#if view?.screen === 'builder' && canBuild}
            {#if !open.draft}<button class="b sm" onclick={() => (view = { screen: 'sheet', id: open.id })}><Icon name="scroll" size={14} />Открыть лист</button>{/if}
          {:else if canBuild}
            <button class="b sm" onclick={() => (view = { screen: 'builder', id: open.id })}><Icon name="quill" size={14} />Конструктор</button>
          {/if}
          {#if !open.draft && !readOnly && open.sheet}
            <button class="b sm" class:primary={levelReady} onclick={() => (levelUp = true)} title={!isMaster && !levelReady && nextXp !== undefined && open.sheet.xp >= nextXp ? 'Доступно после долгого отдыха' : 'Повышение уровня'} disabled={open.sheet.level >= 20 || (!isMaster && !levelReady)}>
              <Icon name="star" size={14} />{levelReady ? 'Прокачать героя' : 'Повысить уровень'}
            </button>
            <button class="b sm" onclick={() => (resting = true)} disabled={open.derived.hp === 0}>Отдых</button>
          {/if}
          {#if open.sheet}<button class="b sm" onclick={() => actions.export(open)}><Icon name="download" size={14} />Экспорт</button>{/if}
          {#if !open.approved && !open.draft && isMaster}
            <button class="b sm primary" onclick={() => link.send({ type: 'approveCharacter', id: open.id })}>Подтвердить героя</button>
          {/if}
          {#if !open.approved && !open.draft && !isMaster}
            <span class="tag">Ждёт подтверждения мастера</span>
          {/if}
          {#if isMaster}
            <label class="lbl">Игрок
              <select class="f" value={open.owner ?? ''} onchange={(e) => link.send({ type: 'assignCharacter', id: open.id, owner: (e.currentTarget as HTMLSelectElement).value || null })}>
                <option value="">свободен (у мастера)</option>
                {#each table.roster as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
              </select>
            </label>
          {:else}
            {#if mine && open.id !== current && onChoose && open.approved}
              <button class="b sm primary" onclick={() => onChoose(open.id)}>Играть им</button>
            {/if}
            {#if !open.owner}
              <button class="b sm primary" onclick={() => (link.send({ type: 'claimCharacter', id: open.id }), onChoose?.(open.id))}>Взять себе</button>
            {/if}
            {#if mine && !open.masterControlled}
              <button class="b sm" onclick={() => link.send({ type: 'releaseCharacter', id: open.id })}>Отдать мастеру</button>
            {/if}
          {/if}
          {#if open.masterControlled}<span class="tag">Героем управляет мастер</span>{/if}
          {#if isMaster || !open.masterControlled}
            {#if confirmDelete === open.id}
              <button class="b sm ember" onclick={() => remove(open.id)}>Удалить навсегда</button>
            {:else}
              <button class="b sm" onclick={() => (confirmDelete = open.id)}><Icon name="trash" size={14} />Удалить</button>
            {/if}
          {/if}
        </div>
      {:else if npcId}
        <p class="wait small">НПЦ без владельца: его видит только мастер. Перетащите его из вкладки «Персонажи» на карту — токен получит хиты, КЗ и атаки.</p>
      {:else}
        <p class="wait small">Здесь будет карточка выбранного героя.</p>
      {/if}
    </div>
  </div>
</div>

{#if levelUp && open && !readOnly}
  <LevelUp c={open} {link} afterRest={table.levelAfterRest} singleClass={table.houseRules.singleClass} onClose={() => (levelUp = false)} />
{/if}
{#if resting && open && !readOnly}
  <RestDialog heroes={[open]} {link} onClose={() => (resting = false)} />
{/if}
{#if portrait && open?.sheet && !readOnly}
  <Modal title="Портрет" width={720} onClose={() => (portrait = false)}>
    <PortraitPicker c={open} {table} {link} onPick={(p) => { actions.edit(open, { portrait: p }); portrait = false }} />
  </Modal>
{/if}

<style>
  .hidden { display: none; }
  .desk { position: absolute; inset: 0; z-index: 8; display: flex; flex-direction: column; background: var(--ink); }
  .topbar { display: flex; align-items: center; gap: 8px; padding: 6px 12px; background: #000a; border-bottom: 1px solid var(--line); min-height: 44px; flex: none; }
  .crumbs { display: flex; align-items: center; gap: 6px; color: var(--dim); min-width: 0; }
  .crumbs b { color: var(--text); font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .lnk { background: none; border: 0; color: var(--dim); font: inherit; cursor: pointer; padding: 0; }
  .lnk:hover { color: var(--text); }
  .sepc { color: var(--dim); }
  .sp { flex: 1; }
  .cols { display: grid; grid-template-columns: 280px 1fr 300px; flex: 1; min-height: 0; }
  .cols > div { min-height: 0; overflow: auto; }
  .heroes { border-right: 1px solid var(--line); padding: 8px; }
  .side { border-left: 1px solid var(--line); padding: 10px; background: #0003; }
  .stage { position: relative; }
  .hrow { display: flex; gap: 10px; align-items: center; padding: 8px; border: 1px solid transparent; border-radius: 6px; cursor: pointer; width: 100%; background: none; color: var(--text); text-align: left; font: inherit; }
  .hrow:hover { background: #ffffff0a; }
  .hrow.on { border-color: var(--accent); background: #ff640012; }
  .hrow .n { flex: 1; min-width: 0; font-weight: 600; }
  .hrow small { display: block; color: var(--dim); font-size: 12px; font-weight: normal; }
  .sheet-wrap { height: 100%; overflow-y: auto; max-width: 900px; margin: 0 auto; }
  .todo { margin: 8px; }
  .wait { text-align: center; color: var(--muted); margin-top: 60px; }
  .wait.small { margin-top: 20px; font-size: 13px; }
  h4.sec { margin: 12px 0 6px; font: 600 12px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .6px; }
  .acts { display: flex; flex-direction: column; gap: 4px; }
  .lbl { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--muted); margin-top: 4px; }
  @media (max-width: 1100px) {
    /* Карточка и действия героя — полосой под листом. */
    .cols { grid-template-columns: 220px 1fr; grid-template-rows: minmax(0, 1fr) auto; }
    .heroes { grid-row: 1 / 3; }
    .side { grid-column: 2; display: flex; flex-direction: column; max-height: 38vh; border-left: 0; border-top: 1px solid var(--line); }
    .acts { flex-flow: row wrap; align-items: flex-end; }
    .side .sec { margin-top: 0; }
    .side .card { order: 1; margin-top: 12px; }
    .cols:not(.picked) .side { display: none; }
  }
  @media (max-width: 760px) {
    /* Либо список, либо герой; назад к списку — «Герои» вверху. */
    .cols { grid-template-columns: 1fr; }
    .side { grid-column: 1; }
    .cols.picked .heroes, .cols:not(.picked) .stage { display: none; }
    .topbar .b:not(:first-child) { display: none; }
  }
</style>
