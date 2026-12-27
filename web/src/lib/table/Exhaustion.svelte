<!-- Истощение мастеру: «−», «2 / 6», «+» и что даёт уровень. -->
<script lang="ts">
  import type { Token } from '../protocol/Token'
  import { exhaustionOf, exhaustionText, setExhaustion } from './combat'
  import type { TableLink } from './state.svelte'

  let { token, link }: { token: Token; link: TableLink } = $props()
  const level = $derived(exhaustionOf(token))
</script>

<div class="ex" role="group" aria-label="Истощение">
  <b>Истощение</b>
  <button class="b sm" disabled={level === 0} aria-label="Меньше истощения" onclick={() => setExhaustion(link, token, level - 1)}>−</button>
  <b class="n">{level} / 6</b>
  <button class="b sm" disabled={level === 6} aria-label="Больше истощения" onclick={() => setExhaustion(link, token, level + 1)}>+</button>
  <small>{exhaustionText(level)}</small>
</div>

<style>
  .ex { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; font: 13px var(--sans); }
  .n { min-width: 34px; text-align: center; }
  small { color: var(--muted); font-size: 12px; }
</style>
