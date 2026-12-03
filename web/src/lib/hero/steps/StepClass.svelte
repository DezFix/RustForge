<script lang="ts">
  import type { Character } from '../../protocol/Character'
  import type { FeatPick } from '../../protocol/FeatPick'
  import type { HeroActions } from '../heroes'
  import { abilityName, findClass, findFeat, srd } from '../srd'
  import FeatAbilities from './FeatAbilities.svelte'

  let { c, actions }: { c: Character; actions: HeroActions } = $props()
  const cl = $derived(findClass(c.sheet.class))
  const level = $derived(c.sheet.level)
  const styles = srd.feats.filter((f) => f.category === 'fightingStyle')
  const featLevels = $derived(cl ? cl.featLevels.filter((l) => l <= level) : [])

  function pickClass(id: string) {
    if (id === c.sheet.class) return
    // Всё, что зависело от класса, — заново.
    actions.edit(c, {
      class: id,
      subclass: '',
      skills: [],
      expertise: [],
      cantrips: [],
      spells: [],
      classKit: null,
      feats: c.sheet.feats.filter((f) => f.source === 'species'),
    })
  }

  function setFeat(source: string, feat: string) {
    const pick: FeatPick = { feat, source, abilities: [0, 0, 0, 0, 0, 0], spells: [], skills: [], list: feat === 'magic-initiate' ? 'wizard' : '' }
    actions.edit(c, { feats: [...c.sheet.feats.filter((f) => f.source !== source), ...(feat ? [pick] : [])] })
  }

  function setAbilities(source: string, abilities: number[]) {
    actions.edit(c, {
      feats: c.sheet.feats.map((f) => (f.source === source ? { ...f, abilities: abilities as FeatPick['abilities'] } : f)),
    })
  }

  /** Черты, доступные на уровне `l`. */
  const featsFor = (l: number) =>
    srd.feats.filter(
      (f) =>
        f.level <= l &&
        (f.category === 'general' || f.category === 'origin' || (f.category === 'epicBoon' && l >= 19)) &&
        (f.repeatable || !c.sheet.feats.some((p) => p.feat === f.id && p.source !== `level${l}`)),
    )
  const pickAt = (source: string) => c.sheet.feats.find((f) => f.source === source)
</script>

<div class="cards">
  {#each srd.classes as k (k.id)}
    <button class="choice" class:on={k.id === c.sheet.class} onclick={() => pickClass(k.id)}>
      <b>{k.name}</b>
      <small>{k.summary}</small>
      <small class="dim">к{k.hitDie} · {k.primary.map(abilityName).join(', ')}{k.spellcasting ? ' · заклинания' : ''}</small>
    </button>
  {/each}
</div>

{#if cl}
  {#if level >= 3}
    <div class="sect">{cl.subclassLabel}</div>
    <div class="cards">
      {#each cl.subclasses as s (s.id)}
        <button class="choice" class:on={s.id === c.sheet.subclass} onclick={() => actions.edit(c, { subclass: s.id })}>
          <b>{s.name}</b><small>{s.summary}</small>
        </button>
      {/each}
    </div>
  {:else}
    <p class="hint">{cl.subclassLabel} выбирается на 3 уровне.</p>
  {/if}

  {#if cl.fightingStyle > 0 && level >= cl.fightingStyle}
    <div class="sect">Боевой стиль</div>
    <div class="chips">
      {#each styles as f (f.id)}
        <button class="chip" class:on={pickAt('style')?.feat === f.id} onclick={() => setFeat('style', f.id)} title={f.summary}>{f.name}</button>
      {/each}
    </div>
    {#if pickAt('style')}<p class="hint">{findFeat(pickAt('style')!.feat)?.summary}</p>{/if}
  {/if}

  {#each featLevels as l (l)}
    {@const pick = pickAt(`level${l}`)}
    {@const feat = pick ? findFeat(pick.feat) : undefined}
    <div class="sect">Черта {l} уровня</div>
    <select class="f sel" value={pick?.feat ?? ''} onchange={(e) => setFeat(`level${l}`, (e.currentTarget as HTMLSelectElement).value)}>
      <option value="">— выберите —</option>
      {#each featsFor(l) as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
    </select>
    {#if feat && pick}
      <p class="hint">{feat.summary}</p>
      <FeatAbilities {feat} value={pick.abilities} onChange={(v) => setAbilities(`level${l}`, v)} />
    {/if}
  {/each}

  <div class="sect">Умения класса</div>
  <dl class="feats">
    {#each cl.features.filter((f) => f.level <= Math.max(level, 1) && f.name !== 'Увеличение характеристик' && f.name !== 'Эпический дар') as f (f.level + f.name)}
      <dt>{f.name} <span class="dim">· {f.level} ур.</span></dt><dd>{f.text}</dd>
    {/each}
  </dl>
  <p class="hint">Владение: доспехи — {cl.armor.length ? cl.armor.map((a) => ({ light: 'лёгкие', medium: 'средние', heavy: 'тяжёлые', shield: 'щиты' })[a]).join(', ') : 'нет'}; оружие — {cl.weaponsText}{cl.tools ? `; инструменты — ${cl.tools.toLowerCase()}` : ''}.</p>
{/if}

<style>
  .sel { max-width: 340px; }
  .feats { margin: 0; display: grid; grid-template-columns: 260px 1fr; gap: 6px 16px; font: 14.5px/1.5 var(--serif); }
  dt { color: var(--brass-hi); }
  dd { margin: 0; }
  @media (max-width: 760px) { .feats { grid-template-columns: 1fr; } dd { margin-bottom: 6px; } }
</style>
