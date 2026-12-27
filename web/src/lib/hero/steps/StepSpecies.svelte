<script lang="ts">
  import type { Character } from '../character'
  import type { FeatPick } from '../../protocol/dnd5e/FeatPick'
  import type { HeroActions } from '../heroes'
  import { isOwn, offered } from '../../own/own.svelte'
  import { findSpecies, srd } from '../srd'

  let { c, actions }: { c: Character; actions: HeroActions } = $props()
  const sp = $derived(findSpecies(c.sheet.species))
  const speciesFeat = $derived(c.sheet.feats.find((f) => f.source === 'species'))
  const originFeats = $derived(srd.feats.filter((f) => f.category === 'origin' && offered(f.id, speciesFeat?.feat)))

  function pickSpecies(id: string) {
    if (id === c.sheet.species) return
    // Черта вида уходит вместе с видом.
    actions.edit(c, { species: id, lineage: '', feats: c.sheet.feats.filter((f) => f.source !== 'species') })
  }

  function pickFeat(feat: string) {
    const pick: FeatPick = { feat, source: 'species', abilities: [0, 0, 0, 0, 0, 0], spells: [], skills: [], list: feat === 'magic-initiate' ? 'wizard' : '' }
    actions.edit(c, { feats: [...c.sheet.feats.filter((f) => f.source !== 'species'), pick] })
  }

  function setList(list: string) {
    actions.edit(c, { feats: c.sheet.feats.map((f) => (f.source === 'species' ? { ...f, list, spells: [] } : f)) })
  }
</script>

<div class="cards">
  {#each srd.species.filter((x) => offered(x.id, c.sheet.species)) as s (s.id)}
    <button class="choice" class:on={s.id === c.sheet.species} onclick={() => pickSpecies(s.id)}>
      <b>{s.name}{#if isOwn(s.id)}<span class="tag">мир</span>{/if}</b>
      <small>{s.summary}</small>
      <small class="dim">скорость {s.speed} фт{s.darkvision ? ` · тёмное зрение ${s.darkvision}` : ''}</small>
    </button>
  {/each}
</div>

{#if sp}
  {#if sp.lineages.length}
    <div class="sect">{sp.lineageLabel}</div>
    <div class="cards small">
      {#each sp.lineages as l (l.id)}
        <button class="choice" class:on={l.id === c.sheet.lineage} onclick={() => actions.edit(c, { lineage: l.id })}>
          <b>{l.name}</b><small>{l.summary}</small>
        </button>
      {/each}
    </div>
  {/if}

  {#if sp.originFeat}
    <div class="sect">Черта происхождения</div>
    <div class="chips">
      {#each originFeats as f (f.id)}
        <button class="chip" class:on={speciesFeat?.feat === f.id} onclick={() => pickFeat(f.id)} title={f.summary}>{f.name}</button>
      {/each}
    </div>
    {#if speciesFeat}
      <p class="hint">{originFeats.find((f) => f.id === speciesFeat.feat)?.summary}</p>
      {#if speciesFeat.feat === 'magic-initiate'}
        <div class="chips">
          {#each [['cleric', 'жреца'], ['druid', 'друида'], ['wizard', 'волшебника']] as [id, label] (id)}
            <button class="chip" class:on={speciesFeat.list === id} onclick={() => setList(id)}>список {label}</button>
          {/each}
        </div>
        <p class="hint">Заклинания черты выбираются на шаге «Заклинания».</p>
      {/if}
    {/if}
  {/if}

  <div class="sect">Черты вида</div>
  <dl class="traits">
    {#each sp.traits as t (t.name)}
      <dt>{t.name}</dt><dd>{t.text}</dd>
    {/each}
  </dl>
{/if}

<style>
  .cards.small { grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); }
  .traits { margin: 0; display: grid; grid-template-columns: 200px 1fr; gap: 6px 16px; font: 13.5px/1.5 var(--sans); }
  dt { color: var(--brass-hi); }
  dd { margin: 0; color: var(--text); }
  @media (max-width: 760px) { .traits { grid-template-columns: 1fr; } dd { margin-bottom: 6px; } }
</style>
