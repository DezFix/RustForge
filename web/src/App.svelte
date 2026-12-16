<script lang="ts">
  import { isMasterApp } from './lib/env'
  import Confirm from './lib/ui/Confirm.svelte'
  import MasterApp from './lib/master/MasterApp.svelte'
  import PlayerApp from './lib/player/PlayerApp.svelte'
</script>

{#if isMasterApp}
  <MasterApp />
{:else}
  <PlayerApp />
{/if}
<Confirm />
