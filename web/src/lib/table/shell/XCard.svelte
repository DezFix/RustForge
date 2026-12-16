<!-- X-карта у мастера: кто-то просит остановить сцену. Кто — не известно никому. -->
<script lang="ts">
  import type { TableLink, TableState } from '../state.svelte'

  let { table, link }: { table: TableState; link: TableLink } = $props()

  function pause() {
    if (!table.paused) link.send({ type: 'setPaused', paused: true })
    table.xCard = false
  }
</script>

{#if table.xCard}
  <div class="xcard" role="alertdialog" aria-label="X-карта">
    <p><b>X-карта.</b> Кто-то из игроков просит остановить или сменить сцену.</p>
    <div class="row">
      {#if !table.paused}<button class="b sm primary" onclick={pause}>Поставить на паузу</button>{/if}
      <button class="b sm" onclick={() => (table.xCard = false)}>Понятно</button>
    </div>
  </div>
{/if}

<style>
  .xcard { width: min(400px, calc(100vw - 24px)); padding: 10px 12px; background: #000e; border: 1px solid #b0402e; border-radius: 5px; box-shadow: 0 8px 30px #000b; pointer-events: auto; }
  p { margin: 0 0 8px; font-size: 13.5px; }
  b { color: #ffb09c; }
  .row { display: flex; gap: 6px; }
  .row .b { color: var(--text); }
</style>
