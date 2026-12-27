<script lang="ts">
  import Modal from '../ui/Modal.svelte'
  import type { Character } from './character'
  import { classLevel, signed } from './srd'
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
  /** Кости других размеров: у героя с несколькими классами. */
  let others = $state<Record<string, Record<string, number>>>({})
  let recoveries = $state<Record<string, number[]>>({})

  /** Уровень друида круга земли, которому доступно восстановление. */
  function land(c: Character) {
    const s = c.sheet
    const circle = s.class === 'druid' ? s.subclass : s.multi?.find((m) => m.class === 'druid')?.subclass
    const level = classLevel(s, 'druid')
    return circle === 'land' && level >= 6 ? level : 0
  }
  /** Сколько кругов ячеек вернут волшебник и друид круга земли. */
  const circles = (c: Character) => Math.ceil(classLevel(c.sheet, 'wizard') / 2) + Math.ceil(land(c) / 2)
  /** Сколько очков чародейства вернёт чародей. */
  const sorcery = (c: Character) => (classLevel(c.sheet, 'sorcerer') >= 5 ? Math.floor(classLevel(c.sheet, 'sorcerer') / 2) : 0)

  /** Что можно вернуть: пять кругов ячеек (если положены) и очки чародейства последними. */
  function recoverable(c: Character) {
    const s = c.sheet
    if (s.resourcesSpent['rest-recovery']) return []
    return [...(circles(c) ? s.slotsUsed.slice(0, 5) : []), ...(sorcery(c) ? [s.resourcesSpent.sorcery ?? 0] : [])]
  }
  /** Последняя строка — очки чародейства, а не ячейки. */
  const isPoints = (c: Character, i: number) => sorcery(c) > 0 && i === recoverable(c).length - 1

  function budget(c: Character, i: number) {
    const picks = recoveries[c.id] ?? []
    if (isPoints(c, i)) return sorcery(c) - (picks[i] ?? 0)
    return circles(c) - picks.reduce((total, n, k) => total + (isPoints(c, k) ? 0 : n * (k + 1)), 0)
  }

  function choose(c: Character, i: number, count: number) {
    const available = recoverable(c)
    const picks = recoveries[c.id] ?? available.map(() => 0)
    const max = Math.min(available[i], picks[i] + Math.floor(budget(c, i) / (isPoints(c, i) ? 1 : i + 1)))
    picks[i] = Math.max(0, Math.min(max, Math.trunc(count || 0)))
    recoveries[c.id] = picks
  }
  const eligible = $derived(heroes.filter((c) => !c.draft && c.derived.hp > 0))
  const selected = $derived(eligible.filter((c) => !omitted[c.id]))

  const clamp = (n: number | undefined, max: number) => Math.min(max, Math.max(0, Math.trunc(n || 0)))
  const spent = (c: Character, i: number, die: number) => (i ? others[c.id]?.[die] : dice[c.id]) ?? 0
  function spend(c: Character, i: number, die: number, n: number) {
    if (i) others[c.id] = { ...others[c.id], [die]: n }
    else dice[c.id] = n
  }
  /** Кости не первого размера, которые герой тратит. */
  function otherDice(c: Character) {
    const list = c.derived.hitDice.slice(1).map((d): [string, number] => [String(d.die), clamp(others[c.id]?.[d.die], d.left)])
    const used = list.filter(([, n]) => n > 0)
    return kind === 'short' && used.length ? Object.fromEntries(used) : undefined
  }

  function rest() {
    if (!selected.length) return
    const targets = selected.map((c) => ({
      hero: c.id,
      recovery: kind === 'short' && recoveries[c.id]?.some(Boolean) ? recoveries[c.id] : undefined,
      dice: kind === 'short' ? clamp(dice[c.id], c.derived.hitDice[0]?.left ?? 0) : 0,
      otherDice: otherDice(c),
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
      <button class="b" type="button" data-tour="rest-short" aria-pressed={kind === 'short'} onclick={() => (kind = 'short')}>Короткий</button>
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
          <div class="sizes">
            {#each c.derived.hitDice as d, i (d.die)}
              <label class="dice">{i ? '' : 'Кости хитов'}
                <input class="f" type="number" aria-label="Кости хитов к{d.die} · {c.sheet.name}" min="0" max={d.left} value={spent(c, i, d.die)}
                  oninput={(e) => spend(c, i, d.die, e.currentTarget.valueAsNumber)} />
                <small>из {d.left} · 1к{d.die}{signed(c.derived.mods[2])}</small>
              </label>
            {/each}
          </div>
        {/if}
      </div>
      {#if kind === 'short' && canRest && !omitted[c.id] && recoverable(c).some(Boolean)}
        {@const names = [...(classLevel(c.sheet, 'wizard') ? ['Магическое восстановление'] : []), ...(land(c) ? ['Естественное восстановление'] : []), ...(sorcery(c) ? ['Восстановление чародейства'] : [])]}
        <div class="muted">{names.join(', ')} · до долгого отдыха один раз.{circles(c) ? ` Кругов на выбор: ${budget(c, 0)}.` : ''}{sorcery(c) ? ` Очков на выбор: ${budget(c, recoverable(c).length - 1)}.` : ''}</div>
        {#each recoverable(c) as count, i (i)}
          {@const points = isPoints(c, i)}
          {#if count && (points || i + 1 <= circles(c))}
            {@const chosen = recoveries[c.id]?.[i] ?? 0}
            <label class="row">{points ? 'Очки чародейства' : `Ячейки · ${i + 1} круг`}
              <span class="dice">
                <button class="b sm" type="button" disabled={!chosen} onclick={() => choose(c, i, chosen - 1)}>−</button>
                {chosen} из {count}
                <button class="b sm" type="button" disabled={chosen >= count || budget(c, i) < (points ? 1 : i + 1)} onclick={() => choose(c, i, chosen + 1)}>+</button>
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
  .sizes { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; }
  .dice input { width: 55px; }
  .b[aria-pressed="true"] { border-color: var(--accent); color: #fff; background: #ff640018; }
  p { margin: 8px 0; }
</style>
