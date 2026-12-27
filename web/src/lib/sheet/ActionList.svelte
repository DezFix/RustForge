<!-- Действия персонажа одним списком от системы: атаки, заклинания, расходники.
     Один и тот же список в листе, окне «Действия» и хотбаре. Сервер сам
     считает, что доступно, и объясняет почему нет. -->
<script lang="ts">
  import Icon, { type IconName } from '../ui/Icon.svelte'
  import type { SheetGroup } from '../protocol/SheetGroup'
  import { dragSlot } from '../table/shell/play.svelte'
  import { switchedOn, type SheetAct } from './layout'
  import { articleOf, reader } from './reader'

  let { actor, acts, groups, readOnly = false, onUse, titles = true, by = 'cost', limits = {}, effects = [], need }: {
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
    /** Почему вариант действия сейчас не выйдет: `захват` → «нет свободной руки». */
    limits?: Record<string, string>
    /** Эффекты на токене героя: по ним видно, какие переключатели включены. */
    effects?: string[]
    /** Сколько хитов не хватает отмеченной цели; нет — неизвестно. */
    need?: number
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
        { id: 'toggle', label: 'На этот ход' },
        { id: 'action', label: 'Действие' },
        { id: 'bonus', label: 'Бонусное действие' },
        { id: 'reaction', label: 'Реакция' },
      ].map((g) => ({ ...g, list: visible.filter((a) => (g.id === 'toggle' ? !!a.toggle : a.cost === g.id)) }))
        .concat([{ id: 'free', label: 'Без затрат хода', list: visible.filter((a) => !a.toggle && !COSTS.includes(a.cost ?? '')) }])
    }
    return groups.length ? groups.map((g) => ({ ...g, list: acts.filter((a) => a.group === g.id) })) : [{ id: '', label: '', list: acts }]
  })

  let slots = $state<Record<string, string>>({})
  /** «Возложение рук»: сколько вложить; пусто — сколько не хватает. */
  let amounts = $state<Record<string, number | undefined>>({})
  let cures = $state<Record<string, string[]>>({})
  const CURE = 5
  const curing = (key: string) => cures[key] ?? []
  const most = (a: SheetAct, key: string) => Math.max(0, (a.amount ?? 0) - CURE * curing(key).length)
  function pour(a: SheetAct, key: string, by: number) {
    const from = amounts[key] ?? (need === undefined ? 0 : Math.min(need, most(a, key)))
    amounts[key] = Math.max(0, Math.min(most(a, key), from + by))
  }
  function cure(a: SheetAct, key: string, id: string) {
    cures[key] = curing(key).includes(id) ? curing(key).filter((x) => x !== id) : [...curing(key), id]
    if (amounts[key] !== undefined) amounts[key] = Math.min(amounts[key], most(a, key))
  }
  const poured = (key: string) => `${amounts[key] ?? ''}|${curing(key).join()}`

  /** Варианты действия, если это не круги заклинания и не существа призыва. */
  const kinds = (a: SheetAct) => (a.group === 'spell' || a.aim === 'cell' ? [] : a.choices)
  const EFFECT: Record<string, string> = { grapple: 'цель схвачена', push: 'цель отодвинута на 5 фт', prone: 'цель сбита с ног' }
  /** Подпись под выбранный вариант безоружного удара. */
  function detail(a: SheetAct, pick?: string) {
    if (!a.choices.some((c) => c.id === 'grapple')) return a.detail
    const dc = /СЛ (\d+)/.exec(a.detail)?.[1]
    return pick && EFFECT[pick] ? `спасбросок СЛ ${dc} · ${EFFECT[pick]}` : a.detail.replace(/ · захват.*$/, '')
  }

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
      {@const forms = kinds(a)}
      {@const active = switchedOn(a, effects)}
      {@const form = active || (forms.find((v) => v.id === slots[actor + ':' + a.id])?.id ?? forms[0]?.id)}
      {@const why = a.unavailable ?? (form ? limits[form] : undefined)}
      <div class="r" class:off={!!why} title={why ?? 'Перетащите в хотбар'} draggable="true"
        ondragstart={(e) => dragSlot(e, { kind: 'action', hero: actor, action: a.id, name: a.name })} role="listitem">
        <Icon name={icon(a)} size={16} />
        <span class="n">{#if articleOf(a.id) && reader.open}<button class="read" onclick={() => reader.open?.(articleOf(a.id) ?? '')} title="Прочитать заклинание">{a.name}</button>{:else}{a.name}{/if}<small>{[detail(a, form), why].filter(Boolean).join(' · ')}</small>
          {#if onUse && forms.length && forms.length <= 4}
            <span class="seg" role="group" aria-label={'Вариант · ' + a.name}>
              {#each forms as f (f.id)}<button class:on={form === f.id} class:no={!!limits[f.id]} title={limits[f.id]} aria-pressed={form === f.id} disabled={readOnly}
                onclick={() => { slots[actor + ':' + a.id] = f.id; if (active && active !== f.id) onUse({ ...a, slot: f.id }) }}>{f.name}</button>{/each}
            </span>
          {/if}
          {#if onUse && a.amount}
            {@const k = actor + ':' + a.id}
            <span class="pour" role="group" aria-label={'Сколько хитов · ' + a.name}>
              <button class="b sm" aria-label="Меньше" disabled={readOnly || !(amounts[k] ?? need ?? 0)} onclick={() => pour(a, k, -1)}>−</button>
              <b>{amounts[k] ?? (need === undefined ? '…' : Math.min(need, most(a, k)))}</b> хитов
              <button class="b sm" aria-label="Больше" disabled={readOnly || (amounts[k] ?? 0) >= most(a, k)} onclick={() => pour(a, k, 1)}>+</button>
              <button class="b sm ghost" class:on={amounts[k] === undefined} aria-pressed={amounts[k] === undefined} disabled={readOnly} onclick={() => (amounts[k] = undefined)}>сколько не хватает</button>
            </span>
            {#if a.variants?.length}
              <span class="pour">Снять, по {CURE} из запаса:
                {#each a.variants as v (v.id)}
                  <label><input type="checkbox" checked={curing(k).includes(v.id)} disabled={readOnly || (!curing(k).includes(v.id) && most(a, k) < CURE)} onchange={() => cure(a, k, v.id)} />{v.name.toLowerCase()}</label>
                {/each}</span>
            {/if}
          {/if}</span>
        {#if onUse}
          {@const circles = a.group === 'spell' && (a.aim !== 'cell' || a.verb === 'Переместиться') ? a.choices : []}
          {@const key = actor + ':' + a.id}
          {@const slot = circles.find((v) => v.id === slots[key])?.id ?? circles[0]?.id}
          {#if forms.length > 4}
            <select class="f" aria-label={'Вариант · ' + a.name} value={form} disabled={readOnly} onchange={(e) => (slots[key] = e.currentTarget.value)}>
              {#each forms as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
            </select>
          {/if}
          {#if circles.length}
            <select class="f" aria-label={'Ячейка · ' + a.name} value={slot} disabled={readOnly}
              onchange={(e) => (slots[key] = e.currentTarget.value)}>
              {#each circles as circle (circle.id)}<option value={circle.id}>{circle.name}</option>{/each}
            </select>
          {/if}
          {#if a.toggle}
            <button class="b sm" class:on={active !== null} aria-pressed={active !== null} disabled={readOnly || (active === null && !!why)}
              onclick={() => onUse({ ...a, slot: form })}>{active !== null ? 'Включено' : a.verb}</button>
          {:else}
            <button class="b sm" class:primary={a.aim !== 'none'} disabled={readOnly || !!why}
              onclick={() => onUse({ ...a, slot: a.amount ? poured(key) : slot ?? form })}>{a.verb}</button>
          {/if}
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
  .seg { display: flex; flex-wrap: wrap; margin-top: 4px; }
  .seg button { background: var(--panel-2); border: 1px solid var(--line); margin-left: -1px; color: var(--muted); font: 12px var(--sans); padding: 3px 8px; cursor: pointer; }
  .seg button.on { position: relative; border-color: var(--accent); color: #fff; background: #ff640022; }
  .seg button.no { text-decoration: line-through; opacity: .6; }
  .pour { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-top: 4px; font-size: 12px; color: var(--muted); }
  .pour b { color: var(--text); min-width: 18px; text-align: center; }
  .pour label { display: flex; align-items: center; gap: 3px; }
  .read { all: unset; cursor: pointer; border-bottom: 1px dotted var(--dim); }
  .read:hover { color: var(--brass); border-color: var(--brass); }
</style>
