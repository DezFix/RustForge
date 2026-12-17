<!-- Окно «Действия» героя: сверху ход (что осталось, конец хода) и цель,
     ниже вкладки «Всё / Атаки / Заклинания / Предметы», поиск и общий список
     действий системы. Щелчок по кнопке — сделать; строку можно перетащить в хотбар. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { Character } from '../../hero/character'
  import { signed } from '../../hero/srd'
  import { turnLeft } from '../battle'
  import ActionList from '../../sheet/ActionList.svelte'
  import type { TableLink, TableState } from '../state.svelte'
  import { dragSlot, type HotSlot, type Play } from './play.svelte'

  let { c, table, link, play, onRest }: { c: Character; table: TableState; link: TableLink; play: Play; onRest: () => void } = $props()

  const d = $derived(c.derived)
  const sc = $derived(d.spellcasting)
  const token = $derived(play.tokenOf(c.id))
  const readOnly = $derived(c.masterControlled && !table.me?.isMaster)
  const target = $derived(play.ui.targets.map((id) => table.tokens.find((t) => t.id === id)).find((t) => t && t.id !== token?.id))
  const movement = $derived(table.movement && table.movement.token === token?.id ? table.movement : null)
  const myTurn = $derived(!!token && table.combat?.turn === token.id)

  type Tab = 'all' | 'attack' | 'spell' | 'item'
  const TABS: { id: Tab; label: string }[] = [
    { id: 'all', label: 'Всё' },
    { id: 'attack', label: 'Бой' },
    { id: 'spell', label: 'Заклинания' },
    { id: 'item', label: 'Предметы' },
  ]
  let tab = $state<Tab>('all')
  let query = $state('')
  let ready = $state(false)

  const inFight = $derived(!!token && !!table.combat?.order.some((x) => x.token === token.id))
  /** Спящий от «Сна» в 5 фт: только тогда есть смысл «Растолкать». */
  const sleeperNear = $derived(!!token && table.tokens.some((o) => {
    if (o.id === token.id) return false
    const asleep = (o.effects ?? []).some((e) => (e.condition === 'unconscious' || e.condition === 'incapacitated') && e.source
      && table.tokens.find((s) => s.id === e.source)?.concentration?.spell === 'Сон')
    const gap = (a: number, as: number, b: number, bs: number) => Math.max(0, Math.max(a, b) - Math.min(a + as, b + bs))
    return asleep && gap(token.col, token.size || 1, o.col, o.size || 1) <= 0 && gap(token.row, token.size || 1, o.row, o.size || 1) <= 0
  }))
  /** Что нельзя сделать из-за потраченного ресурса хода — гаснет сразу, с причиной. */
  function gate<T extends { cost?: string | null; unavailable?: string | null }>(a: T): T {
    if (a.unavailable || !inFight || !a.cost || a.cost === 'movement') return a
    if (!myTurn) return a.cost === 'reaction' || table.me?.isMaster ? a : { ...a, unavailable: 'Сейчас не ваш ход' }
    const r = table.combat?.resources.find((x) => x.id === a.cost)
    return r && r.left <= 0 ? { ...a, unavailable: `Нет ресурса «${r.label}»: уже потрачен в этом ходу` } : a
  }
  const acts = $derived(play.acts(c.id).filter((a) => !a.id.startsWith('wake:') || sleeperNear).map(gate))
  const count = (t: Tab) => (t === 'all' ? acts.length : acts.filter((a) => a.group === t).length)
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase()
    return acts.filter((a) =>
      (tab === 'all' || a.group === tab)
      && (!ready || !a.unavailable)
      && (!q || a.name.toLowerCase().includes(q) || a.detail.toLowerCase().includes(q)))
  })

  function run(s: HotSlot) {
    if (!readOnly) play.run(s)
  }
</script>

