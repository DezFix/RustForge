<script lang="ts">
  import type { Character } from '../character'
  import type { Skill } from '../../protocol/dnd5e/Skill'
  import type { HeroActions } from '../heroes'
  import { abilityShort, findBackground, findClass, findSpecies, signed, srd } from '../srd'

  let { c, actions }: { c: Character; actions: HeroActions } = $props()
  const s = $derived(c.sheet)
  const d = $derived(c.derived)
  const bgSkills = $derived(findBackground(s.background)?.skills ?? [])
  const cl = $derived(findClass(s.class))
  const sp = $derived(findSpecies(s.species))
  /** Навыки, из которых можно выбирать (сервер проверит так же). */
  const anySkill = $derived(
    cl?.skills.from.length === 0 ||
      sp?.skillChoice?.from.length === 0 ||
      (s.level >= 3 && !!cl?.subclasses.find((x) => x.id === s.subclass)?.skills) ||
      s.feats.some((f) => f.feat === 'skilled') ||
      findBackground(s.background)?.feat === 'skilled',
  )
  const allowed = $derived(new Set<Skill>([...(cl?.skills.from ?? []), ...(sp?.skillChoice?.from ?? [])]))
  const left = $derived(d.skillPicks - s.skills.length)

  function toggle(sk: Skill) {
    if (s.skills.includes(sk)) actions.edit(c, { skills: s.skills.filter((x) => x !== sk), expertise: s.expertise.filter((x) => x !== sk) })
    else if (left > 0) actions.edit(c, { skills: [...s.skills, sk] })
  }
  function toggleExpert(sk: Skill) {
    if (s.expertise.includes(sk)) actions.edit(c, { expertise: s.expertise.filter((x) => x !== sk) })
    else if (s.expertise.length < d.expertisePicks) actions.edit(c, { expertise: [...s.expertise, sk] })
  }
  const line = (sk: Skill) => d.skills.find((x) => x.skill === sk)
</script>

<p class="hint">
  Выбрано {s.skills.length} из {d.skillPicks}: класс — {cl?.skills.count ?? 0}{sp?.skillChoice ? `, ${sp.name.toLowerCase()} — ${sp.skillChoice.count}` : ''}.
  Навыки предыстории уже ваши.
</p>

<div class="grid">
  {#each srd.meta.skills as k (k.id)}
    {@const fromBg = bgSkills.includes(k.id)}
    {@const on = fromBg || s.skills.includes(k.id)}
    {@const can = fromBg || on || (left > 0 && (anySkill || allowed.has(k.id)))}
    <button class="sk" class:on class:fixed={fromBg} class:class={allowed.has(k.id)} disabled={!can || fromBg} onclick={() => toggle(k.id)}>
      <span class="p" class:ex={s.expertise.includes(k.id)}></span>
      <span class="nm">{k.name} <span class="a">{abilityShort(k.ability).toLowerCase()}</span>
        <small>{actions.table.gameSystem?.sheets?.lang?.['skillDescription.' + k.id]}</small>
      </span>
      <span class="val">{signed(line(k.id)?.bonus ?? 0)}</span>
      {#if fromBg}<span class="src">предыстория</span>{/if}
    </button>
  {/each}
</div>

{#if d.expertisePicks > 0}
  <div class="sect">Компетентность · {s.expertise.length} из {d.expertisePicks}</div>
  <p class="hint">Двойной бонус мастерства к выбранным навыкам.</p>
  <div class="chips">
    {#each d.skills.filter((x) => x.prof !== 'none') as x (x.skill)}
      <button class="chip" class:on={s.expertise.includes(x.skill)} onclick={() => toggleExpert(x.skill)}
        disabled={!s.expertise.includes(x.skill) && s.expertise.length >= d.expertisePicks}>
        {srd.meta.skills.find((m) => m.id === x.skill)?.name}
      </button>
    {/each}
  </div>
{/if}

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 6px 14px; margin-top: 12px; }
  .sk { display: flex; align-items: center; gap: 10px; padding: 7px 10px; border-radius: 4px; border: 1px solid var(--seam); background: #0f0e0d; color: var(--muted); cursor: pointer; text-align: left; font: 15px var(--serif); }
  .sk.class { color: var(--text); }
  .sk:disabled { cursor: default; opacity: .55; }
  .sk.fixed { opacity: 1; }
  .sk.on { border-color: var(--brass-lo); color: var(--brass-hi); background: #232120; }
  .p { width: 11px; height: 11px; transform: rotate(45deg); border: 1.5px solid currentColor; flex: none; }
  .sk.on .p { background: currentColor; }
  .p.ex { background: var(--blood-hi) !important; border-color: var(--blood-hi); }
  .nm { flex: 1; }
  .nm small { display: block; margin-top: 3px; color: var(--muted); font: 12px/1.35 var(--sans); }
  .a { font-size: 12px; color: var(--dim); }
  .val { font-size: 15px; }
  .src { font: italic 11px var(--serif); color: var(--dim); }
</style>
