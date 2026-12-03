<!-- Тип стены и флажки «что задерживает» (новые стены и выбранная стена). -->
<script lang="ts">
  import type { WallBlocks } from '../protocol/WallBlocks'
  import { BLOCK_NAMES, WALL_KINDS, wallKind } from './walls'

  let { blocks, onChange }: { blocks: WallBlocks; onChange: (b: WallBlocks) => void } = $props()

  const kind = $derived(wallKind(blocks))

  function pick(id: string) {
    const k = WALL_KINDS.find((x) => x.id === id)
    if (k) onChange({ ...k.blocks })
  }
</script>

<label class="fld"><span class="lab">Тип</span>
  <select class="f" value={kind} onchange={(e) => pick((e.currentTarget as HTMLSelectElement).value)}>
    {#each WALL_KINDS as k (k.id)}<option value={k.id}>{k.name}</option>{/each}
    {#if kind === 'custom'}<option value="custom">Своя</option>{/if}
  </select></label>
{#each BLOCK_NAMES as b (b.key)}
  <label class="chk"><input type="checkbox" checked={blocks[b.key]} onchange={(e) => onChange({ ...blocks, [b.key]: (e.currentTarget as HTMLInputElement).checked })} />{b.name}</label>
{/each}

<style>
  .fld { display: block; margin-bottom: 8px; }
  .chk { display: flex; align-items: center; gap: 8px; padding: 3px 0; cursor: pointer; }
  .chk input { accent-color: var(--accent); width: 15px; height: 15px; }
</style>
