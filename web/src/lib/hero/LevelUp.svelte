<!-- Повышение уровня по шагам: хиты, подкласс, новые умения, боевой стиль, черта,
     навыки, заклинания, итог. Показываются только шаги, которые даёт новый
     уровень. До кнопки «Повысить» лист не меняется; бросок хитов один — его
     помнит сервер (`sheet.levelHp`). -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import Modal from '../ui/Modal.svelte'
  import type { Character } from './character'
  import type { TableLink } from '../table/state.svelte'
  import FeatAbilities from './steps/FeatAbilities.svelte'
  import MasteryPicker from './steps/MasteryPicker.svelte'
  import type { FeatPick } from '../protocol/dnd5e/FeatPick'
  import type { Skill } from '../protocol/dnd5e/Skill'
  import { abilityName, ABILITIES, classSpells, findBackground, findClass, findFeat, findSpecies, findSpell, masteryPicks, modifier, signed, skillName, srd } from './srd'

  let { c, link, afterRest = false, onClose }: { c: Character; link: TableLink; afterRest?: boolean; onClose: () => void } = $props()
  const s = $derived(c.sheet)
  const cl = $derived(findClass(s.class))
  const next = $derived(s.level + 1)
  const con = $derived(c.derived.mods[2])
  const die = $derived(c.derived.hitDie)
  const avg = $derived(Math.floor(die / 2) + 1)
  const blank = (): number[] => [0, 0, 0, 0, 0, 0]

  // Хиты: среднее выбирают, бросок делает и запоминает сервер.
  let average = $state(false)
  const thrown = $derived(s.levelHp ?? null)
  const gain = $derived(thrown ?? (average ? avg : null))

  // Подкласс.
  let pickedSub = $state('')
  const chooseSub = $derived(next >= 3 && !s.subclass && !!cl?.subclasses.length)
  const sub = $derived(cl?.subclasses.find((x) => x.id === (s.subclass || pickedSub)))

  // Новые умения класса и подкласса; то, что выбирают на своих шагах, не повторяем.
  const OWN_STEP = ['Увеличение характеристик', 'Эпический дар', 'Боевой стиль']
  const features = $derived([
    ...(cl?.features.filter((f) => f.level === next && !OWN_STEP.includes(f.name)) ?? []),
    ...(sub?.features.filter((f) => f.level === next || (chooseSub && f.level <= next)) ?? []),
  ])

  // Боевой стиль.
  const chooseStyle = $derived(!!cl && cl.fightingStyle > 0 && next >= cl.fightingStyle && !s.feats.some((f) => f.source === 'style'))
  const styles = $derived(srd.feats.filter((f) => f.category === 'fightingStyle' && !s.feats.some((p) => p.feat === f.id)))
  let style = $state('')

  // «Оружейное мастерство»: на новом уровне может добавиться вид оружия.
  const masteryMax = $derived(masteryPicks(s.class, next))
  const chooseMastery = $derived(masteryMax > (s.masteries ?? []).length)
  // svelte-ignore state_referenced_locally
  let masteries = $state<string[]>([...(c.sheet.masteries ?? [])])

  // Черта уровня.
  const asi = $derived(!!cl?.featLevels.includes(next))
  let feat = $state('ability-score-improvement')
  let points = $state<number[]>(blank())
  let initiateList = $state('wizard')
  let initiateSpells = $state<string[]>([])
  const feats = $derived(srd.feats
    .filter((f) => f.level <= next && f.category !== 'fightingStyle'
      && (f.repeatable || (findBackground(s.background)?.feat !== f.id && !s.feats.some((p) => p.feat === f.id))))
    .sort((a, b) => b.level - a.level))
  const selectedFeat = $derived(asi ? feats.find((f) => f.id === feat) : undefined)
  const initiate = $derived(asi && feat === 'magic-initiate')
  const featOk = $derived(!!selectedFeat && points.reduce((a, b) => a + b, 0) === selectedFeat.abilityPoints && (!initiate || initiateSpells.length === 3))

  // Навыки: класс, подкласс, черта «Одарённый» и всё, что герой ещё не выбрал.
  const skillsNeed = $derived(Math.max(0, c.derived.skillPicks - s.skills.length
    + (cl?.skillBonus ?? []).filter((b) => b.level === next).reduce((n, b) => n + b.value, 0)
    + (chooseSub ? sub?.skills ?? 0 : 0) + (asi && feat === 'skilled' ? 3 : 0)))
  const bgSkills = $derived(findBackground(s.background)?.skills ?? [])
  const species = $derived(findSpecies(s.species))
  const anySkill = $derived(cl?.skills.from.length === 0 || species?.skillChoice?.from.length === 0 || (next >= 3 && !!sub?.skills)
    || (asi && feat === 'skilled') || s.feats.some((f) => f.feat === 'skilled') || findBackground(s.background)?.feat === 'skilled')
  const allowedSkills = $derived(new Set<Skill>([...(cl?.skills.from ?? []), ...(species?.skillChoice?.from ?? [])]))
  const haveSkills = $derived(new Set<Skill>([...bgSkills, ...s.skills]))
  let skillPicks = $state<Skill[]>([])
  const newSkills = $derived(skillPicks.slice(0, skillsNeed).filter((x) => !haveSkills.has(x) && (anySkill || allowedSkills.has(x))))
  // Компетентность.
  const expertNeed = $derived(Math.max(0, c.derived.expertisePicks + (cl?.expertise.find((e) => e.level === next)?.value ?? 0) - s.expertise.length))
  let expertPicks = $state<Skill[]>([])
  const proficient = $derived([...haveSkills, ...newSkills])
  const newExpert = $derived(expertPicks.filter((x) => proficient.includes(x) && !s.expertise.includes(x)).slice(0, expertNeed))

  // Заклинания класса.
  const casting = $derived(cl?.spellcasting ?? null)
  // svelte-ignore state_referenced_locally
  let cantrips = $state<string[]>([...c.sheet.cantrips])
  // svelte-ignore state_referenced_locally
  let spells = $state<string[]>([...c.sheet.spells])
  const maxCantrips = $derived(casting?.cantrips?.[next - 1] ?? 0)
  const maxSpells = $derived(casting?.prepared?.[next - 1] ?? 0)
  const circleAt = (level: number) =>
    casting?.kind === 'half' ? Math.ceil(level / 4) : Math.min(casting?.kind === 'pact' ? 5 : 9, Math.ceil(level / 2))
  const circles = $derived(casting ? Array.from({ length: circleAt(next) }, (_, i) => i + 1) : [])

  const toggle = <T,>(list: T[], id: T, max: number): T[] =>
    list.includes(id) ? list.filter((x) => x !== id) : list.length < max ? [...list, id] : list

  /** Хиты сверх кости и Телосложения: вид героя и уже выбранный подкласс. */
  const extraHp = $derived((species?.hpPerLevel ?? 0) + (chooseSub ? 0 : sub?.hpPerLevel ?? 0))
  const hpFor = (roll: number) => Math.max(1, roll + con) + extraHp
  /** Откуда прибавка хитов сверх кости: только настоящие источники («Дварфийская выносливость»). */
  const extraHpText = $derived([
    ...(species?.hpPerLevel ? [`+${species.hpPerLevel} за «${species.traits.find((t) => /выносливост|хит/i.test(t.name + ' ' + t.text))?.name ?? species.name}»`] : []),
    ...(!chooseSub && sub?.hpPerLevel ? [`+${sub.hpPerLevel} за «${sub.name}»`] : []),
  ].join(', '))
  interface Step { id: 'hp' | 'sub' | 'new' | 'style' | 'mastery' | 'feat' | 'skills' | 'spells' | 'sum'; label: string; ok: boolean; value: string }
  const steps = $derived<Step[]>([
    { id: 'hp', label: 'Хиты', ok: gain !== null, value: gain === null ? '' : `+${hpFor(gain)}` },
    ...(chooseSub && cl ? [{ id: 'sub' as const, label: cl.subclassLabel, ok: !!sub, value: sub?.name ?? '' }] : []),
    ...(features.length ? [{ id: 'new' as const, label: 'Новые умения', ok: true, value: String(features.length) }] : []),
    ...(chooseStyle ? [{ id: 'style' as const, label: 'Боевой стиль', ok: !!style, value: findFeat(style)?.name ?? '' }] : []),
    ...(chooseMastery ? [{ id: 'mastery' as const, label: 'Мастерство', ok: masteries.length === masteryMax, value: `${masteries.length} из ${masteryMax}` }] : []),
    ...(asi ? [{ id: 'feat' as const, label: 'Черта', ok: featOk, value: selectedFeat?.name ?? '' }] : []),
    ...(skillsNeed || expertNeed ? [{
      id: 'skills' as const, label: 'Навыки', ok: newSkills.length === skillsNeed && newExpert.length === expertNeed,
      value: `${newSkills.length + newExpert.length} из ${skillsNeed + expertNeed}`,
    }] : []),
    ...(casting ? [{
      id: 'spells' as const, label: 'Заклинания', ok: cantrips.length === maxCantrips && spells.length === maxSpells,
      value: `${cantrips.length + spells.length} из ${maxCantrips + maxSpells}`,
    }] : []),
    { id: 'sum', label: 'Итог', ok: true, value: '' },
  ])
  let at = $state<Step['id']>('hp')
  const index = $derived(Math.max(0, steps.findIndex((x) => x.id === at)))
  const cur = $derived(steps[index])
  const missing = $derived(steps.filter((x) => !x.ok))
  let content = $state<HTMLElement>()
  function go(i: number) {
    at = steps[i].id
    content?.scrollTo({ top: 0 })
  }

  /** Наибольшие хиты после повышения — по той же формуле, что у сервера. */
  const hpAfter = $derived.by(() => {
    const score = c.derived.scores[2]
    const cap = selectedFeat?.abilityMax ?? 20
    const conNext = modifier(Math.max(score, Math.min(cap, score + (asi ? points[2] : 0))))
    const line = (roll: number, mod: number) => Math.max(1, roll + mod)
    let hp = c.derived.hpMax + line(gain ?? 0, conNext) + (species?.hpPerLevel ?? 0)
    for (const roll of [die, ...s.hpRolls.slice(0, s.level - 1)]) hp += line(roll, conNext) - line(roll, con)
    return hp + (sub?.hpPerLevel ?? 0) * (chooseSub ? next : 1)
  })
  const gained = (list: string[], old: string[]) => list.filter((x) => !old.includes(x)).map((id) => findSpell(id)?.name ?? id)
  const spellChange = $derived([
    ...gained([...cantrips, ...spells], [...s.cantrips, ...s.spells]).map((n) => `+ ${n}`),
    ...gained([...s.cantrips, ...s.spells], [...cantrips, ...spells]).map((n) => `− ${n}`),
  ])

  let submittedLevel = $state<number | null>(null)
  $effect(() => {
    if (submittedLevel !== null && s.level > submittedLevel) onClose()
  })

  function finish() {
    submittedLevel = s.level
    const pick = (id: string, source: string, rest: Partial<FeatPick> = {}): FeatPick =>
      ({ feat: id, source, abilities: blank() as FeatPick['abilities'], spells: [], skills: [], list: '', ...rest })
    const added: FeatPick[] = [
      ...(chooseStyle ? [pick(style, 'style')] : []),
      ...(selectedFeat ? [pick(feat, `level${next}`, {
        abilities: points as FeatPick['abilities'], spells: initiate ? initiateSpells : [], list: initiate ? initiateList : '',
      })] : []),
    ]
    link.send({
      type: 'levelUp',
      id: c.id,
      rollHp: false,
      subclass: chooseSub ? pickedSub : undefined,
      cantrips: casting ? cantrips : undefined,
      spells: casting ? spells : undefined,
      feats: added.length ? [...s.feats, ...added] : undefined,
      skills: newSkills.length ? [...s.skills, ...newSkills] : undefined,
      expertise: newExpert.length ? [...s.expertise, ...newExpert] : undefined,
      masteries: chooseMastery ? masteries : undefined,
    })
  }
