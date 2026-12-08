<script lang="ts">
  import type { TableLink } from '../table/state.svelte'
  import { drawItem } from './items'
  import { wikiArtUrl } from '../wiki/art'

  let { asset, seed, kind = '', name, link, size = 44 }: {
    asset?: string | null; seed: string; kind?: string; name: string; link: TableLink; size?: number
  } = $props()
  let canvas: HTMLCanvasElement | undefined = $state()
  let src = $state('')

  $effect(() => {
    let active = true
    src = wikiArtUrl(seed) ?? ''
    if (asset) void link.mediaUrl(asset).then((url) => { if (active) src = url }).catch(() => {})
    return () => { active = false }
  })
  $effect(() => {
    if (canvas) drawItem(canvas, seed, kind, name)
  })
</script>

<span class="art" style:--size={`${size}px`}>
  <canvas bind:this={canvas} width="96" height="96" aria-hidden="true"></canvas>
  {#if src}<img {src} alt="" onerror={() => {
    const fallback = wikiArtUrl(seed)
    src = fallback && src !== fallback ? fallback : ''
  }} />{/if}
</span>

<style>
  .art { display: inline-block; position: relative; overflow: hidden; inline-size: var(--size); block-size: var(--size); background: #232120; border: 1px solid #80603c; border-radius: 4px; flex: none; }
  canvas, img { width: 100%; height: 100%; display: block; }
  img { position: absolute; inset: 0; object-fit: cover; background: #232120; }
</style>
