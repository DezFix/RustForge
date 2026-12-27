<!-- Значок врат в верхней полосе: состояние, адрес, число игроков; щелчок — окно «Врата». -->
<script lang="ts">
  import { gate } from './gate.svelte'

  let { compact = false }: { compact?: boolean } = $props()
  const where = $derived(gate.url.replace(/^http:\/\//, ''))
</script>

<button class="gate-chip" data-tour={compact ? 'gate' : undefined} class:open={gate.running} onclick={() => (gate.window = 'gate')} title="Врата — вход для игроков по ссылке: открыть, закрыть, ссылка и QR-код">
  <span class="dot"></span>
  {#if gate.running}Врата открыты{!compact && where ? ` · ${where}` : ''} · игроков {gate.players.length}{:else}Врата закрыты · впустить игроков{/if}
</button>

<style>
  .gate-chip {
    display: inline-flex; align-items: center; gap: 7px; padding: 4px 10px; height: 28px; border: 1px solid var(--line); border-radius: 14px;
    background: var(--panel-2); font-size: 12.5px; color: var(--muted); cursor: pointer; white-space: nowrap;
  }
  .gate-chip:hover { border-color: var(--line-hi); color: var(--text); }
  .gate-chip.open { color: var(--text); }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--dim); }
  .open .dot { background: var(--ok); box-shadow: 0 0 6px var(--ok); }
</style>
