<script lang="ts">
  import DicePicker from './DicePicker.svelte'
  import Icon from '../ui/Icon.svelte'
  import type { TableLink } from './state.svelte'
  import { toAudience, type AudienceChoice } from './audience'
  import { emptyPool, formulaOf, poolSize, summaryOf } from './dicePool'

  let { link, audience }: { link: TableLink; audience: AudienceChoice } = $props()

  let pool = $state(emptyPool())
  const total = $derived(poolSize(pool))

  function clear() {
    pool = emptyPool()
  }
  function roll() {
    const formula = formulaOf(pool)
    if (!formula) return
    link.send({ type: 'roll', formula, label: null, audience: toAudience(audience) })
    clear()
  }

  const modeText = $derived(audience.mode === 'public' ? 'всем' : audience.mode === 'master' ? 'тайно' : 'шёпотом')
</script>

<div class="tray glass">
  <DicePicker bind:pool />
  <div class="row">
    <span class="sum" class:empty={!total}>{total ? summaryOf(pool) : 'Щёлкните по кубикам'}</span>
    {#if total || pool.mod}<button type="button" class="b sm ghost sq" onclick={clear} title="Сбросить набор" aria-label="Сбросить набор"><Icon name="close" size={13} /></button>{/if}
    <button type="button" class="b primary" disabled={!total} onclick={roll}>Бросить</button>
    <span class="mode">{modeText}</span>
  </div>
</div>

<style>
  .tray { display: flex; flex-direction: column; gap: 6px; padding: 6px 8px; margin: 0 6px 6px; }
  .row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .sum { flex: 1; min-width: 0; font-size: 13px; color: var(--brass-hi); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sum.empty { color: var(--dim); font-style: italic; }
  .mode { font-size: 11px; color: var(--dim); }
</style>
