<!-- Конструктор героя: путь из 9 шагов, слева — шаги, справа — карточка героя.
     Черновик сохраняется сам: каждое изменение сразу уходит на сервер. -->
<script lang="ts">
  import type { Character } from '../protocol/Character'
  import type { TableLink, TableState } from '../table/state.svelte'
  import HeroCard from './HeroCard.svelte'
  import { STEPS, type HeroActions } from './heroes'
  import { findBackground, findClass, findSpecies } from './srd'
  import StepAbilities from './steps/StepAbilities.svelte'
  import StepBackground from './steps/StepBackground.svelte'
  import StepClass from './steps/StepClass.svelte'
  import StepGear from './steps/StepGear.svelte'
  import StepLook from './steps/StepLook.svelte'
  import StepSkills from './steps/StepSkills.svelte'
  import StepSpecies from './steps/StepSpecies.svelte'
  import StepSpells from './steps/StepSpells.svelte'
  import StepSummary from './steps/StepSummary.svelte'

  let {
    c,
    table,
    link,
    actions,
    onSheet,
  }: { c: Character; table: TableState; link: TableLink; actions: HeroActions; onSheet: () => void } = $props()

  const step = $derived(Math.min(9, Math.max(1, c.sheet.step)))
  const SUBTITLE = [
    'Кровь и наследие: от вида зависят чувства, скорость и врождённые дары.',
    'Призвание героя: чем он сражается и как растёт.',
    'Кем герой был до приключений — отсюда навыки, черта и бонусы.',
    'Из чего сделан ваш герой: сила рук, точность глаза, крепость духа.',
    'Чему герой научился за свою жизнь.',
    'С чем герой выходит в путь.',
    'Магия, которую герой держит наготове.',
    'Имя, лицо и то, что ведёт героя вперёд.',
    'Всё ли на месте? Проверьте и отправляйтесь в путь.',
  ]

  function go(n: number) {
    if (n >= 1 && n <= 9) actions.edit(c, { step: n })
  }

  const issuesAt = (n: number) => c.derived.issues.filter((i) => i.step === n)
  /** Что выбрано на шаге — подпись под названием. */
  function value(n: number): string {
    const s = c.sheet
    switch (n) {
      case 1: {
        const sp = findSpecies(s.species)
        const l = sp?.lineages.find((x) => x.id === s.lineage)
        return sp ? (l ? `${sp.name} (${l.name.toLowerCase()})` : sp.name) : ''
      }
      case 2: return findClass(s.class)?.name ?? ''
      case 3: return findBackground(s.background)?.name ?? ''
      case 8: return s.name
      default: return ''
    }
  }
  /** Шаг можно считать пройденным: до 3-го — выбор сделан, дальше — сделаны первые три. */
  const started = (n: number) => {
    const s = c.sheet
    const base = [s.species, s.class, s.background]
    return n <= 3 ? base[n - 1] !== '' : base.every((x) => x !== '')
  }
</script>

