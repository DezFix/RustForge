<!-- Медальон героя: портрет в круге с латунным кольцом (или буква на цвете героя). -->
<script lang="ts">
  import type { Portrait } from '../protocol/Portrait'
  import type { TableLink } from '../table/state.svelte'
  import { wikiArtUrl } from '../wiki/art'
  import { tr } from '../i18n/screen'

  let {
    portrait,
    color,
    name,
    link,
    size = 40,
    ring,
  }: {
    portrait: Portrait | null | undefined
    color: string
    name: string
    link: TableLink
    size?: number
    ring?: string
  } = $props()

  let src = $state<string | null>(null)
  $effect(() => {
    const p = portrait
    if (!p) {
      src = null
      return
    }
    if (p.kind === 'gallery') {
      src = `/portraits/${p.id}.webp`
      return
    }
    if (p.kind === 'art') {
      src = wikiArtUrl(p.article) ?? null
      return
    }
    let live = true
    void link.mediaUrl(p.asset).then((u) => live && (src = u))
    return () => {
      live = false
    }
  })
  const initial = $derived((tr(name).trim()[0] ?? '?').toUpperCase())
</script>

<span class="med" translate="no" style="--c:{color};width:{size}px;height:{size}px;font-size:{Math.round(size * 0.42)}px;{ring ? `--ring:${ring}` : ''}">
  {#if src}<img {src} alt="" draggable="false" />{:else}{initial}{/if}
</span>

<style>
  img { width: 100%; height: 100%; border-radius: 50%; object-fit: cover; display: block; }
</style>
