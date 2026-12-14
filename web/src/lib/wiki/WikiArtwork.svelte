<script lang="ts">
  import type { ArticleMeta } from '../protocol/ArticleMeta'
  import type { TableLink } from '../table/state.svelte'
  import ItemArt from '../hero/ItemArt.svelte'
  import Icon from '../ui/Icon.svelte'
  import { wikiArtUrl } from './art'
  import { SECTIONS, WORLD_SECTIONS } from './sections'
  import places from './images/places.webp'
  import people from './images/people.webp'
  import plot from './images/plot.webp'
  import homebrew from './images/homebrew.webp'

  const worldArt: Partial<Record<ArticleMeta['section'], string>> = { places, people, plot, homebrew }

  let { meta, link, size }: { meta: ArticleMeta; link: TableLink; size: number } = $props()
  const icon = $derived([...SECTIONS, ...WORLD_SECTIONS].find((s) => s.id === meta.section)?.icon ?? 'book')
  const fallback = $derived(wikiArtUrl(meta.id) ?? (meta.inventoryItem ? undefined : worldArt[meta.section]))
  let uploaded = $state<string>()
  let broken = $state<string[]>([])
  const src = $derived([uploaded, fallback].find((url) => url && !broken.includes(url)))

  $effect(() => {
    const asset = meta.art?.asset
    let active = true
    uploaded = undefined
    broken = []
    if (asset) void link.mediaUrl(asset).then((url) => { if (active) uploaded = url }).catch(() => {})
    return () => { active = false }
  })
</script>

{#if !src && meta.inventoryItem}
  <ItemArt {link} seed={meta.id} kind={meta.subtitle} name={meta.title} {size} />
{:else}
  <span class="art" style:--size={`${size}px`} aria-hidden="true">
    <Icon name={icon} size={Math.round(size * 0.5)} />
    {#if src}
      {@const url = src}
      {#key url}<img src={url} alt="" onerror={() => broken.push(url)} />{/key}
    {/if}
  </span>
{/if}

<style>
  .art { display: inline-grid; position: relative; place-items: center; overflow: hidden; width: var(--size); height: var(--size); flex: none; background: #232120; color: var(--brass-hi); border: 1px solid #856747; border-radius: 4px; }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
</style>
