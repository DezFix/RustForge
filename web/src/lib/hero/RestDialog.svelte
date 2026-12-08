<script lang="ts">
  import Modal from '../ui/Modal.svelte'
  import type { Character } from './character'
  import type { RestKind } from '../protocol/RestKind'
  import type { RestTarget } from '../protocol/RestTarget'
  import type { TableLink } from '../table/state.svelte'

  let { heroes, link, onClose, onRest }: { heroes: Character[]; link: TableLink; onClose: () => void; onRest?: (kind: RestKind, heroes: RestTarget[]) => void } = $props()
  let kind = $state<RestKind>('short')
  let omitted = $state<Record<string, boolean>>({})
  let dice = $state<Record<string, number>>({})
  const eligible = $derived(heroes.filter((c) => !c.draft && c.derived.hp > 0))
  const selected = $derived(eligible.filter((c) => !omitted[c.id]))

  function available(c: Character) {
    return Math.max(0, c.sheet.level - c.sheet.hp.diceUsed)
  }

  function rest() {
    if (!selected.length) return
    const targets = selected.map((c) => ({
      hero: c.id,
      dice: kind === 'short' ? Math.min(available(c), Math.max(0, Math.trunc(dice[c.id] || 0))) : 0,
    }))
    if (onRest) onRest(kind, targets)
    else link.send({ type: 'progress', action: { kind: 'rest', kindOfRest: kind, heroes: targets } })
    onClose()
  }
</script>

<Modal title="Отдых" width={490} {onClose}>
  <form id="rest-form" onsubmit={(e) => { e.preventDefault(); rest() }}>
    <div class="kind">
      <button class="b" type="button" aria-pressed={kind === 'short'} onclick={() => (kind = 'short')}>Короткий</button>
      <button class="b" type="button" aria-pressed={kind === 'long'} onclick={() => (kind = 'long')}>Долгий</button>
    </div>
    <p class="muted">{kind === 'short' ? 'Можно потратить кости хитов и восстановить доступные способности.' : 'Восстанавливает хиты, кости хитов, ячейки и способности.'}</p>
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
            <small>из {available(c)}к{c.derived.hitDie}</small>
          </label>
        {/if}
      </div>
    {:else}
      <p class="muted">На сцене нет героев для отдыха.</p>
    {/each}
  </form>
  {#snippet foot()}
    <button class="b" type="button" onclick={onClose}>Отмена</button>
    <button class="b primary" form="rest-form" disabled={!selected.length}>{onRest ? 'Начать привал' : 'Завершить отдых'}</button>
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
