<!-- Миниатюра сцены: картинка карты или стандартная иллюстрация. -->
<script lang="ts">
  import type { SceneSummary } from '../protocol/SceneSummary'
  import type { TableLink } from '../table/state.svelte'

  let { scene, link }: { scene: SceneSummary; link: TableLink } = $props()
  let url = $state<string | null>(null)

  $effect(() => {
    const asset = scene.map?.still ?? scene.map?.asset
    let active = true
    url = null
    if (asset) void link.mediaUrl(asset).then((u) => { if (active) url = u }).catch(() => {})
    return () => { active = false }
  })
</script>

<div class="thumb">
  {#key url}
    <img src={url ?? '/art/scene-dungeon.webp'} alt="" onerror={() => (url = null)} />
  {/key}
</div>

<style>
  .thumb { width: 100%; height: 100%; background: #2a2520; overflow: hidden; box-shadow: inset 0 0 0 2px #000; }
  img { width: 100%; height: 100%; object-fit: cover; display: block; }
</style>