<div class="builder">
  <nav class="pnl path" aria-label="Шаги">
    {#each STEPS as label, i (label)}
      {@const n = i + 1}
      {@const ok = issuesAt(n).length === 0 && started(n) && n !== step}
      <button class="stp" class:on={n === step} class:done={ok && n < 9} onclick={() => go(n)}>
        <span class="n">{ok && n < 9 ? '✓' : n}</span>
        <span class="t">{label}{#if value(n)}<span class="v">{value(n)}</span>{/if}</span>
      </button>
    {/each}
    <div class="sp"></div>
    <p class="saved dim small">{c.draft ? 'черновик сохраняется сам' : 'герой готов · правки сохраняются сразу'}</p>
  </nav>

  <main class="content">
    <div class="dim sc stepno">Шаг {step} из 9</div>
    <h1 class="sc title">{STEPS[step - 1]}</h1>
    <p class="subtitle">{SUBTITLE[step - 1]}</p>

    <div class="step">
      {#if step === 1}<StepSpecies {c} {actions} />
      {:else if step === 2}<StepClass {c} {actions} />
      {:else if step === 3}<StepBackground {c} {actions} />
      {:else if step === 4}<StepAbilities {c} {actions} {link} />
      {:else if step === 5}<StepSkills {c} {actions} />
      {:else if step === 6}<StepGear {c} {actions} />
      {:else if step === 7}<StepSpells {c} {actions} />
      {:else if step === 8}<StepLook {c} {actions} {table} {link} />
      {:else}<StepSummary {c} {actions} {table} onGo={go} {onSheet} />{/if}
    </div>

    {#if issuesAt(step).length && step < 9}
      <ul class="issues">
        {#each issuesAt(step) as i (i.text)}<li>{i.text}</li>{/each}
      </ul>
    {/if}

    <div class="nav">
      {#if step > 1}<button class="b" onclick={() => go(step - 1)}>← {STEPS[step - 2]}</button>{/if}
      <span class="sp"></span>
      {#if step < 9}<button class="b gold next" onclick={() => go(step + 1)}>{STEPS[step]} →</button>{/if}
    </div>
  </main>

  <aside class="pnl r side">
    <HeroCard {c} {link} />
  </aside>
</div>

<style>
  .builder { display: flex; height: 100%; min-height: 0; }
  .path { width: 260px; flex: none; padding: 18px 0; box-shadow: 1px 0 0 #000, 2px 0 0 var(--seam); }
  .stp { display: flex; align-items: center; gap: 12px; padding: 9px 20px; background: none; border: 0; text-align: left; cursor: pointer; color: var(--muted); position: relative; }
  .stp:hover { color: var(--text); }
  .stp .n { width: 28px; height: 28px; flex: none; border-radius: 50%; display: grid; place-items: center; font: 14px var(--serif); border: 1px solid var(--seam2); background: #0f0b08; }
  .stp .t { font: 16px var(--serif); display: flex; flex-direction: column; }
  .stp .v { font: italic 12.5px var(--serif); color: var(--dim); }
  .stp.done .n { background: linear-gradient(#3a5a2a, #22361a); border-color: #5a8a4a; color: #c8f0b0; }
  .stp.on { color: var(--brass-hi); }
  .stp.on .n { background: linear-gradient(#f3d88f, #c99a45 55%, #8f6427); color: #2a1a08; border-color: var(--brass-hi); box-shadow: 0 0 12px rgba(201, 154, 69, .5); }
  .stp.on::before { content: ''; position: absolute; left: 0; top: 6px; bottom: 6px; width: 3px; background: var(--brass); border-radius: 0 2px 2px 0; }
  .path .sp { flex: 1; }
  .saved { padding: 0 20px; }

  .content { flex: 1; min-width: 0; overflow-y: auto; padding: 28px 40px 30px; }
  .stepno { font-family: var(--serif); font-size: 14px; }
  .title { font-size: 38px; color: var(--brass-hi); line-height: 1.1; }
  .subtitle { font: italic 16px var(--serif); color: var(--muted); margin: 4px 0 20px; }
  .issues { margin: 18px 0 0; padding: 10px 14px 10px 30px; border: 1px dashed #6a3a24; border-radius: 4px; color: #f0b090; font: 14px var(--serif); background: rgba(90, 30, 16, .2); }
  .nav { display: flex; margin-top: 24px; }
  .nav .sp { flex: 1; }
  .next { height: 40px; padding: 0 26px; font-size: 16px; }
  .side { width: 310px; flex: none; padding: 20px 18px; overflow-y: auto; }

  @media (max-width: 1100px) {
    .side { display: none; }
  }
  @media (max-width: 760px) {
    .builder { flex-direction: column; }
    .path { width: auto; flex-direction: row; overflow-x: auto; padding: 6px; }
    .stp { padding: 6px 10px; }
    .stp .t { display: none; }
    .stp.on .t { display: flex; }
    .path .sp, .saved { display: none; }
    .content { padding: 18px 16px; }
  }
</style>
