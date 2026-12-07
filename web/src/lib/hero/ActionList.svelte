<!-- Действия героя одним списком от системы: оружие, заклинания, расходники.
     Один и тот же список в листе, окне «Действия» и хотбаре. Сервер сам
     считает, что доступно (ячейки, заряды, настройка), и объясняет почему нет. -->
<script lang="ts">
  import Icon, { type IconName } from '../ui/Icon.svelte'
  import type { Character } from './character'
  import type { HeroAction } from '../protocol/dnd5e/HeroAction'
  import type { ActionGroup } from '../protocol/dnd5e/ActionGroup'
  import { dragSlot } from '../table/shell/play.svelte'

  let { c, groups, readOnly = false, onUse, titles = true }: {
    c: Character
    groups: ActionGroup[]
    readOnly?: boolean
    /** Нет — список только для просмотра и перетаскивания в хотбар. */
    onUse?: (a: HeroAction) => void
    titles?: boolean
  } = $props()

  const NAMES: Record<ActionGroup, string> = { attack: 'Атаки', spell: 'Заклинания', item: 'Предметы' }

  function icon(a: HeroAction): IconName {
    if (a.group === 'attack') return a.ranged ? 'bow' : 'sword'
    if (a.group === 'spell') return 'sparkle'
    return 'bag'
  }

  function button(a: HeroAction): string {
    if (a.aim === 'area') return 'Наложить'
    if (a.aim === 'token') return 'Атаковать'
    return a.group === 'spell' ? 'Сотворить' : 'Использовать'
  }
</script>

{#each groups as g (g)}
  {@const list = (c.derived.actions ?? []).filter((a) => a.group === g)}
  {#if list.length}
    {#if titles}<h5>{NAMES[g]}</h5>{/if}
    {#each list as a (a.id)}
      <div class="r" class:off={!!a.unavailable} title={a.unavailable ?? 'Перетащите в хотбар'} draggable="true"
        ondragstart={(e) => dragSlot(e, { kind: 'action', hero: c.id, action: a.id, name: a.name })} role="listitem">
        <Icon name={icon(a)} size={16} />
        <span class="n">{a.name}<small>{a.detail}{a.unavailable ? ` · ${a.unavailable}` : ''}</small></span>
        {#if onUse}
          <button class="b sm" class:primary={a.aim !== 'none'} disabled={readOnly || !!a.unavailable} onclick={() => onUse(a)}>{button(a)}</button>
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
