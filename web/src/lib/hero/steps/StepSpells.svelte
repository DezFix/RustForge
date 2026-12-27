<script lang="ts">
  import { both } from '../../i18n/screen'
  import type { Character } from '../character'
  import type { FeatPick } from '../../protocol/dnd5e/FeatPick'
  import type { Spell } from '../../protocol/dnd5e/Spell'
  import type { HeroActions } from '../heroes'
  import { classSpells, spellsOf, withSpells, findBackground, findClass, findFeat, findSpecies, findSpell, schoolName } from '../srd'

  let { c, actions }: { c: Character; actions: HeroActions } = $props()
  const s = $derived(c.sheet)
  const sc = $derived(c.derived.spellcasting)
  const cl = $derived(findClass(s.class))
  const bg = $derived(findBackground(s.background))
  const lineage = $derived(findSpecies(s.species)?.lineages.find((l) => l.id === s.lineage))
  let query = $state('')

  const casters = $derived(c.derived.casters)
  const match = (sp: Spell) => !query.trim() || both(sp.name).toLowerCase().includes(query.trim().toLowerCase())

  function toggle(classId: string, kind: 'cantrips' | 'spells', id: string, max: number) {
    const list = spellsOf(s, classId)[kind]
    if (list.includes(id)) actions.edit(c, withSpells(s, classId, kind, list.filter((x) => x !== id)))
    else if (list.length < max) actions.edit(c, withSpells(s, classId, kind, [...list, id]))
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

{#each sc ? casters : [] as k (k.class)}
  {@const own = spellsOf(s, k.class)}
  {@const of = casters.length > 1 ? `${k.name} · ` : ''}
  {#if k.cantripsMax > 0}
    <div class="sect">{of}Заговоры · {own.cantrips.length} из {k.cantripsMax}</div>
    <div class="list">
      {#each classSpells(k.class, [0]).filter(match) as sp (sp.id)}
        {@const on = own.cantrips.includes(sp.id)}
        {@render spellRow(sp, on, !on && own.cantrips.length >= k.cantripsMax, () => toggle(k.class, 'cantrips', sp.id, k.cantripsMax))}
      {/each}
    </div>
  {/if}
  <div class="sect">{of}Подготовленные заклинания · {own.spells.length} из {k.preparedMax}</div>
  <p class="hint">Доступны круги до {k.maxLevel}-го. Ячейки: {sc?.slots.map((n, i) => (n ? `${i + 1} кр. ×${n}` : '')).filter(Boolean).join(', ')}.</p>
  {#each Array.from({ length: k.maxLevel }, (_, i) => i + 1) as l (l)}
    {@const list = classSpells(k.class, [l]).filter(match)}
    {#if list.length}
      <div class="lvl">{l} круг</div>
      <div class="list">
        {#each list as sp (sp.id)}
          {@const on = own.spells.includes(sp.id)}
          {@render spellRow(sp, on, !on && own.spells.length >= k.preparedMax, () => toggle(k.class, 'spells', sp.id, k.preparedMax))}
        {/each}
      </div>
    {/if}
  {/each}
{/each}
{#if sc && casters.length}
  <!-- Списки классов уже показаны. -->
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
  .lvl { font: 13px var(--sans); color: var(--muted); margin: 12px 0 4px; }
  .list { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: 6px 12px; }
  .sp { display: grid; grid-template-columns: 14px 1fr; grid-template-areas: 'p nm' 'p meta' 'p sum'; column-gap: 10px; text-align: left; padding: 8px 10px; border: 1px solid var(--seam); border-radius: 4px; background: #0f0e0d; color: var(--text); cursor: pointer; }
  .sp:disabled { opacity: .45; cursor: default; }
  .sp.on { border-color: var(--brass-lo); background: #232120; }
  .p { grid-area: p; width: 10px; height: 10px; margin-top: 6px; transform: rotate(45deg); border: 1.5px solid var(--muted); }
  .sp.on .p { background: var(--brass-hi); border-color: var(--brass-hi); }
  .nm { grid-area: nm; font: 14px var(--sans); color: var(--brass-hi); }
  .tagc { margin-left: 6px; font: 11px var(--sans); color: var(--muted); }
  .meta { grid-area: meta; font-size: 11.5px; color: var(--dim); }
  .sum { grid-area: sum; font-size: 12.5px; color: var(--muted); line-height: 1.35; margin-top: 2px; }
</style>
