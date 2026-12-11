<!-- «Параметры» (макет foundry.html): разделы ядра, системы и каждого
     включённого плагина. Меняет мастер; игрок видит значения. -->
<script lang="ts">
  import type { SettingDef } from '../../protocol/SettingDef'
  import type { TableLink, TableState } from '../state.svelte'

  let { table, link }: { table: TableState; link: TableLink } = $props()

  const isMaster = $derived(!!table.me?.isMaster)
  const CORE: SettingDef[] = [
    { key: 'tokenNames', label: 'Имена под токенами на карте', type: 'bool', default: true, options: [] },
    { key: 'playerDrawing', label: 'Игроки могут рисовать на карте', type: 'bool', default: true, options: [] },
  ]
  const plugins = $derived(table.plugins.filter((p) => p.enabled && !p.problem && p.settings.length))

  function set(scope: string, key: string, value: unknown) {
    link.send({ type: 'plugin', action: { kind: 'setSetting', scope, key, value } })
  }
</script>

{#snippet field(scope: string, s: SettingDef)}
  {@const v = table.setting(scope, s.key, s.default)}
  {#if s.type === 'bool'}
    <label class="row"><input type="checkbox" checked={!!v} disabled={!isMaster} onchange={(e) => set(scope, s.key, e.currentTarget.checked)} />{s.label}</label>
  {:else if s.type === 'number'}
    <label class="row">{s.label}<input class="f num" type="number" step="any" min={s.min ?? undefined} max={s.max ?? undefined} value={v as number} disabled={!isMaster}
      onchange={(e) => e.currentTarget.value !== '' && set(scope, s.key, Number(e.currentTarget.value))} /></label>
  {:else if s.type === 'choice'}
    <label class="row">{s.label}
      <select class="f" value={v} disabled={!isMaster} onchange={(e) => set(scope, s.key, e.currentTarget.value)}>
        {#each s.options as [val, label] (val)}<option value={val}>{label}</option>{/each}
      </select>
    </label>
  {:else}
    <label class="row">{s.label}<input class="f" value={v as string} disabled={!isMaster} maxlength="200" onchange={(e) => set(scope, s.key, e.currentTarget.value)} /></label>
  {/if}
{/snippet}

<div class="pad">
  {#if isMaster}
    <h4>Игроки</h4>
    {#each table.roster as p (p.id)}
      <div class="row"><span class="dot" style:background={p.color}></span>{p.name}<span class="dim">{p.online ? 'в сети' : 'не в сети'}</span></div>
    {/each}
    {#if !table.roster.length}<p class="dim">Никто ещё не подключался.</p>{/if}
    <button class="b sm" disabled={!table.roster.some((p) => !p.online)}
      onclick={() => { if (confirm('Убрать из списка всех игроков не в сети? Их герои станут свободными.')) link.send({ type: 'clearPlayers' }) }}>
      Очистить список
    </button>
    <p class="dim">История подключений. Герои удалённых игроков остаются в мире свободными.</p>
  {/if}

  <h4>Ядро</h4>
  {#each CORE as s (s.key)}{@render field('core', s)}{/each}

  {#if table.gameSystem}
    <h4>Система: {table.gameSystem.title} <span class="dim">{table.gameSystem.version}</span></h4>
    {#if table.gameSystem.readOnly}
      <p class="warn">{table.gameSystem.readOnly}</p>
    {:else if table.gameSystem.id === 'dnd5e'}
      <label class="row"><input type="checkbox" checked={table.economyActive} disabled={!isMaster}
        onchange={(e) => link.send({ type: 'economy', action: { kind: 'setEconomy', enabled: e.currentTarget.checked } })} />Экономика мира</label>
      <p class="dim">Цены, покупки в лавках и создание предметов по рецептам. Пока выключена, игроки берут снаряжение свободно.</p>
    {:else}
      <p class="dim">У системы нет параметров.</p>
    {/if}
  {/if}

  {#each plugins as p (p.id)}
    <h4>Модуль: {p.title}</h4>
    {#each p.settings as s (s.key)}{@render field(p.id, s)}{/each}
  {/each}
  {#if !isMaster}<p class="dim">Параметры меняет мастер.</p>{/if}
</div>

<style>
  .pad { padding: 10px; display: flex; flex-direction: column; gap: 6px; }
  h4 { margin: 8px 0 0; font-size: 13px; }
  h4:first-child { margin-top: 0; }
  .row { display: flex; align-items: center; gap: 6px; }
  .num { width: 80px; margin-left: auto; }
  .dim { color: var(--dim); font-size: 12px; margin: 0; }
  .dot { width: 10px; height: 10px; border-radius: 50%; border: 1px solid #000; flex: none; }
  .warn { color: #ffb09c; margin: 0; }
</style>
