<script lang="ts">
  import type { Character } from '../../protocol/Character'
  import type { FeatPick } from '../../protocol/FeatPick'
  import type { Spell } from '../../protocol/Spell'
  import type { HeroActions } from '../heroes'
  import { classSpells, findBackground, findClass, findFeat, findSpecies, findSpell, schoolName } from '../srd'

  let { c, actions }: { c: Character; actions: HeroActions } = $props()
  const s = $derived(c.sheet)
  const sc = $derived(c.derived.spellcasting)
  const cl = $derived(findClass(s.class))
  const bg = $derived(findBackground(s.background))
  const lineage = $derived(findSpecies(s.species)?.lineages.find((l) => l.id === s.lineage))
  let query = $state('')

  const casting = $derived(!!cl?.spellcasting)
  const levels = $derived(sc ? Array.from({ length: sc.maxLevel }, (_, i) => i + 1) : [])
  const match = (sp: Spell) => !query.trim() || sp.name.toLowerCase().includes(query.trim().toLowerCase())

  function toggle(kind: 'cantrips' | 'spells', id: string, max: number) {
    const list = s[kind]
    if (list.includes(id)) actions.edit(c, { [kind]: list.filter((x) => x !== id) })
    else if (list.length < max) actions.edit(c, { [kind]: [...list, id] })
  }

  /** Черты «Посвящённый в магию»: предыстории и вида/уровней. */
  const initiates = $derived([
    ...(bg?.feat === 'magic-initiate' ? [{ pick: s.backgroundFeat, list: bg.featList ?? 'wizard', where: 'предыстории' }] : []),
    ...s.feats.filter((f) => f.feat === 'magic-initiate').map((f) => ({ pick: f, list: f.list || 'wizard', where: f.source === 'species' ? 'вида' : 'уровня' })),
  ])
  function toggleInitiate(pick: FeatPick, id: string) {
    const sp = findSpell(id)
    if (!sp) return
    const spells = pick.spells.includes(id) ? pick.spells.filter((x) => x !== id) : [...pick.spells, id]
    const count = (l: number) => spells.filter((x) => findSpell(x)?.level === l).length
    if (count(0) > 2 || count(1) > 1) return
    const next = { ...pick, spells }
    if (pick.source === 'background') actions.edit(c, { backgroundFeat: next })
    else actions.edit(c, { feats: s.feats.map((f) => (f === pick ? next : f)) })
  }
  const listName = (id: string) => ({ cleric: 'жреца', druid: 'друида', wizard: 'волшебника' })[id] ?? id
</script>

{#snippet spellRow(sp: Spell, on: boolean, disabled: boolean, toggleFn: () => void)}
  <button class="sp" class:on {disabled} onclick={toggleFn} title={sp.summary}>
    <span class="p"></span>
    <span class="nm">{sp.name}{#if sp.concentration}<span class="tagc">конц.</span>{/if}{#if sp.ritual}<span class="tagc">ритуал</span>{/if}</span>
    <span class="meta">{schoolName(sp.school)} · {sp.time} · {sp.range}</span>
    <span class="sum">{sp.summary}</span>
  </button>
{/snippet}

<input class="f search" placeholder="Поиск по названию…" bind:value={query} />

{#if lineage?.cantrips.length}
  <p class="hint">От наследия «{lineage.name}»: {lineage.cantrips.map((id) => findSpell(id)?.name).join(', ')} — всегда с вами.</p>
{/if}

{#if casting && sc && cl}
  {#if sc.cantripsMax > 0}
    <div class="sect">Заговоры · {s.cantrips.length} из {sc.cantripsMax}</div>
    <div class="list">
      {#each classSpells(cl.id, [0]).filter(match) as sp (sp.id)}
        {@const on = s.cantrips.includes(sp.id)}
        {@render spellRow(sp, on, !on && s.cantrips.length >= sc.cantripsMax, () => toggle('cantrips', sp.id, sc.cantripsMax))}
      {/each}
    </div>
  {/if}
  <div class="sect">Подготовленные заклинания · {s.spells.length} из {sc.preparedMax}</div>
  <p class="hint">Доступны круги до {sc.maxLevel}-го. Ячейки: {sc.slots.map((n, i) => (n ? `${i + 1} кр. ×${n}` : '')).filter(Boolean).join(', ')}.</p>
  {#each levels as l (l)}
    {@const list = classSpells(cl.id, [l]).filter(match)}
    {#if list.length}
      <div class="lvl">{l} круг</div>
      <div class="list">
        {#each list as sp (sp.id)}
          {@const on = s.spells.includes(sp.id)}
          {@render spellRow(sp, on, !on && s.spells.length >= sc.preparedMax, () => toggle('spells', sp.id, sc.preparedMax))}
        {/each}
      </div>
    {/if}
  {/each}
{:else if cl}
  <p class="hint">Класс «{cl.name}» не творит заклинаний{cl.id === 'paladin' || cl.id === 'ranger' ? '' : ' сам по себе'}.</p>
{:else}
  <p class="hint">Заклинания зависят от класса — выберите его сначала.</p>
{/if}

{#each initiates as ini (ini.where)}
  <div class="sect">{findFeat('magic-initiate')?.name} ({ini.where}) · список {listName(ini.list)}</div>
  <p class="hint">Два заговора и одно заклинание 1 круга: выбрано {ini.pick.spells.length} из 3.</p>
  <div class="list">
    {#each classSpells(ini.list, [0, 1]).filter(match) as sp (sp.id)}
      {@const on = ini.pick.spells.includes(sp.id)}
      {@const full = ini.pick.spells.filter((x) => findSpell(x)?.level === sp.level).length >= (sp.level === 0 ? 2 : 1)}
      {@render spellRow(sp, on, !on && full, () => toggleInitiate(ini.pick, sp.id))}
    {/each}
  </div>
{/each}

<style>
  .search { max-width: 340px; margin-bottom: 6px; }
  .lvl { font: 14px var(--serif); color: var(--muted); margin: 12px 0 4px; font-variant: small-caps; letter-spacing: .08em; }
  .list { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: 6px 12px; }
  .sp { display: grid; grid-template-columns: 14px 1fr; grid-template-areas: 'p nm' 'p meta' 'p sum'; column-gap: 10px; text-align: left; padding: 8px 10px; border: 1px solid var(--seam); border-radius: 4px; background: #120d0a; color: var(--text); cursor: pointer; }
  .sp:disabled { opacity: .45; cursor: default; }
  .sp.on { border-color: var(--brass-lo); background: #21180f; }
  .p { grid-area: p; width: 10px; height: 10px; margin-top: 6px; transform: rotate(45deg); border: 1.5px solid var(--muted); }
  .sp.on .p { background: var(--brass-hi); border-color: var(--brass-hi); }
  .nm { grid-area: nm; font: 15px var(--serif); color: var(--brass-hi); }
  .tagc { margin-left: 6px; font: italic 11px var(--serif); color: var(--muted); }
  .meta { grid-area: meta; font-size: 11.5px; color: var(--dim); }
  .sum { grid-area: sum; font-size: 12.5px; color: var(--muted); line-height: 1.35; margin-top: 2px; }
</style>
