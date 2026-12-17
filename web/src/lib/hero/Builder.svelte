<!-- Конструктор персонажа: шаги описывает система мира (`sheets.builder`).
     Шаг — готовый шаг клиента (у D&D 5e — девять прежних шагов) или поля
     разметки листа. Черновик сохраняется сам: изменения сразу уходят на сервер. -->
<script lang="ts">
  import type { Character } from './character'
  import type { TableLink, TableState } from '../table/state.svelte'
  import type { Intent } from '../intent'
  import type { HeroActions } from './heroes'
  import { findBackground, findClass, findSpecies } from './srd'
  import Icon from '../ui/Icon.svelte'
  import SheetFields from '../sheet/SheetFields.svelte'
  import { fill, get, render, set, tr, type Scope, type SheetCtx } from '../sheet/layout'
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

  const sheets = $derived(table.gameSystem?.sheets)
  const builder = $derived(sheets?.builder)
  const steps = $derived(builder?.steps ?? [])
  const layout = $derived(sheets?.actor)
  const record = $derived(c as unknown as { id: string; name: string } & Record<string, unknown>)
  const data = $derived(layout ? get(record, layout.data) : undefined)
  const scope = $derived<Scope>({ record, lang: sheets?.lang ?? {}, lists: sheets?.lists, vars: { actor: c.id } })
  const t = (text: string) => tr(text, sheets?.lang ?? {})

  /** Номер шага хранит система (путь `builder.step`) или только клиент. */
  let local = $state(1)
  const stored = $derived(builder?.step ? Number(get(data, builder.step)) || 1 : local)
  const step = $derived(Math.min(steps.length, Math.max(1, stored)))
  const cur = $derived(steps[step - 1])

  /** Записать правку данных листа намерением системы. */
  function edit(path: string, value: unknown) {
    if (!layout?.edit) return
    link.send(fill(layout.edit, { ...scope, vars: { ...scope.vars, data: set(data ?? {}, path, value) } }) as Intent)
  }

  /** Шаг «Заклинания» пуст у классов без магии и без черты «Посвящённый в магию». */
  const empty = (n: number) => {
    if (steps[n - 1]?.component !== 'dnd5e.spells') return false
    const s = c.sheet
    return !findClass(s.class)?.spellcasting && findBackground(s.background)?.feat !== 'magic-initiate' && !s.feats.some((f) => f.feat === 'magic-initiate')
  }
  /** Ближайший непустой шаг в сторону движения. */
  function target(n: number) {
    const dir = n >= step ? 1 : -1
    while (n >= 1 && n <= steps.length && empty(n)) n += dir
    return n
  }

  function go(n: number) {
    n = target(n)
    if (n < 1 || n > steps.length) return
    if (builder?.step) edit(builder.step, n)
    else local = n
  }

  const ctx = $derived<SheetCtx>({
    link, actor: c.id, readOnly: false, isMaster: !!table.me?.isMaster,
    heroes: table.heroes.filter((h) => h.id !== c.id), layout: layout!, item: sheets?.item, acts: [],
  })

  const issues = $derived((c as { derived?: { issues?: { step: number; text: string }[] } }).derived?.issues ?? [])
  const issuesAt = (n: number) => issues.filter((i) => i.step === n)
  /** Что выбрано на шаге — подпись под названием. */
  function value(n: number): string {
    const st = steps[n - 1]
    if (st?.value) return render(st.value, scope)
    const s = c.sheet
    switch (st?.component) {
      case 'dnd5e.species': {
        const sp = findSpecies(s.species)
        const l = sp?.lineages.find((x) => x.id === s.lineage)
        return sp ? (l ? `${sp.name} (${l.name.toLowerCase()})` : sp.name) : ''
      }
      case 'dnd5e.class': return findClass(s.class)?.name ?? ''
      case 'dnd5e.background': return findBackground(s.background)?.name ?? ''
      case 'dnd5e.look': return s.name
      default: return ''
    }
  }
  /** Шаг пройден: в нём нет недочётов и он позади текущего. */
  const done = (n: number) => n < step && issuesAt(n).length === 0
  const last = $derived(steps.length)
</script>

