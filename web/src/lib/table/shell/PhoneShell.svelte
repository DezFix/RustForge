<!-- Стол игрока на телефоне (макет foundry.html, экран «Телефон»): карта на весь
     экран, сверху имя и хиты героя, снизу крупные кнопки действий от системы
     и вкладки «Карта», «Лист», «Действия», «Чат», «Ещё». -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { askStop } from './safety'
  import Icon, { type IconName } from '../../ui/Icon.svelte'
  import type { TableLink, TableState } from '../state.svelte'
  import type { Play } from './play.svelte'
  import { barValue } from '../battle'

  export type PhoneTab = 'map' | 'sheet' | 'actions' | 'chat' | 'more'

  let { table, link, play, heroId, tab = $bindable('map'), sheet, actions }: {
    table: TableState; link: TableLink; play: Play; heroId: string | null
    tab?: PhoneTab
    /** Лист героя на весь экран. */
    sheet: Snippet
    /** Все действия героя на весь экран. */
    actions: Snippet
  } = $props()

  const hero = $derived(table.character(heroId))
  const token = $derived(hero ? play.tokenOf(hero.id) : undefined)
  const hp = $derived(token ? barValue(token) : null)
  const movement = $derived(table.movement && table.movement.token === token?.id ? table.movement : null)
  const myTurn = $derived(!!token && table.combat?.turn === token.id)
  const target = $derived(play.ui.targets.map((id) => table.tokens.find((t) => t.id === id)).find((t) => t && t.id !== token?.id))
  const readOnly = $derived(!!hero?.masterControlled)
  // Запись героя изменилась — список действий от системы тоже мог измениться.
  $effect(() => {
    if (hero) play.requestActs(hero.id)
  })
  // Крупные кнопки — первые доступные действия системы.
  const quick = $derived(hero ? play.acts(hero.id).filter((a) => !a.unavailable).slice(0, myTurn ? 5 : 6) : [])

  const TABS: [PhoneTab, IconName, string][] = [
    ['map', 'map', 'Карта'],
    ['sheet', 'scroll', 'Лист'],
    ['actions', 'sword', 'Действия'],
    ['chat', 'chat', 'Чат'],
    ['more', 'gear', 'Ещё'],
  ]
</script>

<div class="pbar">
  <b>{hero?.name || table.me?.name || 'Игрок'}</b>
  {#if hp}<span class="num">{hp.current} / {hp.max}</span>{/if}
  <button class="x" onclick={() => askStop(table, link)} aria-label="X-карта: попросить остановить сцену">X</button>
</div>
{#if hp}<div class="hpwrap"><div class="hp"><i style:width="{Math.max(0, Math.min(100, (hp.current / hp.max) * 100))}%"></i></div></div>{/if}

{#if tab === 'map'}
  {#if myTurn || target}
    <div class="turn">
      {#if myTurn}<b>Ваш ход</b>{#if movement} · осталось {movement.remaining} фт{/if}{/if}
      {#if target}<small>Цель: {target.name}</small>{/if}
    </div>
  {/if}
  {#if hero && (quick.length || myTurn)}
    <div class="acts">
      {#each quick as a (a.id)}
        <button onclick={() => play.act(hero.id, a)} disabled={readOnly}>{a.name}<small>{a.detail}</small></button>
      {/each}
      {#if myTurn}
        <button class="end" onclick={() => link.send({ type: 'nextTurn' })} disabled={readOnly}>Завершить ход</button>
      {/if}
    </div>
  {/if}
{:else if tab === 'sheet'}
  <div class="full">{#if hero}{@render sheet()}{:else}<p class="none">Герой не выбран.</p>{/if}</div>
{:else if tab === 'actions'}
  <div class="full">{#if hero}{@render actions()}{:else}<p class="none">Герой не выбран.</p>{/if}</div>
{/if}

<nav class="pnav">
  {#each TABS as [id, icon, label] (id)}
    <button class:on={tab === id} onclick={() => (tab = id)}><Icon name={icon} size={18} /><span>{label}</span></button>
  {/each}
</nav>

<style>
  .x { flex: none; width: 26px; height: 22px; padding: 0; border: 1px solid #b0402e; border-radius: 5px; background: #5a1d14; color: #ffe0d6; font: 700 14px var(--serif); cursor: pointer; }
  .pbar { position: absolute; left: 0; right: 0; top: 0; z-index: 40; display: flex; align-items: center; gap: 8px; padding: 10px 12px 8px; background: #000c; border-bottom: 1px solid var(--line); }
  .pbar b { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .num { font-size: 12px; color: var(--muted); }
  .hpwrap { position: absolute; left: 0; right: 0; top: 41px; z-index: 40; padding: 0 12px 6px; background: #000c; }
  .hp { height: 8px; border-radius: 4px; background: #333; overflow: hidden; }
  .hp i { display: block; height: 100%; background: var(--ok); }
  .turn { position: absolute; left: 8px; right: 8px; top: 100px; z-index: 35; padding: 6px 10px; border: 1px solid var(--accent); border-radius: 6px; background: #000c; font-size: 13px; }
  .turn small { display: block; color: var(--muted); }
  .acts {
    position: absolute; left: 0; right: 0; bottom: 56px; z-index: 40; display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; padding: 8px;
    border-top: 1px solid var(--line); background: var(--panel-solid);
  }
  .acts button {
    height: 54px; border: 1px solid var(--line); border-radius: 8px; background: var(--panel-2); color: var(--text); font: 12.5px var(--sans);
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; padding: 2px 4px; overflow: hidden;
  }
  .acts button small { color: var(--dim); font-size: 10.5px; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .acts .end { border-color: var(--accent); }
  .full { position: absolute; left: 0; right: 0; top: 41px; bottom: 56px; z-index: 45; overflow: auto; background: var(--panel-solid); }
  .none { color: var(--dim); text-align: center; margin: 30px; }
  .pnav { position: absolute; left: 0; right: 0; bottom: 0; z-index: 50; height: 56px; display: flex; border-top: 1px solid var(--line); background: #000e; }
  .pnav button { flex: 1; background: none; border: 0; padding: 6px 0 8px; color: var(--dim); font-size: 11px; display: flex; flex-direction: column; align-items: center; gap: 2px; cursor: pointer; }
  .pnav button.on { color: var(--accent); }
</style>
