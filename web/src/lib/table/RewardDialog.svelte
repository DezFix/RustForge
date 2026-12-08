<script lang="ts">
  import Modal from '../ui/Modal.svelte'
  import type { CombatReward } from '../protocol/dnd5e/CombatReward'
  import type { TableLink, TableState } from './state.svelte'

  let { reward, table, link }: { reward: CombatReward; table: TableState; link: TableLink } = $props()
  let xp = $state<Record<string, number>>({})
  const total = $derived(reward.foes.reduce((sum, foe) => sum + foe.xp, 0))

  function finish() {
    const awards = reward.awards.map((award) => ({
      hero: award.hero,
      xp: Number.isFinite(xp[award.hero]) ? Math.min(999999, Math.max(0, Math.trunc(xp[award.hero]))) : award.xp,
    }))
    link.send({ type: 'progress', action: { kind: 'finishCombat', combat: reward.combat, awards } })
    table.combatReward = null
  }
</script>

<Modal title="Награда за бой" width={460} onClose={() => (table.combatReward = null)}>
  <form id="reward-form" onsubmit={(e) => { e.preventDefault(); finish() }}>
    {#if reward.foes.length}
      <ul>
        {#each reward.foes as foe}<li>{foe.name} · {foe.xp.toLocaleString('ru')} опыта</li>{/each}
      </ul>
      <p>Всего за противников {total.toLocaleString('ru')} опыта.</p>
    {:else}
      <p class="muted">Нет побеждённых противников с наградой.</p>
    {/if}
    {#each reward.awards as award (award.hero)}
      {@const name = (table.character(award.hero)?.sheet?.name || table.character(award.hero)?.name) || 'Безымянный герой'}
      <label class="share"><span>{name}</span>
        <input class="f" type="number" min="0" max="999999" value={xp[award.hero] ?? award.xp} aria-label="Опыт · {name}"
          oninput={(e) => (xp[award.hero] = e.currentTarget.valueAsNumber)} />
      </label>
    {:else}
      <p class="muted">В бою нет героев, которым можно начислить опыт.</p>
    {/each}
  </form>
  {#snippet foot()}
    <button class="b" type="button" onclick={() => (table.combatReward = null)}>Отмена</button>
    <button class="b primary" form="reward-form">Завершить бой</button>
  {/snippet}
</Modal>

<style>
  ul { padding-left: 19px; margin: 0 0 6px; }
  p { margin: 6px 0; }
  .share { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 6px 0; border-top: 1px solid var(--line); }
  .share input { width: 105px; }
</style>