{#if !steps.length || !layout}
  <p class="none">Система мира не описала шаги конструктора. <button class="b" onclick={onSheet}>К листу</button></p>
{:else}
<div class="builder">
  <nav class="pnl path" aria-label="Шаги">
    {#each steps as st, i (st.id)}
      {@const n = i + 1}
      {#if !empty(n)}
      <button class="stp" class:on={n === step} class:done={done(n)} onclick={() => go(n)}>
        <span class="n">{#if done(n)}<Icon name="check" size={12} />{:else}{n}{/if}</span>
        <span class="t">{t(st.label)}{#if value(n)}<span class="v">{value(n)}</span>{/if}</span>
      </button>
      {/if}
    {/each}
    <div class="sp"></div>
    <p class="saved dim small">{c.draft ? 'черновик сохраняется сам' : 'герой готов · правки сохраняются сразу'}</p>
  </nav>

  <main class="content">
    <h1 class="title"><span class="stepno">Шаг {step} из {last} ·</span> {t(cur.label)}</h1>
    {#if cur.subtitle}<p class="subtitle">{t(cur.subtitle)}</p>{/if}

    <div class="step">
      {#if cur.component === 'dnd5e.species'}<StepSpecies {c} {actions} />
      {:else if cur.component === 'dnd5e.class'}<StepClass {c} {actions} />
      {:else if cur.component === 'dnd5e.background'}<StepBackground {c} {actions} />
      {:else if cur.component === 'dnd5e.abilities'}<StepAbilities {c} {actions} {link} />
      {:else if cur.component === 'dnd5e.skills'}<StepSkills {c} {actions} />
      {:else if cur.component === 'dnd5e.gear'}<StepGear {c} {actions} />
      {:else if cur.component === 'dnd5e.spells'}<StepSpells {c} {actions} />
      {:else if cur.component === 'dnd5e.look'}<StepLook {c} {actions} {table} {link} />
      {:else if cur.component === 'dnd5e.summary'}<StepSummary {c} {actions} {table} onGo={go} {onSheet} />
      {:else if cur.component}<p class="dim">Шаг «{cur.component}» этому клиенту неизвестен.</p>
      {:else}
        <div class="fields"><SheetFields fields={cur.fields} {scope} {data} {ctx} {edit} /></div>
      {/if}
    </div>

    {#if issuesAt(step).length && step < last}
      <ul class="issues">
        {#each issuesAt(step) as i (i.text)}<li>{i.text}</li>{/each}
      </ul>
    {/if}

    <div class="nav">
      {#if target(step - 1) >= 1}<button class="b" onclick={() => go(step - 1)}><Icon name="back" size={14} />{t(steps[target(step - 1) - 1].label)}</button>{/if}
      <span class="sp"></span>
      {#if step < last && target(step + 1) <= last}<button class="b primary next" onclick={() => go(step + 1)}>{t(steps[target(step + 1) - 1].label)}<Icon name="chevr" size={14} /></button>
      {:else if !cur.component}<button class="b primary next" onclick={onSheet}>К листу<Icon name="chevr" size={14} /></button>{/if}
    </div>
  </main>
</div>
{/if}

<style>
  .builder { display: flex; height: 100%; min-height: 0; }
  .path { width: 200px; flex: none; padding: 12px 8px; gap: 2px; border-right: 1px solid var(--line); background: none; }
  .stp { display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-radius: 5px; background: none; border: 0; text-align: left; cursor: pointer; color: var(--dim); font: 13px var(--sans); }
  .stp:hover { color: var(--text); background: #ffffff08; }
  .stp .n { width: 22px; height: 22px; flex: none; border-radius: 50%; display: grid; place-items: center; font-size: 12px; border: 1px solid var(--line); }
  .stp .t { display: flex; flex-direction: column; min-width: 0; }
  .stp .v { font-size: 11.5px; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .stp.done .n { background: var(--ok); border-color: var(--ok); color: #000; }
  .stp.on { color: #fff; background: #ff640014; }
  .stp.on .n { border-color: var(--accent); color: var(--accent); }
  .path .sp { flex: 1; }
  .saved { padding: 0 8px; font-size: 12px; }

  /* Кнопки «Назад/Дальше» стоят на месте: прокручивается только сам шаг. */
  .content { flex: 1; min-width: 0; display: flex; flex-direction: column; overflow: hidden; padding: 16px 22px 14px; }
  .step { flex: 1; min-height: 0; overflow-y: auto; padding-right: 4px; }
  .issues { flex: none; max-height: 30%; overflow-y: auto; }
  .nav { flex: none; }
  .title { font: 600 22px var(--serif); letter-spacing: .5px; color: var(--text); margin: 0; }
  .stepno { color: var(--dim); font-weight: normal; }
  .subtitle { font-size: 13px; color: var(--muted); margin: 4px 0 14px; }
  .issues { margin: 14px 0 0; padding: 8px 12px 8px 28px; border: 1px dashed #c9473b88; border-radius: 4px; color: #f0b090; font-size: 13px; background: #c9473b14; }
  .nav { display: flex; margin-top: 14px; }
  .nav .sp { flex: 1; }
  .next { padding: 0 18px; }
  .none { padding: 30px; color: var(--muted); }
  .fields { max-width: 520px; background: var(--paper); color: var(--pink); padding: 10px 14px; border-radius: 4px; }

  @media (max-width: 760px) {
    .builder { flex-direction: column; }
    .path { width: auto; flex-direction: row; overflow-x: auto; padding: 6px; border-right: 0; border-bottom: 1px solid var(--line); }
    .stp { padding: 6px 10px; }
    .stp .t { display: none; }
    .stp.on .t { display: flex; }
    .path .sp, .saved { display: none; }
    .content { padding: 14px 12px; }
  }
</style>
