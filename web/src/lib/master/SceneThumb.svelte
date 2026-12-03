<!-- Миниатюра сцены: картинка карты или поле с сеткой. -->
<script lang="ts">
  import type { SceneSummary } from '../protocol/SceneSummary'
  import type { TableLink } from '../table/state.svelte'

  let { scene, link }: { scene: SceneSummary; link: TableLink } = $props()
  let url = $state<string | null>(null)

  $effect(() => {
    const asset = scene.map?.asset
    url = null
    if (asset) link.mediaUrl(asset).then((u) => (url = u)).catch(() => {})
  })

  const hex = $derived(scene.grid.kind === 'hexRows' || scene.grid.kind === 'hexCols')
</script>

<div class="thumb" class:hex>
  {#if url}<img src={url} alt="" />{:else}<div class="grid"></div>{/if}
</div>

<style>
  .thumb { width: 100%; height: 100%; background: #2a2520; overflow: hidden; box-shadow: inset 0 0 0 2px #000; }
  img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .grid { width: 100%; height: 100%; background-image: linear-gradient(rgba(0, 0, 0, .45) 1px, transparent 1px), linear-gradient(90deg, rgba(0, 0, 0, .45) 1px, transparent 1px); background-size: 14px 14px; }
  .hex .grid { background-image: radial-gradient(circle, rgba(0, 0, 0, .5) 1.2px, transparent 1.5px); background-size: 12px 10px; }
</style>
