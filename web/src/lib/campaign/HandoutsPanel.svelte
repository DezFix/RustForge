<!-- Показанное и оставленное в журнале: картинки, письма, страницы. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Handout } from '../protocol/Handout'
  import type { TableLink, TableState } from '../table/state.svelte'

  let { table, link, isMaster, onOpen }: { table: TableState; link: TableLink; isMaster: boolean; onOpen: (h: Handout) => void } = $props()

  const list = $derived([...table.handouts].reverse())
  let dropping = $state('')
</script>

{#each list as h (h.id)}
  <div class="row">
    <button class="it" onclick={() => onOpen(h)}>
      <Icon name={h.asset ? 'image' : 'scroll'} size={16} />
      <span class="nm"><span translate="no">{h.title}</span>{#if isMaster}<small>{h.to.length ? h.to.map((id) => table.playerName(id)).join(', ') : 'все игроки'}</small>{/if}</span>
    </button>
    {#if isMaster}
      {#if dropping === h.id}
        <button class="b sm ember" onclick={() => { link.send({ type: 'deleteHandout', id: h.id }); dropping = '' }}>Забрать?</button>
      {:else}<button class="b sq ghost" title="Убрать из журнала игроков" aria-label="Убрать «{h.title}» из журнала игроков" onclick={() => (dropping = h.id)}><Icon name="trash" size={13} /></button>{/if}
    {/if}
  </div>
{:else}<p class="none">{isMaster ? 'Здесь то, что показано с галочкой «оставить в журнале игрока».' : 'Здесь появится то, что мастер оставит вам: письма, картинки, страницы.'}</p>{/each}

<style>
  .row { display: flex; align-items: center; gap: 4px; }
  .it { flex: 1; min-width: 0; display: flex; align-items: center; gap: 8px; padding: 6px; background: none; border: 0; border-radius: 4px; color: var(--text); font: inherit; text-align: left; cursor: pointer; }
  .it:hover { background: #ffffff10; }
  .nm { flex: 1; min-width: 0; }
  small { display: block; color: var(--dim); font-size: 11.5px; }
  .none { color: var(--dim); text-align: center; margin: 20px 6px; font-size: 13px; }
</style>
