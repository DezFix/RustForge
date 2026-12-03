<script lang="ts">
  import type { Character } from '../../protocol/Character'
  import type { HeroActions } from '../heroes'
  import { abilityName, findBackground, findFeat, findItem, skillName, srd } from '../srd'

  let { c, actions }: { c: Character; actions: HeroActions } = $props()
  const bg = $derived(findBackground(c.sheet.background))

  function pick(id: string) {
    if (id === c.sheet.background) return
    // Бонусы и снаряжение предыстории — заново; навыки предыстории уберёт сервер.
    actions.edit(c, { background: id, bonus: [0, 0, 0, 0, 0, 0], backgroundKit: null })
  }
</script>

<div class="cards">
  {#each srd.backgrounds as b (b.id)}
    <button class="choice" class:on={b.id === c.sheet.background} onclick={() => pick(b.id)}>
      <b>{b.name}</b>
      <small>{b.summary}</small>
      <small class="dim">{b.skills.map(skillName).join(', ')} · {findFeat(b.feat)?.name}</small>
    </button>
  {/each}
</div>

{#if bg}
  <dl class="facts">
    <dt>Характеристики</dt><dd>{bg.abilities.map(abilityName).join(', ')} — +2 и +1 или +1 трижды (на шаге «Характеристики»)</dd>
    <dt>Черта</dt><dd><b>{findFeat(bg.feat)?.name}.</b> {findFeat(bg.feat)?.summary}{bg.featList ? ` Список: ${srd.classes.find((k) => k.id === bg.featList)?.name.toLowerCase()}.` : ''}</dd>
    <dt>Навыки</dt><dd>{bg.skills.map(skillName).join(', ')}</dd>
    <dt>Инструменты</dt><dd>{bg.tool}</dd>
    <dt>Снаряжение</dt>
    <dd>
      {#each bg.equipment as k (k.label)}
        <div>{k.label}: {k.items.map((i) => `${findItem(i.item)?.name ?? i.item}${i.qty > 1 ? ` ×${i.qty}` : ''}`).join(', ')}{k.items.length ? ', ' : ''}{k.gold} зм</div>
      {/each}
    </dd>
  </dl>
{/if}

<style>
  .facts { margin: 22px 0 0; display: grid; grid-template-columns: 160px 1fr; gap: 8px 16px; font: 14.5px/1.5 var(--serif); }
  dt { color: var(--brass-hi); font-variant: small-caps; letter-spacing: .06em; }
  dd { margin: 0; }
  dd b { font-weight: normal; color: var(--brass-hi); }
</style>
