<script lang="ts">
  import type { Character } from '../character'
  import type { HeroActions } from '../heroes'
  import { isOwn, offered } from '../../own/own.svelte'
  import { abilityName, findBackground, findFeat, findItem, skillName, srd } from '../srd'

  let { c, actions }: { c: Character; actions: HeroActions } = $props()
  const bg = $derived(findBackground(c.sheet.background))
  /** Стандартные языки SRD 5.2.1 без Общего: герой выбирает два. */
  const standard = srd.meta.languages.slice(1, 10)
  const langs = $derived(c.sheet.languages ?? [])
  function setLanguage(i: number, value: string) {
    const next = [...langs]
    next[i] = value
    actions.edit(c, { languages: next.filter((l, k) => l && next.indexOf(l) === k) })
  }

  function pick(id: string) {
    if (id === c.sheet.background) return
    // Бонусы и снаряжение предыстории — заново; навыки предыстории уберёт сервер.
    actions.edit(c, { background: id, bonus: [0, 0, 0, 0, 0, 0], backgroundKit: null })
  }
</script>

<div class="cards">
  {#each srd.backgrounds.filter((x) => offered(x.id, c.sheet.background)) as b (b.id)}
    <button class="choice" class:on={b.id === c.sheet.background} onclick={() => pick(b.id)}>
      <b>{b.name}{#if isOwn(b.id)}<span class="tag">мир</span>{/if}</b>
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
    <dt>Языки</dt>
    <dd class="langs">Общий
      {#each [0, 1] as i (i)}
        <select class="f" value={langs[i] ?? ''} aria-label="Язык {i + 1}" onchange={(e) => setLanguage(i, e.currentTarget.value)}>
          <option value="">— язык на выбор —</option>
          {#each standard as l (l)}<option value={l} disabled={langs.includes(l) && langs[i] !== l}>{l}</option>{/each}
        </select>
      {/each}
      <small class="dim">По правилам герой знает Общий и ещё два стандартных языка.</small>
    </dd>
    <dt>Снаряжение</dt>
    <dd>
      {#each bg.equipment as k (k.label)}
        <div>{k.label}: {k.items.map((i) => `${findItem(i.item)?.name ?? i.item}${i.qty > 1 ? ` ×${i.qty}` : ''}`).join(', ')}{k.items.length ? ', ' : ''}{k.gold} зм</div>
      {/each}
    </dd>
  </dl>
{/if}

<style>
  .facts { margin: 22px 0 0; display: grid; grid-template-columns: 160px 1fr; gap: 8px 16px; font: 13.5px/1.5 var(--sans); }
  dt { color: var(--brass-hi); letter-spacing: .06em; }
  dd { margin: 0; }
  .langs { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .langs select { width: auto; }
  .langs small { flex-basis: 100%; }
  dd b { font-weight: normal; color: var(--brass-hi); }
</style>
