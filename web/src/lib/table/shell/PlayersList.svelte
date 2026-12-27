<!-- Игроки внизу слева: кто за столом, его цвет и герой. Предмет из сумки можно
     бросить на портрет — он перейдёт этому герою. -->
<script lang="ts">
  import { askStop } from './safety'
  import Icon from '../../ui/Icon.svelte'
  import Medallion from '../../hero/Medallion.svelte'
  import type { TableLink, TableState } from '../state.svelte'
  import { bagTarget } from './catalog'

  let { table, link, onPause }: { table: TableState; link: TableLink; onPause?: () => void } = $props()
  let open = $state(true)
  const online = $derived(table.roster.filter((p) => p.online).length)
  const heroOf = (id: string) => table.heroes.find((h) => h.owner === id && !h.draft)
</script>

{#if !table.me?.isMaster}
  <button class="x" onclick={() => askStop(table, link)} data-tip="X-карта: попросить остановить сцену. Мастер не узнает, кто просит" aria-label="X-карта: попросить остановить сцену">X</button>
{/if}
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
      <li><span class="dot" style:background="#ff6400"></span><b>{table.masterName}</b>{#if table.masterName !== 'Мастер'}<span class="dim">мастер</span>{/if}{#if table.me?.isMaster}<span class="dim">(вы)</span>{/if}</li>
      {#each table.roster as p (p.id)}
        {@const hero = heroOf(p.id)}
        <li class:off={!p.online} use:bagTarget={{ to: hero?.id, link }}>
          {#if hero}<Medallion portrait={hero.portrait} color={hero.color} name={hero.name} {link} size={22} ring={p.color} />
          {:else}<span class="dot" style:background={p.color}></span>{/if}{p.name}{#if p.id === table.me?.id}<span class="dim">(вы)</span>{/if}
          <span class="dim">[{p.online ? hero?.name ?? 'без героя' : 'не в сети'}]</span>
        </li>
      {/each}
    </ul>
  {/if}
</aside>

<style>
  .players { min-width: 190px; max-width: 280px; background: var(--panel); border: 1px solid var(--line); border-radius: 5px; padding: 4px 8px; font-size: 13px; pointer-events: auto; }
  .x[data-tip] { position: relative; }
  .x[data-tip]:hover::after {
    content: attr(data-tip); position: absolute; left: calc(100% + 6px); bottom: 0; white-space: nowrap;
    background: #000e; border: 1px solid var(--line); padding: 3px 8px; border-radius: 4px; color: var(--text); font: 12px var(--sans); pointer-events: none; z-index: 5;
  }
  .x { display: grid; place-items: center; width: 30px; height: 30px; margin-bottom: 5px; border: 1px solid #b0402e; border-radius: 5px; background: #5a1d14; color: #ffe0d6; font: 700 15px var(--serif); cursor: pointer; pointer-events: auto; }
  .x:hover { background: #8a2d1f; }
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
