<!-- Многогранник по числу граней (как в лотке кубов макета). -->
<script lang="ts">
  let { sides, size = 34, color = 'currentColor' }: { sides: number; size?: number; color?: string } = $props()

  const SHAPES: Record<number, string> = {
    4: '<path d="M17 3L31 29H3z"/>',
    6: '<rect x="6" y="6" width="22" height="22" rx="2"/>',
    8: '<path d="M17 2L31 17 17 32 3 17z"/><path d="M3 17h28" opacity=".5"/>',
    10: '<path d="M17 2L31 15 17 32 3 15z"/><path d="M3 15l14 5 14-5M17 20v12" opacity=".5"/>',
    12: '<path d="M17 2l14 10-5 18H8L3 12z"/><path d="M17 8l8 6-3 9h-10l-3-9z" opacity=".5"/>',
    20: '<path d="M17 2l13 7.5v15L17 32 4 24.5v-15z"/><path d="M17 2l-6.5 11h13zM10.5 13L17 24l6.5-11M4 9.5l6.5 3.5M30 9.5L23.5 13M17 24v8M4 24.5L10.5 13M30 24.5L23.5 13M4 24.5h26" opacity=".5"/>',
  }
  const shape = $derived(SHAPES[sides] ?? SHAPES[sides === 100 ? 10 : 20])
</script>

<svg width={size} height={size} viewBox="0 0 34 34" fill="rgba(201,154,69,.08)" stroke={color} stroke-width="1.6" stroke-linejoin="round" aria-hidden="true">
  {@html shape}
</svg>
