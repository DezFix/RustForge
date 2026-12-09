<!-- Игроки внизу слева: кто за столом, его цвет и герой. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { TableState } from '../state.svelte'

  let { table, onPause }: { table: TableState; onPause?: () => void } = $props()
  let open = $state(true)
  const online = $derived(table.roster.filter((p) => p.online).length)
  const heroOf = (id: string) => table.heroes.filter((h) => h.owner === id && !h.draft).map((h) => h.name).join(', ')
</script>

<aside class="players" aria-label="Игроки">
  <div class="hd">
    <button class="h" onclick={() => (open = !open)} aria-expanded={open}>Игроки <span>{online} / {table.roster.length}</span></button>
    {#if onPause}
      <button class="pz" class:on={table.paused} onclick={onPause} title={table.paused ? 'Продолжить игру (Пробел)' : 'Пауза: игроки не двигают токены и не действуют (Пробел)'}
        aria-label={table.paused ? 'Продолжить игру' : 'Пауза'}><Icon name={table.paused ? 'play' : 'pause'} size={13} /></button>
    {/if}
  </div>
  {#if open}
    <ul>
      <li><span class="dot" style:background="#ff6400"></span><b>Мастер</b>{#if table.me?.isMaster}<span class="dim">(вы)</span>{/if}</li>
      {#each table.roster as p (p.id)}
        {@const hero = heroOf(p.id)}
        <li class:off={!p.online}>
          <span class="dot" style:background={p.color}></span>{p.name}{#if p.id === table.me?.id}<span class="dim">(вы)</span>{/if}
          <span class="dim">[{p.online ? hero || 'без героя' : 'не в сети'}]</span>
        </li>
      {/each}
    </ul>
  {/if}
</aside>

<style>
  .players { min-width: 190px; max-width: 280px; background: var(--panel); border: 1px solid var(--line); border-radius: 5px; padding: 4px 8px; font-size: 13px; pointer-events: auto; }
  .hd { display: flex; align-items: center; gap: 6px; }
  .pz { flex: none; display: grid; place-items: center; width: 22px; height: 20px; border-radius: 3px; border: 1px solid var(--line); background: none; color: var(--muted); cursor: pointer; padding: 0; }
  .pz:hover { color: var(--brass-hi); border-color: var(--brass); }
  .pz.on { color: #fff; background: #ff640040; border-color: var(--accent); }
  .h { flex: 1; width: 100%; display: flex; justify-content: space-between; background: none; border: 0; padding: 0 0 2px; color: var(--dim); font: 600 12px var(--sans); text-transform: uppercase; letter-spacing: .6px; cursor: pointer; }
  ul { margin: 0; padding: 0; }
  li { list-style: none; display: flex; align-items: center; gap: 6px; padding: 1px 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .dot { width: 10px; height: 10px; border-radius: 50%; border: 1px solid #000; flex: none; }
  .off { opacity: .45; }
  .dim { color: var(--dim); }
</style>
