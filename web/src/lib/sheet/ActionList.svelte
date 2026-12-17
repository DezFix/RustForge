<!-- Действия персонажа одним списком от системы: атаки, заклинания, расходники.
     Один и тот же список в листе, окне «Действия» и хотбаре. Сервер сам
     считает, что доступно, и объясняет почему нет. -->
<script lang="ts">
  import Icon, { type IconName } from '../ui/Icon.svelte'
  import type { SheetGroup } from '../protocol/SheetGroup'
  import { dragSlot } from '../table/shell/play.svelte'
  import type { SheetAct } from './layout'
  import { articleOf, reader } from './reader'

  let { actor, acts, groups, readOnly = false, onUse, titles = true, by = 'cost' }: {
    actor: string
    acts: SheetAct[]
    /** Разделы по порядку; пусто — один список без разделов. */
    groups: SheetGroup[]
    readOnly?: boolean
    /** Нет — список только для просмотра и перетаскивания в хотбар. */
    onUse?: (a: SheetAct) => void
    titles?: boolean
    /** Разделы: по ресурсу хода или по кругу заклинания. */
    by?: 'cost' | 'circle'
  } = $props()

  /** Круг из подписи системы: «заговор», «3 круг · …». */
  const circle = (a: SheetAct) => (/^заговор/.test(a.detail) ? 0 : Number(/^(\d) круг/.exec(a.detail)?.[1] ?? 99))

  const sections = $derived.by(() => {
    const visible = groups.length ? acts.filter((a) => groups.some((g) => g.id === a.group)) : acts
    if (by === 'circle') {
      const levels = [...new Set(visible.map(circle))].sort((a, b) => a - b)
      return levels.map((l) => ({
        id: String(l),
        label: l === 0 ? 'Заговоры' : l === 99 ? 'Прочее' : `${l} круг`,
        list: visible.filter((a) => circle(a) === l),
      }))
    }
    // Разделы по ресурсу хода: «Действие», «Бонусное действие», «Реакция», прочее.
    const COSTS = ['action', 'bonus', 'reaction']
    if (visible.some((a) => COSTS.includes(a.cost ?? ''))) {
      return [
        { id: 'action', label: 'Действие' },
        { id: 'bonus', label: 'Бонусное действие' },
        { id: 'reaction', label: 'Реакция' },
      ].map((g) => ({ ...g, list: visible.filter((a) => a.cost === g.id) }))
        .concat([{ id: 'free', label: 'Без затрат хода', list: visible.filter((a) => !COSTS.includes(a.cost ?? '')) }])
    }
    return groups.length ? groups.map((g) => ({ ...g, list: acts.filter((a) => a.group === g.id) })) : [{ id: '', label: '', list: acts }]
  })

  let slots = $state<Record<string, string>>({})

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
        <span class="n">{#if articleOf(a.id) && reader.open}<button class="read" onclick={() => reader.open?.(articleOf(a.id) ?? '')} title="Прочитать заклинание">{a.name}</button>{:else}{a.name}{/if}<small>{a.detail}{a.unavailable ? ` · ${a.unavailable}` : ''}</small></span>
        {#if onUse}
          {@const circles = a.group === 'spell' && (a.aim !== 'cell' || a.verb === 'Переместиться') ? a.choices : []}
          {@const key = actor + ':' + a.id}
          {@const slot = circles.find((v) => v.id === slots[key])?.id ?? circles[0]?.id}
          {#if circles.length}
            <select class="f" aria-label={'Ячейка · ' + a.name} value={slot} disabled={readOnly}
              onchange={(e) => (slots[key] = e.currentTarget.value)}>
              {#each circles as circle (circle.id)}<option value={circle.id}>{circle.name}</option>{/each}
            </select>
          {/if}
          <button class="b sm" class:primary={a.aim !== 'none'} disabled={readOnly || !!a.unavailable} onclick={() => onUse({ ...a, slot })}>{a.verb}</button>
        {/if}
      </div>
    {/each}
  {/if}
{/each}

<style>
  select.f { width: auto; max-width: 32%; font-size: 12px; }
  h5 { margin: 10px 0 2px; font: 600 12px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; }
  .r { display: flex; align-items: center; gap: 8px; padding: 4px; border-bottom: 1px solid var(--line); cursor: grab; }
  .r :global(svg) { color: var(--brass); flex: none; }
  .r.off .n { opacity: .6; }
  .n { flex: 1; min-width: 0; }
  .n small { display: block; color: var(--dim); font-size: 11.5px; }
  .read { all: unset; cursor: pointer; border-bottom: 1px dotted var(--dim); }
  .read:hover { color: var(--brass); border-color: var(--brass); }
</style>
