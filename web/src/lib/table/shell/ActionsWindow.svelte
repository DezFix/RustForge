<!-- Окно «Действия» героя: общий список действий системы и действия хода.
     Щелчок — сделать (атака бьёт выбранную цель или просит выбрать её на карте,
     заклинание с областью ставит шаблон). Любую строку можно перетащить в хотбар. -->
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

  function run(s: HotSlot) {
    if (!readOnly) play.run(s)
  }
</script>

<div class="acts">
  <div class="tgt">
    {#if !token}<span class="dim">Героя нет на этой сцене — атаки и заклинания с целью недоступны, пока его токен не поставят на карту.</span>
    {:else if target}<Icon name="target" size={14} /> Цель: <b>{target.name}</b>
    {:else}<span class="dim">Цель не выбрана: атака попросит щёлкнуть по токену. Цель — клавиша Y или кнопка в HUD.</span>{/if}
  </div>

  {#if sc}<p class="sc dim">Заклинания: СЛ {sc.dc} · атака {signed(sc.attack)}</p>{/if}
  {#if token?.concentration}
    <div class="focus">
      <Icon name="sparkle" size={14} /><span>Концентрация: <b>{token.concentration.spell}</b></span>
      {#if !readOnly}<button class="b sm ghost" onclick={() => link.send({ type: 'battle', action: { kind: 'endConcentration', token: token.id } })}>Прервать</button>{/if}
    </div>
  {/if}
  <ActionList actor={c.id} acts={play.acts(c.id)} groups={play.layout?.actions?.groups ?? []} {readOnly} onUse={(a) => play.act(c.id, a)} />

  <h5>Ход</h5>
  {#if myTurn && table.combat?.resources.length}
    <p class="left">Осталось: <b>{turnLeft(table.combat.resources) || 'ничего'}</b></p>
  {:else if movement}
    <p class="left">Перемещение: <b>{movement.remaining}</b> из {movement.limit} фт</p>
  {/if}
  <div class="row">
    {#if myTurn && !readOnly}
      <button class="b sm ember" onclick={() => link.send({ type: 'nextTurn' })}>Конец хода</button>
    {/if}
    <button class="b sm" disabled={readOnly || table.inCombat} onclick={onRest} title={table.inCombat ? 'Во время боя отдыхать нельзя' : ''}>Отдых</button>
    <button class="b sm ghost" draggable="true" ondragstart={(e) => dragSlot(e, { kind: 'roll', hero: c.id, roll: { kind: 'initiative' }, name: 'Инициатива' })}
      disabled={readOnly} onclick={() => run({ kind: 'roll', hero: c.id, roll: { kind: 'initiative' }, name: 'Инициатива' })}>Инициатива</button>
  </div>
  <p class="hint dim">Строки можно перетащить в хотбар внизу экрана.</p>
</div>

<style>
  .acts { padding: 8px 10px 12px; }
  .tgt { padding: 4px 6px; border: 1px solid var(--line); border-radius: 4px; background: #0004; font-size: 12.5px; display: flex; gap: 6px; align-items: center; }
  h5 { margin: 10px 0 2px; font: 600 12px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; display: flex; justify-content: space-between; }
  .sc { margin: 8px 0 0; font-size: 12px; }
  .focus { display: flex; align-items: center; gap: 6px; margin-top: 6px; padding: 4px 6px; border: 1px solid #b49ae666; border-radius: 4px; background: #b49ae612; font-size: 12.5px; }
  .focus span { flex: 1; }
  .row { display: flex; gap: 4px; flex-wrap: wrap; }
  .left { margin: 2px 0 6px; font-size: 12.5px; }
  .hint { font-size: 11.5px; margin: 8px 0 0; }
  .dim { color: var(--dim); }
</style>
