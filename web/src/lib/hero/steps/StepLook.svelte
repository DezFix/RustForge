<script lang="ts">
  import type { Character } from '../../protocol/Character'
  import type { Details } from '../../protocol/Details'
  import type { TableLink, TableState } from '../../table/state.svelte'
  import type { HeroActions } from '../heroes'
  import PortraitPicker from '../PortraitPicker.svelte'
  import TextField from '../TextField.svelte'
  import { srd } from '../srd'

  let { c, actions, table, link }: { c: Character; actions: HeroActions; table: TableState; link: TableLink } = $props()
  const s = $derived(c.sheet)
  const COLORS = ['#2f6a3e', '#2c4f8a', '#8a6a1f', '#7a2a1f', '#5a3a7a', '#2a6a6a', '#8a3a5a', '#4a5a2a', '#6a4a2a', '#3a3a4a']

  const setDetail = (k: keyof Details) => (v: string) => actions.edit(c, { details: { ...s.details, [k]: v } })
</script>

<div class="two">
  <label class="fld"><span class="lab">Имя героя</span>
    <TextField value={s.name} maxlength={40} placeholder="Как зовут героя?" onCommit={(v) => actions.edit(c, { name: v })} cls="f big" />
  </label>
  <label class="fld"><span class="lab">Мировоззрение</span>
    <select class="f" value={s.details.alignment} onchange={(e) => setDetail('alignment')((e.currentTarget as HTMLSelectElement).value)}>
      <option value="">— не важно —</option>
      {#each srd.meta.alignments as a (a)}<option value={a}>{a}</option>{/each}
    </select>
  </label>
</div>

<div class="sect">Цвет героя</div>
<div class="colors">
  {#each COLORS as col (col)}
    <button class="sw" class:on={s.color === col} style="--c:{col}" onclick={() => actions.edit(c, { color: col })} aria-label="Цвет {col}"></button>
  {/each}
</div>

<div class="sect">Портрет</div>
<PortraitPicker {c} {table} {link} onPick={(portrait) => actions.edit(c, { portrait })} />

<div class="sect">Характер и история</div>
<div class="grid">
  <label class="fld"><span class="lab">Внешность</span><TextField multiline value={s.details.appearance} onCommit={setDetail('appearance')} placeholder="Рост, глаза, шрамы, манера держаться…" /></label>
  <label class="fld"><span class="lab">Идеал</span><TextField multiline rows={2} value={s.details.ideal} onCommit={setDetail('ideal')} placeholder="Во что герой верит" /></label>
  <label class="fld"><span class="lab">Привязанность</span><TextField multiline rows={2} value={s.details.bond} onCommit={setDetail('bond')} placeholder="Кто или что ему дорого" /></label>
  <label class="fld"><span class="lab">Слабость</span><TextField multiline rows={2} value={s.details.flaw} onCommit={setDetail('flaw')} placeholder="Что может его погубить" /></label>
</div>
<label class="fld"><span class="lab">Предыстория героя</span><TextField multiline rows={5} value={s.details.backstory} onCommit={setDetail('backstory')} placeholder="Откуда он и как оказался в пути" /></label>

<style>
  .two { display: grid; grid-template-columns: 1fr 260px; gap: 16px; max-width: 760px; }
  .fld { display: block; margin-bottom: 10px; }
  .fld :global(.big) { height: 42px; font: 20px var(--serif); }
  .colors { display: flex; gap: 8px; }
  .sw { width: 28px; height: 28px; border-radius: 50%; border: 0; cursor: pointer; background: var(--c); box-shadow: 0 0 0 2px #120d09, 0 0 0 3px var(--seam2); }
  .sw.on { box-shadow: 0 0 0 2px #120d09, 0 0 0 4px var(--brass-hi); }
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 0 16px; }
  @media (max-width: 760px) { .two, .grid { grid-template-columns: 1fr; } }
</style>
