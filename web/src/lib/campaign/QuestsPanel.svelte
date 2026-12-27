<!-- Задания в журнале: мастеру — список, щелчок открывает окно задания;
     игроку — открытые цели и награда, если о ней известно. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Quest } from '../protocol/Quest'
  import { newId, type TableLink, type TableState } from '../table/state.svelte'

  let { table, link, isMaster, onOpen }: { table: TableState; link: TableLink; isMaster: boolean; onOpen: (id: string) => void } = $props()

  const order = (list: Quest[]) => [...list].sort((a, b) => Number(a.done) - Number(b.done))
  const quests = $derived(order(table.quests))
  const known = (q: Quest) => q.rewardOpen || q.goals.some((g) => g.open)

  function create() {
    const id = newId()
    link.send({ type: 'saveQuest', id, quest: { name: 'Новое задание', goals: [], reward: null, rewardOpen: false, done: false } })
    onOpen(id)
  }
</script>

{#if isMaster}<button class="b sm new" onclick={create}><Icon name="plus" size={13} />Новое задание</button>{/if}
{#each quests as q (q.id)}
  {#if isMaster}
    <button class="q lnk" onclick={() => onOpen(q.id)}>
      <span class="hd"><b translate="no" class:done={q.done}>{q.name}</b>{#if q.done}<span class="tag ok">выполнено</span>{:else if !known(q)}<span class="tag">скрыто</span>{/if}</span>
      <small>{q.goals.length ? `цели: ${q.goals.filter((g) => g.done).length} из ${q.goals.length}` : 'целей пока нет'}{q.rewardText ? ` · ${q.rewardText}` : ''}</small>
    </button>
  {:else}
    <div class="q">
      <span class="hd"><b translate="no">{q.name}</b>{#if q.done}<span class="tag ok">выполнено</span>{/if}</span>
      {#each q.goals as g (g.id)}<div translate="no" class:done={g.done}>{g.done ? '✓' : '○'} {g.text}</div>{/each}
      {#if q.rewardText}<div class="rw">Награда: {q.rewardText}</div>{/if}
    </div>
  {/if}
{:else}<p class="none">{isMaster ? 'Заданий пока нет.' : 'Мастер пока не давал заданий.'}</p>{/each}

<style>
  .new { width: 100%; margin-bottom: 6px; }
  .q { display: block; width: 100%; padding: 7px 8px; border: 0; border-bottom: 1px solid var(--line); background: none; color: var(--text); font: 13.5px/1.45 var(--sans); text-align: left; }
  .lnk { cursor: pointer; }
  .lnk:hover { background: #ffffff10; }
  .hd { display: flex; align-items: center; gap: 8px; }
  .hd b { flex: 1; font: 600 15px var(--serif); color: var(--brass-hi, #e6cf9c); }
  small, .rw { color: var(--muted); font-size: 12px; }
  .done { text-decoration: line-through; color: var(--dim); }
  .none { color: var(--dim); text-align: center; margin: 20px 0; }
</style>