</script>

<Modal title="Повышение уровня · {s.name}, {cl?.name ?? ''} {s.level} → {next}" width={860} {onClose}>
  <div class="lvl">
    <nav class="path" aria-label="Шаги">
      {#each steps as st, i (st.id)}
        <button class="stp" class:on={i === index} class:done={st.ok && i < index} onclick={() => go(i)}>
          <span class="n">{#if st.ok && i < index}<Icon name="check" size={12} />{:else}{i + 1}{/if}</span>
          <span class="t">{st.label}{#if st.value}<span class="v">{st.value}</span>{/if}</span>
        </button>
      {/each}
    </nav>
    <div class="content" bind:this={content}>
      <h1 class="title"><span class="stepno">Шаг {index + 1} из {steps.length} ·</span> {cur.label}</h1>

      {#if cur.id === 'hp'}
        <p class="subtitle">Кость хитов к{die}, модификатор Телосложения {signed(con)}. Сейчас хитов: {c.derived.hpMax}.</p>
        <div class="cards">
          <button class="choice" class:on={thrown === null && average} disabled={thrown !== null} onclick={() => (average = true)}>
            <b>Среднее: +{hpFor(avg)}</b><small>{avg} по кости, {signed(con)} за Телосложение{extraHpText ? `, ${extraHpText}` : ''}</small>
          </button>
          <button class="choice" class:on={thrown !== null} disabled={thrown !== null} onclick={() => link.send({ type: 'rollLevelHp', id: c.id })}>
            <b>{thrown === null ? `Бросить к${die}` : `Выпало ${thrown}: +${hpFor(thrown)}`}</b>
            <small>{thrown === null ? 'Бросок один и виден в чате. После него среднее уже не взять.' : 'Бросок записан, перебросить нельзя.'}</small>
          </button>
        </div>
        {#if afterRest}<p class="subtitle after">Правило мира: уровень повышается только после долгого отдыха. Мастер может повысить и без него.</p>{/if}

      {:else if cur.id === 'sub' && cl}
        <p class="subtitle">Выбирается один раз и определяет умения на следующих уровнях.</p>
        <div class="cards">
          {#each cl.subclasses as x (x.id)}
            <button class="choice" class:on={pickedSub === x.id} onclick={() => (pickedSub = x.id)}>
              <b>{x.name}</b><small>{x.summary}</small>
              {#each x.features.filter((f) => f.level <= next) as f (f.name)}<small>• {f.name}</small>{/each}
            </button>
          {/each}
        </div>

      {:else if cur.id === 'new'}
        <p class="subtitle">Выбирать здесь ничего не нужно: умения добавятся в лист сами.</p>
        {#each features as f (f.level + f.name)}<div class="feature"><b>{f.name}.</b> {f.text}</div>{/each}

      {:else if cur.id === 'style'}
        <p class="subtitle">Одна черта боевого стиля.</p>
        <div class="cards">
          {#each styles as f (f.id)}
            <button class="choice" class:on={style === f.id} onclick={() => (style = f.id)}><b>{f.name}</b><small>{f.summary}</small></button>
          {/each}
        </div>

      {:else if cur.id === 'mastery'}
        <p class="subtitle">На этом уровне можно освоить ещё один вид оружия.</p>
        <MasteryPicker classId={s.class} max={masteryMax} value={masteries} onChange={(v) => (masteries = v)} />

      {:else if cur.id === 'feat'}
        <p class="subtitle">Повышение характеристик или другая черта, для которой герой подходит.</p>
        <div class="cards">
          {#each feats as f (f.id)}
            <button class="choice" class:on={feat === f.id} onclick={() => { if (feat !== f.id) { feat = f.id; points = blank(); initiateSpells = [] } }}><b>{f.name}</b><small>{f.summary}</small></button>
          {/each}
        </div>
        {#if selectedFeat?.abilityPoints}
          <div class="sect">Характеристики</div>
          <FeatAbilities feat={selectedFeat} value={points} onChange={(v) => (points = v)} />
        {/if}
        {#if feat === 'skilled'}<p class="subtitle after">Три навыка выбираются на шаге «Навыки».</p>{/if}
        {#if initiate}
          <div class="sect">Список заклинаний</div>
          <div class="chips">
            {#each [['cleric', 'Жрец'], ['druid', 'Друид'], ['wizard', 'Волшебник']] as [id, name] (id)}
              <button class="chip" class:on={initiateList === id} onclick={() => { if (initiateList !== id) { initiateList = id; initiateSpells = [] } }}>{name}</button>
            {/each}
          </div>
          {#each [0, 1] as circle (circle)}
            {@const limit = circle === 0 ? 2 : 1}
            {@const count = initiateSpells.filter((id) => findSpell(id)?.level === circle).length}
            <div class="sect">{circle === 0 ? 'Заговоры' : 'Заклинание 1 круга'} · {count} из {limit}</div>
            <div class="chips">
              {#each classSpells(initiateList, [circle]) as sp (sp.id)}
                {@const on = initiateSpells.includes(sp.id)}
                <button class="chip" class:on disabled={!on && count >= limit} title={sp.summary} onclick={() => (initiateSpells = toggle(initiateSpells, sp.id, 3))}>{sp.name}</button>
              {/each}
            </div>
          {/each}
        {/if}

      {:else if cur.id === 'skills'}
        {#if skillsNeed}
          <p class="subtitle">Новые владения: выбрано {newSkills.length} из {skillsNeed}. Латунным отмечено то, что уже есть.</p>
          <div class="chips">
            {#each srd.meta.skills as k (k.id)}
              {@const have = haveSkills.has(k.id)}
              {@const on = newSkills.includes(k.id)}
              <button class="chip" class:have class:on disabled={have || (!on && (newSkills.length >= skillsNeed || !(anySkill || allowedSkills.has(k.id))))}
                onclick={() => (skillPicks = toggle(newSkills, k.id, skillsNeed))}>{k.name}</button>
            {/each}
          </div>
        {/if}
        {#if expertNeed}
          <div class="sect">Компетентность · {newExpert.length} из {expertNeed}</div>
          <p class="subtitle">Двойной бонус мастерства к выбранным навыкам.</p>
          <div class="chips">
            {#each proficient as k (k)}
              {@const have = s.expertise.includes(k)}
              {@const on = newExpert.includes(k)}
              <button class="chip" class:have class:on disabled={have || (!on && newExpert.length >= expertNeed)} onclick={() => (expertPicks = toggle(newExpert, k, expertNeed))}>{skillName(k)}</button>
            {/each}
          </div>
        {/if}

      {:else if cur.id === 'spells' && cl}
        <p class="subtitle">Прежние заклинания уже отмечены; чтобы заменить, снимите отметку и выберите другое. Наведите, чтобы прочитать.</p>
        {#if maxCantrips}
          <div class="sect">Заговоры · {cantrips.length} из {maxCantrips}</div>
          <div class="chips">
            {#each classSpells(cl.id, [0]) as sp (sp.id)}
              {@const on = cantrips.includes(sp.id)}
              <button class="chip" class:on disabled={!on && cantrips.length >= maxCantrips} title={sp.summary} onclick={() => (cantrips = toggle(cantrips, sp.id, maxCantrips))}>{sp.name}</button>
            {/each}
          </div>
        {/if}
        <div class="sect">Подготовленные · {spells.length} из {maxSpells}</div>
        {#each circles as circle (circle)}
          <div class="circle">{circle} круг{#if circle > circleAt(s.level)}<span class="tag">новый</span>{/if}</div>
          <div class="chips">
            {#each classSpells(cl.id, [circle]) as sp (sp.id)}
              {@const on = spells.includes(sp.id)}
              <button class="chip" class:on disabled={!on && spells.length >= maxSpells} title={sp.summary} onclick={() => (spells = toggle(spells, sp.id, maxSpells))}>{sp.name}</button>
            {/each}
          </div>
        {/each}

      {:else}
        <p class="subtitle">Проверьте выбор. До нажатия «Повысить» лист не меняется.</p>
        <dl class="sum">
          <dt>Уровень</dt><dd>{s.level} → <b>{next}</b></dd>
          <dt>Хиты</dt><dd>{#if gain === null}<span class="dim">не выбрано</span>{:else}{c.derived.hpMax} → <b>{hpAfter}</b>{/if}</dd>
          {#each steps.filter((x) => x.id !== 'hp' && x.id !== 'sum') as st (st.id)}
            <dt>{st.label}</dt>
            <dd>
              {#if !st.ok}<span class="dim">не выбрано</span>
              {:else if st.id === 'new'}{features.map((f) => f.name).join(', ')}
              {:else if st.id === 'feat'}{[st.value, ...ABILITIES.flatMap((a, i) => (points[i] ? [`${abilityName(a)} +${points[i]}`] : [])), ...(initiate ? initiateSpells.map((id) => findSpell(id)?.name ?? id) : [])].join(', ')}
              {:else if st.id === 'skills'}{[...newSkills.map(skillName), ...newExpert.map((k) => `${skillName(k)} (компетентность)`)].join(', ')}
              {:else if st.id === 'spells'}{spellChange.join(', ') || 'без изменений'}
              {:else}{st.value}{/if}
            </dd>
          {/each}
        </dl>
      {/if}
    </div>
  </div>
  {#snippet foot()}
    {#if index > 0}<button class="b" onclick={() => go(index - 1)}><Icon name="back" size={14} />{steps[index - 1].label}</button>{/if}
    <span class="sp">{#if cur.id === 'sum' && missing.length}Осталось: {missing.map((x) => x.label.toLowerCase()).join(', ')}{/if}</span>
    {#if cur.id === 'sum'}
      <button class="b primary" disabled={missing.length > 0} onclick={finish}><Icon name="up" size={14} />Повысить до {next}</button>
    {:else}
      <button class="b primary" disabled={!cur.ok} onclick={() => go(index + 1)}>{steps[index + 1].label}<Icon name="chevr" size={14} /></button>
    {/if}
  {/snippet}
</Modal>

<style>
  .lvl { display: flex; height: min(500px, calc(100vh - 150px)); margin: -10px; min-height: 0; }
  .path { width: 200px; flex: none; padding: 12px 8px; display: flex; flex-direction: column; gap: 2px; border-right: 1px solid var(--line); overflow-y: auto; }
  .stp { display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-radius: 5px; background: none; border: 0; text-align: left; cursor: pointer; color: var(--dim); font: 13px var(--sans); }
  .stp:hover { color: var(--text); background: #ffffff08; }
  .stp .n { width: 22px; height: 22px; flex: none; border-radius: 50%; display: grid; place-items: center; font-size: 12px; border: 1px solid var(--line); }
  .stp .t { display: flex; flex-direction: column; min-width: 0; }
  .stp .v { font-size: 11.5px; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .stp.done .n { background: var(--ok); border-color: var(--ok); color: #000; }
  .stp.on { color: #fff; background: #ff640014; }
  .stp.on .n { border-color: var(--accent); color: var(--accent); }
  .content { flex: 1; min-width: 0; overflow-y: auto; padding: 16px 22px 20px; }
  .title { font: 600 22px var(--serif); letter-spacing: .5px; color: var(--text); margin: 0; }
  .stepno { color: var(--dim); font-weight: normal; }
  .subtitle { font-size: 13px; color: var(--muted); margin: 4px 0 12px; }
  .subtitle.after { margin: 12px 0 0; }
  .feature { padding: 8px 10px; border-left: 2px solid var(--brass); background: #0003; margin-bottom: 6px; font-size: 13.5px; line-height: 1.45; }
  .feature b { color: var(--brass-hi); }
  .circle { display: flex; gap: 6px; align-items: center; font: 13px var(--sans); color: var(--muted); margin: 10px 0 4px; }
  .chip.have { border-color: var(--brass); color: var(--brass-hi); opacity: 1; }
  .sum { margin: 0; display: grid; grid-template-columns: 150px 1fr; font-size: 14px; }
  .sum dt, .sum dd { margin: 0; padding: 7px 4px; border-bottom: 1px solid #ffffff12; }
  .sum dt { color: var(--muted); }
  .sum b { color: var(--brass-hi); }
  .dim { color: var(--dim); }
  .sp { flex: 1; align-self: center; text-align: right; color: var(--muted); font-size: 12px; }
  @media (max-width: 760px) {
    .lvl { flex-direction: column; }
    .path { width: auto; flex-direction: row; overflow-x: auto; padding: 6px; border-right: 0; border-bottom: 1px solid var(--line); }
    .stp .t { display: none; }
    .stp.on .t { display: flex; }
    .content { padding: 14px 12px; }
    .sum { grid-template-columns: 110px 1fr; }
  }
</style>
