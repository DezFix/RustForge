<!-- Повышение уровня: хиты, подкласс, характеристики,
     заклинания, навыки и черты. Каждый раздел показывает только то, что даёт
     новый уровень. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import Modal from '../ui/Modal.svelte'
  import type { Character } from './character'
  import type { TableLink } from '../table/state.svelte'
  import FeatAbilities from './steps/FeatAbilities.svelte'
  import type { FeatPick } from '../protocol/dnd5e/FeatPick'
  import type { Skill } from '../protocol/dnd5e/Skill'
  import { findBackground, classSpells, findClass, findSpell, signed, srd } from './srd'

  let { c, link, afterRest = false, onClose }: { c: Character; link: TableLink; afterRest?: boolean; onClose: () => void } = $props()
  const cl = $derived(findClass(c.sheet.class))
  const next = $derived(c.sheet.level + 1)
  const con = $derived(c.derived.mods[2])
  const avg = $derived(Math.floor(c.derived.hitDie / 2) + 1)
  const features = $derived(cl?.features.filter((f) => f.level === next) ?? [])

  let rollHp = $state(false)
  let pickedSub = $state('')
  const chooseSub = $derived(next >= 3 && !c.sheet.subclass && !!cl?.subclasses.length)
  const sub = $derived(cl?.subclasses.find((s) => s.id === (c.sheet.subclass || pickedSub)))
  const subFeatures = $derived(sub?.features.filter((f) => f.level === next || (chooseSub && f.level <= next)) ?? [])

  // Характеристики: +2 в одну или +1 в две (вместо черты).
  const asi = $derived(!!cl?.featLevels.includes(next))
  let feat = $state('ability-score-improvement')
  let points = $state<number[]>([0, 0, 0, 0, 0, 0])
  const feats = $derived(srd.feats.filter(f => f.level <= next && f.category !== 'fightingStyle'
    && (f.repeatable || (findBackground(c.sheet.background)?.feat !== f.id && !c.sheet.feats.some(p => p.feat === f.id)))))
  let initiateList = $state('wizard')
  let initiateSpells = $state<string[]>([])
  const selectedFeat = $derived(feats.find(f => f.id === feat))

  // Заклинания класса.
  const casting = $derived(cl?.spellcasting ?? null)
  // svelte-ignore state_referenced_locally
  let cantrips = $state<string[]>([...c.sheet.cantrips])
  // svelte-ignore state_referenced_locally
  let spells = $state<string[]>([...c.sheet.spells])
  const maxCantrips = $derived(casting?.cantrips?.[next - 1] ?? cantrips.length)
  const maxSpells = $derived(casting?.prepared?.[next - 1] ?? spells.length)
  const maxLevel = $derived(casting?.kind === 'half' ? Math.ceil(next / 4) : Math.min(casting?.kind === 'pact' ? 5 : 9, Math.ceil(next / 2)))
  const spellList = $derived(cl ? classSpells(cl.id, [0]) : [])
  const levelSpells = $derived(cl ? classSpells(cl.id, Array.from({ length: maxLevel }, (_, i) => i + 1)) : [])
  function toggle(list: string[], id: string, max: number) {
    return list.includes(id) ? list.filter((x) => x !== id) : list.length < max ? [...list, id] : list
  }

  // Навыки: новые владения и экспертиза, если класс их даёт на этом уровне.
  const expert = $derived(cl?.expertise.find((e) => e.level === next)?.value ?? 0)
  // svelte-ignore state_referenced_locally
  let expertise = $state<Skill[]>([...c.sheet.expertise])
  function toggleExpert(sk: Skill) {
    expertise = expertise.includes(sk) ? expertise.filter((x) => x !== sk) : expertise.length < expert ? [...expertise, sk] : expertise
  }

  let submittedLevel = $state<number | null>(null)
  $effect(() => {
    if (submittedLevel !== null && c.sheet.level > submittedLevel) onClose()
  })

  function finish() {
    submittedLevel = c.sheet.level
    const picks: FeatPick[] | undefined = asi && selectedFeat
      ? [...c.sheet.feats, { feat, source: `level${next}`, abilities: points as FeatPick['abilities'], spells: feat === 'magic-initiate' ? initiateSpells : [], skills: [], list: feat === 'magic-initiate' ? initiateList : '' }]
      : undefined
    link.send({
      type: 'levelUp',
      id: c.id,
      rollHp,
      subclass: chooseSub ? pickedSub : undefined,
      cantrips: casting ? cantrips : undefined,
      spells: casting ? spells : undefined,
      feats: picks,
      expertise: expert || expertise.length !== c.sheet.expertise.length ? expertise : undefined,
    })
  }
</script>

