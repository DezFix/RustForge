<script lang="ts">
  import type { Character } from '../character'
  import type { FeatPick } from '../../protocol/dnd5e/FeatPick'
  import type { HeroActions } from '../heroes'
  import { abilityName, findClass, findFeat, masteryPicks, srd } from '../srd'
  import { isOwn, offered } from '../../own/own.svelte'
  import FeatAbilities from './FeatAbilities.svelte'
  import MasteryPicker from './MasteryPicker.svelte'
  import OptionPicker from './OptionPicker.svelte'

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
      masteries: [],
      cantrips: [],
      spells: [],
      options: {},
      classKit: null,
      feats: c.sheet.feats.filter((f) => f.source === 'species'),
    })
    // Хиты за уровни — по кости хитов нового класса.
    if (c.draft && level > 1) actions.startLevel(c, level)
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
        f.level <= l && offered(f.id, pickAt(`level${l}`)?.feat) &&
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
  {#if c.draft}
    <div class="sect">Начальный уровень</div>
    <div class="start">
      <select class="f" value={level} aria-label="Начальный уровень"
        onchange={(e) => actions.startLevel(c, Number(e.currentTarget.value))}>
        {#each Array.from({ length: 20 }, (_, i) => i + 1) as l (l)}<option value={l}>{l} уровень</option>{/each}
      </select>
      <small class="dim">Обычно герои начинают с 1 уровня; выше — если так решил мастер. Хиты за уровни — среднее кости хитов. Подкласс, черты, заклинания и прочее, что дают уровни, выбираются ниже и на следующих шагах.</small>
    </div>
  {/if}
  {#if level >= 3}
    <div class="sect">{cl.subclassLabel}</div>
    <div class="cards">
      {#each cl.subclasses.filter((x) => offered(x.id, c.sheet.subclass)) as s (s.id)}
        <button class="choice" class:on={s.id === c.sheet.subclass} onclick={() => actions.edit(c, { subclass: s.id })}>
          <b>{s.name}{#if isOwn(s.id)}<span class="tag">мир</span>{/if}</b><small>{s.summary}</small>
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

  {#if masteryPicks(cl.id, level) > 0}
    <MasteryPicker classes={[cl.id]} max={masteryPicks(cl.id, level)} value={c.sheet.masteries ?? []} onChange={(v) => actions.edit(c, { masteries: v })} />
  {/if}

  <OptionPicker hero={c.sheet} value={c.sheet.options ?? {}} onChange={(v) => actions.edit(c, { options: v })} />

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
  .start { display: flex; gap: 12px; align-items: center; }
  .start select { width: auto; }
  .feats { margin: 0; display: grid; grid-template-columns: 260px 1fr; gap: 6px 16px; font: 13.5px/1.5 var(--sans); }
  dt { color: var(--brass-hi); }
  dd { margin: 0; }
  @media (max-width: 760px) { .feats { grid-template-columns: 1fr; } dd { margin-bottom: 6px; } }
</style>
