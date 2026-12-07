<script lang="ts">
  import { onDestroy } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import { APP_LOGO_TEXT } from '../brand'
  import TableScreen from '../table/TableScreen.svelte'
  import HeroDesk from '../hero/HeroDesk.svelte'
  import type { HeroView } from '../hero/heroes'
  import Gate from './Gate.svelte'
  import Home from './Home.svelte'
  import { openMasterTable } from './link'

  const master = openMasterTable()
  onDestroy(() => master.dispose())

  let view = $state<'home' | 'table'>('home')
  let editing = $state(false)
  let running = $state(false)
  let count = $state(0)
  let desk = $state<HeroView | null>(null)

  function openScene(sceneId: string, edit: boolean) {
    master.view(sceneId)
    editing = edit
    view = 'table'
  }
</script>

<!-- Оба экрана живут всё время: врата и доска не пересоздаются при переключении. -->
<div class="app" class:hidden={view !== 'home'}>
  <header class="top">
    <div class="logo"><Icon name="d20" size={30} /><span>{APP_LOGO_TEXT}</span></div>
    <div class="crumb">Библиотека{#if master.table.library}<i>›</i><b>{master.table.library.worldName}</b>{/if}</div>
    <span class="sp"></span>
    <button class="b gold" onclick={() => (view = 'table')}><Icon name="play" size={16} />К столу</button>
  </header>
  <div class="body">
    <Home {master} onOpenScene={openScene} />
    <Gate onPlay={() => { editing = false; view = 'table' }} bind:running bind:count />
  </div>
  {#if master.table.notice && view === 'home'}<div class="notice" role="status">{master.table.notice}</div>{/if}
</div>

<div class="app" class:hidden={view !== 'table'}>
  <TableScreen table={master.table} link={master.link} {master} bind:editing
    onHeroSheet={(id) => (desk = { screen: 'sheet', id })}>
    {#snippet actions()}
      <button class="b" onclick={() => (desk = { screen: 'list' })}><Icon name="users" size={16} />Герои</button>
      <button class="b gatepill" class:open={running} onclick={() => (view = 'home')} title="Библиотека и врата">
        <Icon name="door" size={16} />
        {running ? `Врата · ${count}` : 'Врата закрыты'}
      </button>
    {/snippet}
    {#snippet overlay()}
      {#if desk}<HeroDesk table={master.table} link={master.link} bind:view={desk} />{/if}
    {/snippet}
  </TableScreen>
</div>

<style>
  .app { height: 100%; display: flex; flex-direction: column; position: relative; }
  .hidden { display: none; }
  .top {
    height: 58px; flex: none; display: flex; align-items: center; gap: 18px; padding: 0 16px; position: relative; z-index: 2;
    background: linear-gradient(#2a2019, #19130f); box-shadow: 0 2px 10px rgba(0, 0, 0, .6);
  }
  .top::after { content: ''; position: absolute; left: 0; right: 0; bottom: 0; height: 1px; background: linear-gradient(90deg, transparent, var(--brass-lo) 15%, var(--brass-hi) 50%, var(--brass-lo) 85%, transparent); }
  .logo { display: flex; align-items: center; gap: 9px; color: var(--brass-hi); }
  .logo span {
    font-family: var(--serif); font-size: 19px; font-variant: small-caps; letter-spacing: .1em;
    background: linear-gradient(#f6e2a6, #b98a3c); -webkit-background-clip: text; background-clip: text; color: transparent;
  }
  .crumb { font-family: var(--serif); font-size: 16px; color: var(--muted); }
  .crumb i { font-style: normal; color: var(--dim); margin: 0 6px; }
  .crumb b { font-weight: normal; color: var(--text); }
  .sp { flex: 1; }
  .body { flex: 1; display: flex; min-height: 0; }
  .gatepill { font-family: var(--sans); font-variant: normal; letter-spacing: 0; font-size: 13px; color: var(--muted); }
  .gatepill.open { border-color: #3e6a44; color: #a8e0b0; }
  .notice {
    position: absolute; top: 70px; left: 50%; transform: translateX(-50%); z-index: 6; padding: 8px 16px; border-radius: 4px;
    background: linear-gradient(#3a2a14, #22180c); border: 1px solid var(--brass-lo); color: var(--brass-hi); font: 15px var(--serif);
  }
</style>
