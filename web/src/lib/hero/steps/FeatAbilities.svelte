<!-- Прибавка характеристик черты: очки распределяются кнопками. -->
<script lang="ts">
  import type { Feat } from '../../protocol/dnd5e/Feat'
  import { ABILITIES, abilityShort } from '../srd'

  let { feat, value, onChange }: { feat: Feat; value: number[]; onChange: (v: number[]) => void } = $props()
  const used = $derived(value.reduce((a, b) => a + b, 0))

  function add(i: number, d: number) {
    const next = [...value]
    next[i] = Math.max(0, next[i] + d)
    onChange(next)
  }
</script>

{#if feat.abilityPoints > 0}
  <div class="row">
    <span class="dim small">+{feat.abilityPoints - used} из {feat.abilityPoints}:</span>
    {#each ABILITIES as a, i (a)}
      {#if feat.abilities.includes(a)}
        <span class="ab" class:on={value[i] > 0}>
          <button class="pm" disabled={value[i] === 0} onclick={() => add(i, -1)} aria-label="меньше">−</button>
          {abilityShort(a)}{value[i] ? ` +${value[i]}` : ''}
          <button class="pm" disabled={used >= feat.abilityPoints} onclick={() => add(i, 1)} aria-label="больше">+</button>
        </span>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-top: 8px; }
  .ab { display: inline-flex; align-items: center; gap: 4px; padding: 2px 4px; border: 1px solid var(--seam2); border-radius: 12px; font: 13px var(--serif); color: var(--muted); }
  .ab.on { border-color: var(--brass); color: var(--brass-hi); }
  .pm { width: 20px; height: 20px; border-radius: 50%; border: 0; background: #2c2a28; color: var(--text); cursor: pointer; line-height: 1; }
  .pm:disabled { opacity: .3; cursor: default; }
</style>
