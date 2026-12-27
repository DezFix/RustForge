<!-- Запертый сундук или дверь глазами игрока: вскрыть, выбить, осмотреть.
     Сложность знает только мастер, итог приходит в летопись. -->
<script lang="ts">
  import type { Lock } from '../protocol/dnd5e/Lock'
  import type { LockTarget } from '../protocol/dnd5e/LockTarget'
  import type { LockTry } from '../protocol/dnd5e/LockTry'
  import type { Character } from '../hero/character'
  import { nearest } from './data'
  import type { TableLink, TableState } from '../table/state.svelte'

  let { target, lock, hero: given, at, table, link, onClose }: {
    target: LockTarget; lock?: Lock; table: TableState; link: TableLink; onClose?: () => void
    /** Герой уже выбран в окне сундука. */
    hero?: Character
    /** Где замок: по умолчанию за него берётся ближайший герой. */
    at?: { x: number; y: number }
  } = $props()

  const heroes = $derived(table.characters.filter((c) => !c.draft && c.sheet && (table.me?.isMaster || c.owner === table.me?.id)))
  let pick = $state('')
  const hero = $derived(given ?? heroes.find((h) => h.id === pick) ?? (at && nearest(table, heroes, at.x, at.y)) ?? heroes[0])
  const tools = $derived(!!hero?.sheet.inventory.some((i) => i.item === 'thieves-tools' && i.qty > 0))
  const act = (attempt: LockTry) => hero && link.send({ type: 'tryLock', target, hero: hero.id, attempt })
</script>

{#if !given && heroes.length > 1}
  <select class="f" aria-label="Кто возится с замком" value={hero?.id} onchange={(e) => (pick = e.currentTarget.value)}>
    {#each heroes as h (h.id)}<option value={h.id}>{h.sheet.name}</option>{/each}
  </select>
{/if}
{#if hero}
  <p>Заперто. {tools ? `У героя «${hero.sheet.name}» есть воровские инструменты.` : 'Без воровских инструментов замок не вскрыть.'}</p>
  {#if lock?.found}<p class="warn">В замке отравленная игла: она ударит того, кто откроет его не ключом.</p>{/if}
  <div class="row">
    <button class="b primary" disabled={!tools} title={tools ? 'Проверка Ловкости с воровскими инструментами' : 'Нужны воровские инструменты'} onclick={() => act('pick')}>Вскрыть · Ловкость рук</button>
    <button class="b" title="Проверка Силы; ломик даёт преимущество" onclick={() => act('break')}>Выбить · Атлетика</button>
    {#if lock?.found}
      <button class="b" title="Проверка Ловкости; провал — игла ударит" onclick={() => act('disarm')}>Обезвредить иглу</button>
    {:else}
      <button class="b" title="Проверка Восприятия: нет ли ловушки" onclick={() => act('look')}>Осмотреть замок</button>
    {/if}
    {#if onClose}<button class="b ghost" onclick={onClose}>Отойти</button>{/if}
  </div>
  {#if table.inCombat}<p class="dim">В бою каждая попытка стоит действия.</p>{/if}
{:else}<p class="dim">Для этого нужен готовый герой.</p>{/if}

<style>
  p { margin: 0 0 8px; font-size: 13px; }
  .row { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 8px; }
  .dim { color: var(--dim); font-size: 12px; }
  .warn { color: #ffb09c; }
  select { margin-bottom: 8px; }
</style>
