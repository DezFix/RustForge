<script lang="ts">
  import { onDestroy } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import TableScreen from '../table/TableScreen.svelte'
  import type { HeroView } from '../hero/heroes'
  import GateChip from './GateChip.svelte'
  import GateWindow from './GateWindow.svelte'
  import Home from './Home.svelte'
  import { gate } from './gate.svelte'
  import { openMasterTable } from './link'

  const master = openMasterTable()
  onDestroy(() => master.dispose())
  gate.start()

  let view = $state<'home' | 'table'>('home')
  let screen = $state<TableScreen>()
  let desk = $state<HeroView | null>(null)
  let tour = $state<'off' | 'ask' | 'on'>('off')

  function play() {
    screen?.setEditing(false)
    view = 'table'
  }
</script>

<!-- Оба экрана живут всё время: доска не пересоздаётся при переключении. -->
<div class="app" class:hidden={view !== 'home'}>
  <Home {master} onPlay={play} onTutorial={() => { tour = 'on'; play() }} />
</div>

<div class="app" class:hidden={view !== 'table'}>
  <TableScreen bind:this={screen} table={master.table} link={master.link} {master} bind:desk bind:tour gateOpen={gate.running}>
    {#snippet settings()}
      <GateChip compact />
      <button class="b sm primary" onclick={() => (gate.window = 'invite')}>Пригласить игроков</button>
      <button class="b sm" onclick={() => (desk = { screen: 'list' })}><Icon name="users" size={14} />Герои</button>
    {/snippet}
    {#snippet exit()}
      <button class="b sm" onclick={() => (view = 'home')} title="Миры, системы, медиатека"><Icon name="back" size={14} />Главная — выйти из мира</button>
    {/snippet}
  </TableScreen>
</div>

<GateWindow />

<style>
  .app { height: 100%; display: flex; flex-direction: column; position: relative; }
  .hidden { display: none; }
</style>
