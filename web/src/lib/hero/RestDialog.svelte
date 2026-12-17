<script lang="ts">
  import Modal from '../ui/Modal.svelte'
  import type { Character } from './character'
  import { signed } from './srd'
  import type { RestKind } from '../protocol/RestKind'
  import type { RestTarget } from '../protocol/RestTarget'
  import type { TableLink } from '../table/state.svelte'

  let { heroes, link, onClose, onRest, diceOnly = false }: {
    heroes: Character[]; link: TableLink; onClose: () => void; onRest?: (kind: RestKind, heroes: RestTarget[]) => void
    /** Игрок: только кости хитов в коротком отдыхе, который начал мастер. */
    diceOnly?: boolean
  } = $props()
  let kind = $state<RestKind>('short')
  let omitted = $state<Record<string, boolean>>({})
  let dice = $state<Record<string, number>>({})
  let recoveries = $state<Record<string, number[]>>({})

  function recoverable(c: Character) {
    const s = c.sheet
    if (s.resourcesSpent['rest-recovery']) return []
    if (s.class === 'wizard') return s.slotsUsed.slice(0, 5)
    if (s.class === 'sorcerer' && s.level >= 5) return [s.resourcesSpent.sorcery ?? 0]
    return []
  }

  function budget(c: Character) {
    const half = c.sheet.level / 2
    const limit = c.sheet.class === 'wizard' ? Math.ceil(half) : Math.floor(half)
    return limit - (recoveries[c.id] ?? []).reduce((total, n, i) => total + n * (i + 1), 0)
  }

  function choose(c: Character, i: number, count: number) {
    const available = recoverable(c)
    const picks = recoveries[c.id] ?? available.map(() => 0)
    const max = Math.min(available[i], picks[i] + Math.floor(budget(c) / (i + 1)))
    picks[i] = Math.max(0, Math.min(max, Math.trunc(count || 0)))
    recoveries[c.id] = picks
  }
  const eligible = $derived(heroes.filter((c) => !c.draft && c.derived.hp > 0))
  const selected = $derived(eligible.filter((c) => !omitted[c.id]))

  function available(c: Character) {
    return Math.max(0, c.sheet.level - c.sheet.hp.diceUsed)
  }

  function rest() {
    if (!selected.length) return
    const targets = selected.map((c) => ({
      hero: c.id,
      recovery: kind === 'short' && recoveries[c.id]?.some(Boolean) ? recoveries[c.id] : undefined,
      dice: kind === 'short' ? Math.min(available(c), Math.max(0, Math.trunc(dice[c.id] || 0))) : 0,
    }))
    if (onRest) onRest(kind, targets)
    else link.send({ type: 'progress', action: { kind: 'rest', kindOfRest: kind, heroes: targets } })
    onClose()
  }
</script>

<Modal title="Отдых" width={490} {onClose}>
  <form id="rest-form" onsubmit={(e) => { e.preventDefault(); rest() }}>
    {#if diceOnly}
      <p class="muted">Отдых группы начинает мастер. Когда он начал короткий отдых, здесь можно потратить кости хитов: каждая восстанавливает хиты с учётом Телосложения, минимум 1.</p>
    {:else}
    <div class="kind">
      <button class="b" type="button" aria-pressed={kind === 'short'} onclick={() => (kind = 'short')}>Короткий</button>
      <button class="b" type="button" aria-pressed={kind === 'long'} onclick={() => (kind = 'long')}>Долгий</button>
    </div>
    <p class="muted">{kind === 'short' ? '1 час. Каждая потраченная кость восстанавливает хиты с учётом Телосложения, минимум 1. Можно отдохнуть без траты костей.' : '8 часов, включая минимум 6 часов сна. Восстанавливаются хиты, кости хитов, ячейки и способности. Следующий долгий отдых можно начать через 16 часов.'}</p>
    {/if}
    {#each heroes as c (c.id)}
      {@const canRest = !c.draft && c.derived.hp > 0}
      <div class="row">
        <label>
          {#if heroes.length > 1}<input type="checkbox" checked={canRest && !omitted[c.id]} disabled={!canRest} onchange={(e) => (omitted[c.id] = !e.currentTarget.checked)} />{/if}
          {c.sheet.name || 'Безымянный герой'}
          <small>{canRest ? `${c.derived.hp} / ${c.derived.hpMax} хитов` : c.draft ? 'Создание героя не завершено' : '0 хитов'}</small>
        </label>
        {#if kind === 'short' && canRest && !omitted[c.id]}
          <label class="dice">Кости хитов
            <input class="f" type="number" aria-label="Кости хитов · {c.sheet.name}" min="0" max={available(c)} value={dice[c.id] ?? 0}
              oninput={(e) => (dice[c.id] = e.currentTarget.valueAsNumber)} />
            <small>из {available(c)} · 1к{c.derived.hitDie}{signed(c.derived.mods[2])}</small>
          </label>
        {/if}
      </div>
      {#if kind === 'short' && canRest && !omitted[c.id] && recoverable(c).some(Boolean)}
        {@const wizard = c.sheet.class === 'wizard'}
        <div class="muted">{wizard ? 'Магическое восстановление' : 'Восстановление чародейства'} · до долгого отдыха один раз. Осталось на выбор: {budget(c)}</div>
        {#each recoverable(c) as count, i (i)}
          {#if count && (!wizard || i + 1 <= Math.ceil(c.sheet.level / 2))}
            {@const chosen = recoveries[c.id]?.[i] ?? 0}
            <label class="row">{wizard ? `Ячейки · ${i+1} круг` : 'Единицы чародейства'}
              <span class="dice">
                <button class="b sm" type="button" disabled={!chosen} onclick={() => choose(c, i, chosen - 1)}>−</button>
                {chosen} из {count}
                <button class="b sm" type="button" disabled={chosen >= count || budget(c) < i + 1} onclick={() => choose(c, i, chosen + 1)}>+</button>
              </span>
            </label>
          {/if}
        {/each}
      {/if}
    {:else}
      <p class="muted">На сцене нет героев для отдыха.</p>
    {/each}
  </form>
  {#snippet foot()}
    <button class="b" type="button" onclick={onClose}>Отмена</button>
    <button class="b primary" form="rest-form" disabled={!selected.length}>{onRest ? 'Начать привал' : diceOnly ? 'Потратить кости' : 'Завершить отдых'}</button>
  {/snippet}
</Modal>

<style>
  .kind, .dice { display: flex; align-items: center; gap: 8px; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 8px; border-top: 1px solid var(--line); padding: 8px 0; }
  .row small { color: var(--muted); display: block; }
  .dice input { width: 55px; }
  .b[aria-pressed="true"] { border-color: var(--accent); color: #fff; background: #ff640018; }
  p { margin: 8px 0; }
</style>
