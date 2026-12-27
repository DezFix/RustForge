<!-- Легендарные действия существа (макет legendary-actions.html): запас точками и
     список; на карточке после чужого хода (`onpick`) — с кнопками. -->
<script lang="ts">
  import type { LegendaryAct } from '../protocol/dnd5e/LegendaryAct'
  import type { LegendaryInfo } from '../protocol/dnd5e/LegendaryInfo'

  let { info, onpick }: { info: LegendaryInfo; onpick?: (act: LegendaryAct, attack?: string) => void } = $props()
</script>

{#each info.actions as a (a.name)}
  {@const off = !!info.blocked || !!a.refusal}
  <div class="act" class:off>
    <div title={a.text}>{a.name}<small>{a.refusal ?? a.brief}</small></div>
    {#if onpick}
      {#if a.strikes.length > 1}
        <span class="ways">{#each a.strikes as s (s)}<button class="b sm" disabled={off} onclick={() => onpick(a, s)}>{s}</button>{/each}</span>
      {:else}
        <button class="b sm" disabled={off} aria-label="Выполнить: {a.name}" onclick={() => onpick(a)}>Выполнить</button>
      {/if}
    {/if}
  </div>
{/each}

<style>
  .act { display: flex; align-items: center; gap: 10px; padding: 6px 0; border-bottom: 1px solid var(--line); font-size: 13px; }
  .act:last-of-type { border: 0; }
  .act > div { flex: 1; min-width: 0; }
  small { display: block; color: var(--muted); font-size: 12px; }
  .off > div { opacity: .5; }
  .act > :global(button) { flex: none; }
  .ways { display: flex; flex-direction: column; gap: 3px; }
  .ways button { height: auto; min-height: 24px; white-space: normal; max-width: 170px; }
</style>
