<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { Character } from '../../protocol/Character'
  import type { TableState } from '../../table/state.svelte'
  import { STEPS, type HeroActions } from '../heroes'
  import { ABILITIES, abilityShort, findSpell, signed, skillName } from '../srd'

  let { c, actions, onGo, onSheet }: { c: Character; actions: HeroActions; table: TableState; onGo: (n: number) => void; onSheet: () => void } = $props()
  const d = $derived(c.derived)
  const issues = $derived(d.issues)
  const spells = $derived([...c.sheet.cantrips, ...c.sheet.spells].map((id) => findSpell(id)?.name).filter(Boolean))
</script>

{#if issues.length}
  <div class="todo">
    <div class="sect">Осталось выбрать</div>
    <ul>
      {#each issues as i (i.step + i.text)}
        <li><button class="lnk" onclick={() => onGo(i.step)}>{STEPS[i.step - 1]}</button> — {i.text}</li>
      {/each}
    </ul>
  </div>
{:else}
  <p class="ready"><Icon name="check" size={18} />Всё на месте — герой готов к игре.</p>
{/if}

<div class="sum">
  <div class="abil">
    {#each ABILITIES as a, i (a)}
      <div><span class="rub2">{abilityShort(a)}</span><b>{d.scores[i]}</b><span class="m">{signed(d.mods[i])}</span></div>
    {/each}
  </div>
  <dl>
    <dt>Атаки</dt>
    <dd>{d.attacks.map((x) => `${x.name} ${signed(x.toHit)}, ${x.damage}`).join(' · ')}</dd>
    <dt>Навыки</dt>
    <dd>{d.skills.filter((x) => x.prof !== 'none').map((x) => `${skillName(x.skill)} ${signed(x.bonus)}${x.prof === 'expert' ? ' (комп.)' : ''}`).join(', ')}</dd>
    {#if spells.length}<dt>Заклинания</dt><dd>{spells.join(', ')}</dd>{/if}
    <dt>Снаряжение</dt>
    <dd>{c.sheet.inventory.map((i) => (i.qty > 1 ? `${i.name} ×${i.qty}` : i.name)).join(', ') || '—'} · {c.sheet.coins.gp} зм</dd>
  </dl>
</div>

<div class="acts">
  {#if c.draft}
    <button class="b gold big" disabled={issues.length > 0} onclick={() => actions.link.send({ type: 'finishCharacter', id: c.id })}>
      <Icon name="check" size={17} />Герой готов
    </button>
    <button class="b" onclick={() => actions.link.send({ type: 'rerollCharacter', id: c.id })} title="Собрать другого случайного героя">
      <Icon name="refresh" size={16} />Перегенерировать
    </button>
  {:else}
    <button class="b gold big" onclick={onSheet}><Icon name="scroll" size={17} />Открыть лист</button>
  {/if}
  <button class="b" onclick={() => actions.export(c)}><Icon name="download" size={16} />Экспорт JSON</button>
</div>

<style>
  .todo ul { margin: 0; padding-left: 20px; font: 15px/1.7 var(--serif); }
  .lnk { background: none; border: 0; padding: 0; color: var(--brass-hi); cursor: pointer; font: inherit; border-bottom: 1px dotted var(--brass-lo); }
  .ready { display: flex; align-items: center; gap: 8px; color: #a8e0b0; font: 17px var(--serif); }
  .sum { margin-top: 18px; }
  .abil { display: grid; grid-template-columns: repeat(6, 1fr); gap: 10px; max-width: 620px; }
  .abil div { display: flex; flex-direction: column; align-items: center; padding: 8px 0; border: 1px solid var(--seam2); border-radius: 4px; background: #120d0a; }
  .rub2 { font: 12px var(--serif); font-variant: small-caps; letter-spacing: .1em; color: var(--muted); }
  .abil b { font: 26px var(--serif); font-weight: normal; }
  .m { color: var(--brass-hi); font: 14px var(--serif); }
  dl { display: grid; grid-template-columns: 130px 1fr; gap: 8px 16px; font: 15px/1.5 var(--serif); margin: 18px 0 0; }
  dt { color: var(--brass-hi); font-variant: small-caps; letter-spacing: .06em; }
  dd { margin: 0; }
  .acts { display: flex; gap: 10px; margin-top: 24px; flex-wrap: wrap; }
  .big { height: 42px; padding: 0 24px; font-size: 16px; }
</style>
