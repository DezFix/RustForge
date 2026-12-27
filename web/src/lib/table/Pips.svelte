<!-- Запас точками: полные — осталось, пустые — потрачено. -->
<script lang="ts">
  let { left, max, label }: { left: number; max: number; label: string } = $props()
</script>

<span class="pips" role="img" aria-label="{label}: {left} из {max}" title="{label}: {left} из {max}">
  {#each { length: max } as _, i (i)}<i class:off={i >= left}></i>{/each}
</span>

<style>
  .pips { display: inline-flex; gap: 4px; }
  i { width: 10px; height: 10px; border-radius: 50%; border: 1px solid var(--accent); background: var(--accent); }
  i.off { background: none; opacity: .5; }
</style>
