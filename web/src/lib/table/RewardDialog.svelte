<script lang="ts">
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

<div class="veil" role="dialog" aria-modal="true" aria-label="Награда за бой">
  <form class="box" onsubmit={(e) => { e.preventDefault(); finish() }}>
    <h2>Награда за бой</h2>
    {#if reward.foes.length}
      <ul>
        {#each reward.foes as foe}<li>{foe.name} · {foe.xp.toLocaleString('ru')} опыта</li>{/each}
      </ul>
      <p>Всего за противников {total.toLocaleString('ru')} опыта.</p>
    {:else}
      <p class="muted">Нет побеждённых противников с наградой.</p>
    {/if}
    {#each reward.awards as award (award.hero)}
      {@const name = table.character(award.hero)?.sheet.name || 'Безымянный герой'}
      <label class="share"><span>{name}</span>
        <input class="f" type="number" min="0" max="999999" value={xp[award.hero] ?? award.xp} aria-label="Опыт · {name}"
          oninput={(e) => (xp[award.hero] = e.currentTarget.valueAsNumber)} />
      </label>
    {:else}
      <p class="muted">В бою нет героев, которым можно начислить опыт.</p>
    {/each}
    <div class="btns">
      <button class="b gold">Завершить бой</button>
      <button class="b ghost" type="button" onclick={() => (table.combatReward = null)}>Отмена</button>
    </div>
  </form>
</div>

<style>
  .veil { position: fixed; inset: 0; z-index: 60; display: grid; place-items: center; background: #000b; }
  .box { width: min(460px, 94vw); max-height: 85vh; overflow: auto; padding: 20px; border: 1px solid var(--seam2); border-radius: 6px; background: #221910; }
  h2 { margin: 0 0 12px; color: var(--brass-hi); }
  ul { padding-left: 19px; }
  .share { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 6px 0; border-top: 1px solid var(--seam2); }
  .share input { width: 105px; }
  .btns { display: flex; gap: 8px; justify-content: flex-end; margin-top: 14px; }
</style>
