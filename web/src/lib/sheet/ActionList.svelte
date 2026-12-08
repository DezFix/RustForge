<!-- Действия персонажа одним списком от системы: атаки, заклинания, расходники.
     Один и тот же список в листе, окне «Действия» и хотбаре. Сервер сам
     считает, что доступно, и объясняет почему нет. -->
<script lang="ts">
  import Icon, { type IconName } from '../ui/Icon.svelte'
  import type { SheetGroup } from '../protocol/SheetGroup'
  import { dragSlot } from '../table/shell/play.svelte'
  import type { SheetAct } from './layout'

  let { actor, acts, groups, readOnly = false, onUse, titles = true }: {
    actor: string
    acts: SheetAct[]
    /** Разделы по порядку; пусто — один список без разделов. */
    groups: SheetGroup[]
    readOnly?: boolean
    /** Нет — список только для просмотра и перетаскивания в хотбар. */
    onUse?: (a: SheetAct) => void
    titles?: boolean
  } = $props()

  const sections = $derived(groups.length ? groups.map((g) => ({ ...g, list: acts.filter((a) => a.group === g.id) })) : [{ id: '', label: '', list: acts }])

  function icon(a: SheetAct): IconName {
    if (a.group === 'attack') return a.ranged ? 'bow' : 'sword'
    if (a.group === 'spell') return 'sparkle'
    if (a.group === 'item') return 'bag'
    return a.aim === 'token' ? 'sword' : 'sparkle'
  }
</script>

{#each sections as g (g.id)}
  {#if g.list.length}
    {#if titles && g.label}<h5>{g.label}</h5>{/if}
    {#each g.list as a (a.id)}
      <div class="r" class:off={!!a.unavailable} title={a.unavailable ?? 'Перетащите в хотбар'} draggable="true"
        ondragstart={(e) => dragSlot(e, { kind: 'action', hero: actor, action: a.id, name: a.name })} role="listitem">
        <Icon name={icon(a)} size={16} />
        <span class="n">{a.name}<small>{a.detail}{a.unavailable ? ` · ${a.unavailable}` : ''}</small></span>
        {#if onUse}
          <button class="b sm" class:primary={a.aim !== 'none'} disabled={readOnly || !!a.unavailable} onclick={() => onUse(a)}>{a.verb}</button>
        {/if}
      </div>
    {/each}
  {/if}
{/each}

<style>
  h5 { margin: 10px 0 2px; font: 600 12px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; }
  .r { display: flex; align-items: center; gap: 8px; padding: 4px; border-bottom: 1px solid var(--line); cursor: grab; }
  .r :global(svg) { color: var(--brass); flex: none; }
  .r.off .n { opacity: .6; }
  .n { flex: 1; min-width: 0; }
  .n small { display: block; color: var(--dim); font-size: 11.5px; }
</style>
