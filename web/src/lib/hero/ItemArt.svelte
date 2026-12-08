<script lang="ts">
  import type { TableLink } from '../table/state.svelte'
  import { equipmentArtUrl } from './items'
  import { wikiArtUrl } from '../wiki/art'

  let { asset, seed, kind = '', name, link, size = 44 }: {
    asset?: string | null; seed: string; kind?: string; name: string; link: TableLink; size?: number
  } = $props()
  const categoryArt = $derived(equipmentArtUrl(seed, kind, name))
  const fallback = $derived(wikiArtUrl(seed) ?? categoryArt)
  let src = $state('')

  $effect(() => {
    let active = true
    src = fallback
    if (asset) void link.mediaUrl(asset).then((url) => { if (active) src = url }).catch(() => {})
    return () => { active = false }
  })
</script>

<span class="art" style:--size={`${size}px`}>
  {#if src}
    {#key src}
      <img {src} alt="" onerror={() => {
        src = src === categoryArt ? '' : src === fallback ? categoryArt : fallback
      }} />
    {/key}
  {/if}
</span>

<style>
  .art { display: inline-block; overflow: hidden; inline-size: var(--size); block-size: var(--size); background: #232120; border: 1px solid #80603c; border-radius: 4px; flex: none; }
  img { width: 100%; height: 100%; display: block; object-fit: cover; }
</style>
