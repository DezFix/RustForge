<!-- Кубики кнопками: щелчок добавляет кость, правый щелчок или «−» убирает,
     рядом модификатор и преимущество. Формул человек не пишет. -->
<script lang="ts">
  import Die from './Die.svelte'
  import Icon from '../ui/Icon.svelte'
  import { DICE, MAX_MOD, MAX_POOL, canEdge, poolSize, type DicePool } from './dicePool'

  let { pool = $bindable(), onchange }: { pool: DicePool; onchange?: () => void } = $props()

  const edgeable = $derived(canEdge(pool))

  function change(next: Partial<DicePool>) {
    const p = { ...pool, ...next }
    pool = canEdge(p) ? p : { ...p, edge: 'none' }
    onchange?.()
  }
  function add(d: number) {
    if (poolSize(pool) < MAX_POOL) change({ dice: { ...pool.dice, [d]: (pool.dice[d] ?? 0) + 1 } })
  }
  function remove(d: number) {
    if (pool.dice[d]) change({ dice: { ...pool.dice, [d]: pool.dice[d] - 1 } })
  }
  const shift = (n: number) => change({ mod: Math.max(-MAX_MOD, Math.min(MAX_MOD, pool.mod + n)) })
  const edge = (e: 'adv' | 'dis') => change({ edge: pool.edge === e ? 'none' : e })
</script>

<div class="dice" role="group" aria-label="Кубики: щелчок — добавить, правый щелчок — убрать">
  {#each DICE as d (d)}
    <span class="cell">
      <button type="button" class="die" class:d20={d === 20} class:picked={!!pool.dice[d]}
        onclick={() => add(d)} oncontextmenu={(e) => { e.preventDefault(); remove(d) }}
        title="Щелчок — добавить к{d}, правый щелчок — убрать" aria-label="Добавить к{d}">
        <Die sides={d} size={30} color={pool.dice[d] ? '#f0d388' : d === 20 ? '#e6cf9c' : '#9d958d'} />
        <span>к{d}</span>
      </button>
      {#if pool.dice[d]}
        <button type="button" class="count" onclick={() => remove(d)} title="Убрать один к{d}" aria-label="Убрать один к{d}, сейчас {pool.dice[d]}">{pool.dice[d]}</button>
      {/if}
    </span>
  {/each}
</div>
<div class="row">
  <div class="mod" role="group" aria-label="Модификатор">
    <button type="button" class="b sm sq" onclick={() => shift(-1)} title="Модификатор −1" aria-label="Модификатор −1"><Icon name="minus" size={13} /></button>
    <span class="mv" title="Модификатор">{pool.mod > 0 ? `+${pool.mod}` : pool.mod < 0 ? `−${-pool.mod}` : '±0'}</span>
    <button type="button" class="b sm sq" onclick={() => shift(1)} title="Модификатор +1" aria-label="Модификатор +1"><Icon name="plus" size={13} /></button>
  </div>
  <div class="edge" role="group" aria-label="Преимущество у к20">
    <button type="button" class="b sm" class:on={pool.edge === 'adv'} disabled={!edgeable} onclick={() => edge('adv')}
      title={edgeable ? 'Преимущество: два к20, берётся больший' : 'Добавьте один к20'}>Преим.</button>
    <button type="button" class="b sm" class:on={pool.edge === 'dis'} disabled={!edgeable} onclick={() => edge('dis')}
      title={edgeable ? 'Помеха: два к20, берётся меньший' : 'Добавьте один к20'}>Помеха</button>
  </div>
</div>

<style>
  .dice { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; }
  .cell { position: relative; display: inline-flex; }
  .die { display: flex; flex-direction: column; align-items: center; gap: 0; background: none; border: 0; cursor: pointer; color: var(--muted); font-size: 10px; padding: 0 2px; }
  .die:hover { color: var(--brass-hi); }
  .die:hover :global(svg) { filter: drop-shadow(0 0 6px rgba(240, 180, 80, .7)); }
  .die.d20, .die.picked { color: var(--brass-hi); }
  .count { position: absolute; top: -4px; right: -4px; min-width: 16px; height: 16px; padding: 0 3px; border: 0; border-radius: 8px; background: #c9473b; color: #fff; font: 700 10px/16px var(--sans); text-align: center; cursor: pointer; }
  .row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .mod { display: flex; align-items: center; gap: 4px; }
  .mv { min-width: 30px; text-align: center; font: 600 13px var(--mono); color: var(--brass-hi); }
  .edge { display: flex; gap: 4px; margin-left: auto; }
</style>
