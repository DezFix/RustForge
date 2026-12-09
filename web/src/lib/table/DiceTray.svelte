<script lang="ts">
  import Die from './Die.svelte'
  import Icon from '../ui/Icon.svelte'
  import type { TableLink } from './state.svelte'
  import { toAudience, type AudienceChoice } from './audience'

  let { link, audience }: { link: TableLink; audience: AudienceChoice } = $props()

  const DICE = [4, 6, 8, 10, 12, 20, 100]
  const MAX_DICE = 20
  const MAX_MOD = 30

  /** Набор без формул: сколько кубиков каждой грани, модификатор, преимущество у d20. */
  let pool = $state<Record<number, number>>({})
  let mod = $state(0)
  let edge = $state<'none' | 'adv' | 'dis'>('none')

  const total = $derived(DICE.reduce((n, d) => n + (pool[d] ?? 0), 0))
  /** Преимущество и помеха — только у одиночного d20. */
  const canEdge = $derived(pool[20] === 1)
  $effect(() => {
    if (!canEdge) edge = 'none'
  })

  function add(d: number) {
    if (total >= MAX_DICE) return
    pool[d] = (pool[d] ?? 0) + 1
  }
  function remove(d: number, e: MouseEvent) {
    e.preventDefault()
    if (pool[d]) pool[d] -= 1
  }
  function clear() {
    pool = {}
    mod = 0
    edge = 'none'
  }

  /** Что уйдёт на сервер: «2d6+1d20+3», у d20 с преимуществом — «2d20kh1». */
  const formula = $derived.by(() => {
    const parts = DICE.filter((d) => pool[d]).map((d) =>
      d === 20 && edge !== 'none' ? `2d20${edge === 'adv' ? 'kh1' : 'kl1'}` : `${pool[d]}d${d}`,
    )
    if (!parts.length) return ''
    return parts.join('+') + (mod ? (mod > 0 ? `+${mod}` : `${mod}`) : '')
  })
  /** То же словами для игрока: «2к6 + к20 (преим.) + 3». */
  const summary = $derived.by(() => {
    const parts = DICE.filter((d) => pool[d]).map((d) => {
      const n = pool[d] ?? 0
      const name = `${n > 1 ? n : ''}к${d}`
      return d === 20 && edge !== 'none' ? `${name} (${edge === 'adv' ? 'преим.' : 'помеха'})` : name
    })
    if (mod) parts.push(mod > 0 ? `+ ${mod}` : `− ${-mod}`)
    return parts.join(' + ').replaceAll('+ +', '+').replaceAll('+ −', '−')
  })

  function roll() {
    if (!formula) return
    link.send({ type: 'roll', formula, label: null, audience: toAudience(audience) })
    clear()
  }

  const modeText = $derived(audience.mode === 'public' ? 'всем' : audience.mode === 'master' ? 'тайно' : 'шёпотом')
</script>

<div class="tray glass">
  <div class="dice" role="group" aria-label="Кубики: щелчок — добавить, правый щелчок — убрать">
    {#each DICE as d (d)}
      <button type="button" class="die" class:d20={d === 20} class:picked={!!pool[d]}
        onclick={() => add(d)} oncontextmenu={(e) => remove(d, e)}
        title="Щелчок — добавить к{d}, правый щелчок — убрать" aria-label="Добавить к{d}">
        <Die sides={d} size={30} color={pool[d] ? '#f0d388' : d === 20 ? '#e6cf9c' : '#9d958d'} />
        <span>d{d}</span>
        {#if pool[d]}<b class="count">{pool[d]}</b>{/if}
      </button>
    {/each}
  </div>
  <div class="row">
    <div class="mod" role="group" aria-label="Модификатор">
      <button type="button" class="b sm sq" onclick={() => (mod = Math.max(-MAX_MOD, mod - 1))} title="Модификатор −1" aria-label="Модификатор −1"><Icon name="minus" size={13} /></button>
      <span class="mv" title="Модификатор">{mod > 0 ? `+${mod}` : mod < 0 ? `−${-mod}` : '±0'}</span>
      <button type="button" class="b sm sq" onclick={() => (mod = Math.min(MAX_MOD, mod + 1))} title="Модификатор +1" aria-label="Модификатор +1"><Icon name="plus" size={13} /></button>
    </div>
    <div class="edge" role="group" aria-label="Преимущество у к20">
      <button type="button" class="b sm" class:on={edge === 'adv'} disabled={!canEdge} onclick={() => (edge = edge === 'adv' ? 'none' : 'adv')}
        title={canEdge ? 'Преимущество: два к20, берётся больший' : 'Добавьте один к20'}>Преим.</button>
      <button type="button" class="b sm" class:on={edge === 'dis'} disabled={!canEdge} onclick={() => (edge = edge === 'dis' ? 'none' : 'dis')}
        title={canEdge ? 'Помеха: два к20, берётся меньший' : 'Добавьте один к20'}>Помеха</button>
    </div>
  </div>
  <div class="row">
    <span class="sum" class:empty={!total}>{total ? summary : 'Щёлкните по кубикам'}</span>
    {#if total || mod}<button type="button" class="b sm ghost sq" onclick={clear} title="Сбросить набор" aria-label="Сбросить набор"><Icon name="close" size={13} /></button>{/if}
    <button type="button" class="b gold" disabled={!total} onclick={roll}>Бросить</button>
    <span class="mode">{modeText}</span>
  </div>
</div>

<style>
  .tray { display: flex; flex-direction: column; gap: 6px; padding: 6px 8px; margin: 0 6px 6px; }
  .dice { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; }
  .die { position: relative; display: flex; flex-direction: column; align-items: center; gap: 0; background: none; border: 0; cursor: pointer; color: var(--muted); font-size: 10px; padding: 0 2px; }
  .die:hover { color: var(--brass-hi); }
  .die:hover :global(svg) { filter: drop-shadow(0 0 6px rgba(240, 180, 80, .7)); }
  .die.d20, .die.picked { color: var(--brass-hi); }
  .count { position: absolute; top: -4px; right: -4px; min-width: 16px; height: 16px; padding: 0 3px; border-radius: 8px; background: #c9473b; color: #fff; font: 700 10px/16px var(--sans); text-align: center; }
  .row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .mod { display: flex; align-items: center; gap: 4px; }
  .mv { min-width: 30px; text-align: center; font: 600 13px var(--mono); color: var(--brass-hi); }
  .edge { display: flex; gap: 4px; margin-left: auto; }
  .edge .on { border-color: var(--accent); color: #fff; }
  .sum { flex: 1; min-width: 0; font-size: 13px; color: var(--brass-hi); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sum.empty { color: var(--dim); font-style: italic; }
  .mode { font-size: 11px; color: var(--dim); }
  :global(.glass) { background: rgba(16, 12, 9, .92); border: 1px solid var(--seam); border-radius: 6px; box-shadow: 0 0 0 1px #000, 0 8px 24px rgba(0, 0, 0, .7); }
</style>
