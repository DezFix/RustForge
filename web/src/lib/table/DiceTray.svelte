<script lang="ts">
  import Die from './Die.svelte'
  import type { TableLink } from './state.svelte'
  import { toAudience, type AudienceChoice } from './audience'

  let { link, audience }: { link: TableLink; audience: AudienceChoice } = $props()

  let formula = $state('2d20kh1+5')
  const DICE = [4, 6, 8, 10, 12, 20, 100]

  function roll(f: string) {
    if (!f.trim()) return
    link.send({ type: 'roll', formula: f, label: null, audience: toAudience(audience) })
  }

  function submit(e: SubmitEvent) {
    e.preventDefault()
    roll(formula)
  }

  const modeText = $derived(audience.mode === 'public' ? 'всем' : audience.mode === 'master' ? 'тайно' : 'шёпотом')
</script>

<form class="tray glass" onsubmit={submit}>
  {#each DICE as d (d)}
    <button type="button" class="die" class:d20={d === 20} onclick={() => roll(`1d${d}`)} title="Бросить 1d{d}">
      <Die sides={d} size={30} color={d === 20 ? '#f0d388' : '#9c8a70'} />
      <span>d{d}</span>
    </button>
  {/each}
  <span class="sep"></span>
  <input class="f formula" bind:value={formula} aria-label="Формула" />
  <button class="b gold">Бросить</button>
  <span class="mode">{modeText}</span>
</form>

<style>
  .tray { position: absolute; left: 16px; bottom: 16px; z-index: 3; display: flex; align-items: center; gap: 4px; padding: 7px 10px; }
  .die { display: flex; flex-direction: column; align-items: center; gap: 0; background: none; border: 0; cursor: pointer; color: var(--muted); font-size: 10px; padding: 0 2px; }
  .die:hover { color: var(--brass-hi); }
  .die:hover :global(svg) { filter: drop-shadow(0 0 6px rgba(240, 180, 80, .7)); }
  .die.d20 { color: var(--brass-hi); }
  .sep { width: 1px; height: 38px; background: var(--seam); margin: 0 6px; }
  .formula { width: 130px; font-family: var(--mono); color: var(--brass-hi); }
  .mode { font-size: 11px; color: var(--dim); margin-left: 4px; }
  :global(.glass) { background: rgba(16, 12, 9, .92); border: 1px solid var(--seam); border-radius: 6px; box-shadow: 0 0 0 1px #000, 0 8px 24px rgba(0, 0, 0, .7); }
</style>