<Modal title="Повышение уровня" width={760} {onClose}>
  <h2>{c.sheet.name}: {cl?.name} {c.sheet.level} → {next}</h2>
  <section>
    <h3>Хиты</h3>
    <p class="muted">Кость к{c.derived.hitDie} {signed(con)} Тел.</p>
    <div class="row">
      <button class="b sm" class:on={!rollHp} onclick={() => (rollHp = false)}>Среднее: {avg + con}</button>
      <button class="b sm" class:on={rollHp} onclick={() => (rollHp = true)}>Бросок к{c.derived.hitDie} {signed(con)}</button>
    </div>
  </section>
  {#if chooseSub && cl}
    <section>
      <h3>{cl.subclassLabel}: выберите</h3>
      <div class="subs">
        {#each cl.subclasses as s (s.id)}
          <button class="sub" class:on={pickedSub === s.id} onclick={() => (pickedSub = s.id)}><b>{s.name}</b><small>{s.summary}</small></button>
        {/each}
      </div>
    </section>
  {/if}
  {#if features.length || subFeatures.length}
    <section>
      <h3>Новые умения</h3>
      <ul>{#each [...features, ...subFeatures] as f}<li><b>{f.name}.</b> {f.text}</li>{/each}</ul>
    </section>
  {/if}
  {#if asi}
    <section>
      <label class="lbl">Черта {next} уровня
        <select class="f" bind:value={feat} onchange={() => (points = [0, 0, 0, 0, 0, 0])}>
          {#each feats as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
        </select>
      </label>
      {#if selectedFeat}
        <p>{selectedFeat.summary}</p>
        {#if feat === 'magic-initiate'}
          <label class="lbl">Список заклинаний
            <select class="f" bind:value={initiateList} onchange={() => (initiateSpells = [])}>
              <option value="cleric">Жрец</option><option value="druid">Друид</option><option value="wizard">Волшебник</option>
            </select>
          </label>
          {#each [0, 1] as circle}
            {@const limit = circle === 0 ? 2 : 1}
            {@const count = initiateSpells.filter(id => findSpell(id)?.level === circle).length}
            <p>{circle === 0 ? 'Заговоры' : 'Заклинание 1 круга'} · {count} / {limit}</p>
            <div class="spells">
              {#each classSpells(initiateList, [circle]) as sp (sp.id)}
                {@const on = initiateSpells.includes(sp.id)}
                <button class="sp" class:on disabled={!on && count >= limit} title={sp.summary}
                  onclick={() => (initiateSpells = toggle(initiateSpells, sp.id, 3))}>{sp.name}</button>
              {/each}
            </div>
          {/each}
        {/if}
        <FeatAbilities feat={selectedFeat} value={points} onChange={(v) => (points = v)} />
      {/if}
    </section>
  {/if}
  {#if casting}
    <section>
      <h3>Заклинания</h3>
      <p class="muted">Заговоры: {cantrips.length} / {maxCantrips}, заклинания: {spells.length} / {maxSpells}.</p>
      <div class="spells">
        {#each spellList as sp (sp.id)}
          <button class="sp" class:on={cantrips.includes(sp.id)} disabled={!cantrips.includes(sp.id) && cantrips.length >= maxCantrips}
            onclick={() => (cantrips = toggle(cantrips, sp.id, maxCantrips))} title={sp.summary}>{sp.name}</button>
        {/each}
        {#each levelSpells as sp (sp.id)}
          <button class="sp" class:on={spells.includes(sp.id)} disabled={!spells.includes(sp.id) && spells.length >= maxSpells}
            onclick={() => (spells = toggle(spells, sp.id, maxSpells))} title={`${sp.name} — ${findSpell(sp.id)?.summary ?? ''}`}>{sp.name}</button>
        {/each}
      </div>
    </section>
  {/if}
  {#if expert}
    <section>
      <h3>Экспертиза</h3>
      <p class="muted">Выберите до {expert}: отмечено {expertise.length}.</p>
      <div class="spells">
        {#each (c.derived.skills.filter(s => s.prof !== 'none').map(s => s.skill)) as sk (sk)}
          <button class="sp" class:on={expertise.includes(sk)} onclick={() => toggleExpert(sk)}>{srd.meta.skills.find((s) => s.id === sk)?.name ?? sk}</button>
        {/each}
      </div>
    </section>
  {/if}
  {#if afterRest}<p class="note">Правило мира: уровень повышается только после долгого отдыха. Мастер может повысить и без него.</p>{/if}
  {#snippet foot()}
    <button class="b" onclick={onClose}>Отмена</button>
    <button class="b primary" disabled={(chooseSub && !pickedSub) || (asi && (!selectedFeat || points.reduce((a, b) => a + b, 0) !== selectedFeat.abilityPoints || (feat === 'magic-initiate' && initiateSpells.length !== 3)))} onclick={finish}><Icon name="up" size={14} />Повысить до {next}</button>
  {/snippet}
</Modal>

<style>
  h2 { font: 600 19px var(--serif); color: var(--text); margin: 0; }
  h3 { margin: 0 0 6px; font: 600 14px var(--sans); color: var(--brass); }
  section { border-top: 1px solid var(--line); padding-top: 8px; display: flex; flex-direction: column; gap: 6px; }
  ul { margin: 0; padding-left: 20px; font-size: 13.5px; line-height: 1.5; }
  b { color: var(--brass-hi); }
  p { margin: 0; }
  .row { display: flex; gap: 6px; flex-wrap: wrap; align-items: flex-end; }
  .b.on { border-color: var(--accent); box-shadow: 0 0 6px #ff640044 inset; }
  .subs { display: grid; gap: 6px; }
  .sub { text-align: left; display: grid; gap: 2px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; padding: 6px 10px; color: var(--text); cursor: pointer; }
  .sub:hover { border-color: var(--line-hi); }
  .sub.on { border-color: var(--accent); box-shadow: 0 0 6px #ff640055 inset; }
  .sub small { color: var(--muted); font-size: 12px; }
  .lbl { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--muted); }
  .spells { display: flex; flex-wrap: wrap; gap: 4px; max-height: 160px; overflow: auto; }
  .sp { background: var(--panel-2); border: 1px solid var(--line); border-radius: 4px; padding: 3px 7px; color: var(--text); font-size: 12.5px; cursor: pointer; }
  .sp.on { border-color: var(--accent); background: #ff640018; }
  .sp:disabled { opacity: .45; cursor: default; }
</style>