<div class="acts">
  <div class="turn">
    {#if myTurn && table.combat?.resources.length}
      <span class="left">Ваш ход · осталось: <b>{turnLeft(table.combat.resources) || 'ничего'}</b></span>
    {:else if movement}
      <span class="left">Перемещение: <b>{movement.remaining}</b> из {movement.limit} фт</span>
    {:else}
      <span class="left dim">{table.inCombat ? 'Сейчас не ваш ход' : 'Вне боя'}</span>
      {#if inFight && table.me?.isMaster}<span class="off" title="Мастер может действовать за существо не в его ход: в хронике будет пометка">вне хода</span>{/if}
    {/if}
    {#if myTurn && !readOnly}
      <button class="b sm ember" onclick={() => link.send({ type: 'nextTurn' })}>Конец хода</button>
    {/if}
  </div>

  <div class="tgt">
    {#if !token}<span class="dim">Героя нет на этой сцене: атаки и заклинания с целью недоступны.</span>
    {:else if target}<Icon name="target" size={14} /> Цель: <b>{target.name}</b>
    {:else}<Icon name="target" size={14} /><span class="dim">Цель не выбрана: атака попросит щёлкнуть по токену (клавиша Y).</span>{/if}
  </div>

  {#if token?.concentration}
    <div class="focus">
      <Icon name="sparkle" size={14} /><span>Концентрация: <b>{token.concentration.spell}</b></span>
      {#if !readOnly}<button class="b sm ghost" onclick={() => link.send({ type: 'battle', action: { kind: 'endConcentration', token: token.id } })}>Прервать</button>{/if}
    </div>
  {/if}

  <div class="tabs" role="tablist">
    {#each TABS as t (t.id)}
      {@const n = count(t.id)}
      {#if t.id === 'all' || n}
        <button role="tab" class:on={tab === t.id} aria-selected={tab === t.id} onclick={() => (tab = t.id)}>{t.label}<small>{n}</small></button>
      {/if}
    {/each}
  </div>
  <div class="find">
    <input class="f" placeholder="Найти действие" bind:value={query} aria-label="Найти действие" />
    <label title="Скрыть то, что сейчас нельзя сделать"><input type="checkbox" bind:checked={ready} /> доступные</label>
  </div>
  {#if tab === 'spell' && sc}<p class="sc dim">СЛ {sc.dc} · атака заклинанием {signed(sc.attack)}</p>{/if}

  {#if shown.length}
    <ActionList actor={c.id} acts={shown} groups={play.layout?.actions?.groups ?? []} {readOnly} by={tab === 'spell' ? 'circle' : 'cost'}
      onUse={(a) => play.act(c.id, a)} />
  {:else}
    <p class="empty dim">{query ? 'Ничего не нашлось.' : 'Здесь пусто.'}</p>
  {/if}

  <div class="row">
    <button class="b sm" disabled={readOnly || table.inCombat} onclick={onRest} title={table.inCombat ? 'Во время боя отдыхать нельзя' : ''}>Отдых</button>
    <button class="b sm ghost" draggable="true" ondragstart={(e) => dragSlot(e, { kind: 'roll', hero: c.id, roll: { kind: 'initiative' }, name: 'Инициатива' })}
      disabled={readOnly} onclick={() => run({ kind: 'roll', hero: c.id, roll: { kind: 'initiative' }, name: 'Инициатива' })}>Инициатива</button>
    <span class="hint dim">строки можно перетащить в хотбар</span>
  </div>
</div>

<style>
  .acts { padding: 8px 10px 12px; display: flex; flex-direction: column; gap: 6px; }
  .turn { display: flex; align-items: center; gap: 6px; font-size: 12.5px; }
  .turn .left { flex: 1; }
  .off { font-size: 11px; color: #e7b36a; border: 1px solid #e7b36a66; border-radius: 3px; padding: 0 5px; }
  .tgt { padding: 4px 6px; border: 1px solid var(--line); border-radius: 4px; background: #0004; font-size: 12.5px; display: flex; gap: 6px; align-items: center; }
  .focus { display: flex; align-items: center; gap: 6px; padding: 4px 6px; border: 1px solid #b49ae666; border-radius: 4px; background: #b49ae612; font-size: 12.5px; }
  .focus span { flex: 1; }
  .tabs { display: flex; gap: 2px; border-bottom: 1px solid var(--line); }
  .tabs button { background: none; border: 0; border-bottom: 2px solid transparent; color: var(--muted); padding: 5px 8px; font: 500 12.5px var(--sans); cursor: pointer; display: flex; gap: 4px; align-items: baseline; }
  .tabs button small { color: var(--dim); font-size: 10.5px; }
  .tabs button.on { color: var(--brass); border-bottom-color: var(--brass); }
  .find { display: flex; gap: 8px; align-items: center; }
  .find .f { flex: 1; }
  .find label { font-size: 12px; color: var(--muted); display: flex; gap: 4px; align-items: center; white-space: nowrap; }
  .sc { margin: 0; font-size: 12px; }
  .row { display: flex; gap: 4px; flex-wrap: wrap; align-items: center; margin-top: 4px; }
  .hint { font-size: 11px; margin-left: auto; }
  .empty { font-size: 12.5px; margin: 8px 0; }
  .dim { color: var(--dim); }
</style>
