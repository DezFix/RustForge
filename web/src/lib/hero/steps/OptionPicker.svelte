<!-- Выбор внутри умений: метамагия, воззвания, божественный порядок, облики.
     Один и тот же список в конструкторе, при повышении уровня и в листе.
     Что положено и что закрыто, считают те же правила, что у сервера. -->
<script lang="ts">
  import { both } from '../../i18n/screen'
  import type { Sheet } from '../../protocol/dnd5e/Sheet'
  import { findSpell, optionCount, optionGroups, optionItems, optionSwaps, type OptionHero } from '../srd'

  let { hero, value, sheet, levelled = false, onChange }: {
    hero: OptionHero
    value: Record<string, string[]>
    /** Прежний лист готового героя: из него нельзя выкинуть больше, чем
     *  разрешают правила. Нет — выбор свободный (черновик, мастер). */
    sheet?: Sheet
    levelled?: boolean
    onChange: (v: Record<string, string[]>) => void
  } = $props()

  const now = $derived({ ...hero, options: value })
  const groups = $derived(optionGroups
    .map((g) => ({ g, max: optionCount(now, g), picks: value[g.id] ?? [], items: optionItems(now, g) }))
    .filter((x) => x.max > 0))
  let query = $state<Record<string, string>>({})

  /** Прежние варианты, которые уже сняты, и сколько ещё можно снять. */
  function locked(id: string, group: (typeof groups)[number]) {
    const old = sheet?.options?.[group.g.id] ?? []
    if (!sheet || !old.includes(id) || !group.picks.includes(id)) return false
    return old.filter((o) => !group.picks.includes(o)).length >= optionSwaps(sheet, group.g, levelled)
  }

  function toggle(group: (typeof groups)[number], id: string) {
    const { g, picks, max } = group
    let next = picks.includes(id) ? picks.filter((x) => x !== id) : picks.length < max ? [...picks, id] : max === 1 ? [id] : picks
    // Без договора нет и воззваний, которым он нужен.
    next = next.filter((x) => {
      const needs = g.options.find((o) => o.id === x)?.needs
      return !needs || next.includes(needs)
    })
    const out = { ...value, [g.id]: next }
    for (const other of optionGroups) if (other.needs && !optionCount({ ...hero, options: out }, other)) delete out[other.id]
    onChange(out)
  }

  const swapText = (group: (typeof groups)[number]) => {
    const old = sheet?.options?.[group.g.id] ?? []
    if (!sheet || !old.length) return ''
    const left = optionSwaps(sheet, group.g, levelled) - old.filter((o) => !group.picks.includes(o)).length
    if (left > 0) return left > 1 ? 'Можно собрать заново.' : 'Один прежний вариант можно заменить.'
    return group.g.swap === 'level' && !levelled ? 'Прежнее меняют с новым уровнем.' : group.g.swap === 'long' ? 'Прежнее меняют после долгого отдыха.'
      : group.g.swap === 'rest' ? 'Прежнее меняют после отдыха.' : 'Прежний выбор остаётся навсегда.'
  }
</script>

{#each groups as x (x.g.id)}
  {@const chips = !!x.g.spells || x.items.length > 30}
  {@const q = (query[x.g.id] ?? '').trim().toLowerCase()}
  {@const swap = swapText(x)}
  <div class="sect">{x.g.name} · {x.picks.length} из {x.max}</div>
  {#if x.g.hint || swap}<p class="hint">{[x.g.hint, swap].filter(Boolean).join(' ')}</p>{/if}
  {#if x.items.length > 24}<input class="f find" placeholder="Найти" aria-label={'Найти · ' + x.g.name} bind:value={query[x.g.id]} />{/if}
  <div class={chips ? 'chips' : 'cards wide'}>
    {#each x.items.filter((o) => !q || x.picks.includes(o.id) || both(o.name).toLowerCase().includes(q)) as o (o.id)}
      {@const on = x.picks.includes(o.id)}
      {@const kept = locked(o.id, x)}
      {@const full = !on && x.picks.length >= x.max && (x.max > 1 || x.picks.some((id) => locked(id, x)))}
      <button class={chips ? 'chip' : 'choice'} class:on aria-pressed={on} disabled={kept || full || (!on && !!o.off)}
        title={kept ? 'Этот вариант сейчас не заменить' : chips ? o.text : undefined} onclick={() => toggle(x, o.id)}>
        {#if chips}{o.name}{#if x.g.spells && x.g.spells.min !== x.g.spells.max}<span class="dim"> · {findSpell(o.id)?.level || 'заговор'}</span>{/if}
        {:else}<b>{o.name}</b><small>{o.text}</small>{#if o.off && !on}<small class="dim">{o.off}</small>{/if}{/if}
      </button>
    {/each}
  </div>
{/each}

<style>
  .wide { grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); }
  .find { max-width: 260px; margin: 0 0 8px; }
  .hint { margin: 0 0 8px; }
</style>
