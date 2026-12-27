<!-- Действие зоны по правилам D&D 5e: проверка с состоянием при провале или урон.
     Всё выбирается из списков, формул мастер не пишет. -->
<script lang="ts" module>
  import type { ZoneRule } from '../protocol/dnd5e/ZoneRule'

  /** Чем пополнить список действий зоны и с чего начать. */
  export const ZONE_RULES: { id: string; name: string; start: ZoneRule }[] = [
    { id: 'check', name: 'Проверка', start: { kind: 'check', roll: { kind: 'save', ability: 'wis' }, dc: 13, hideDc: false, condition: 'frightened' } },
    { id: 'damage', name: 'Урон', start: { kind: 'damage', save: 'dex', dc: 13, damage: '2d6', damageType: 'огонь', half: true } },
  ]
</script>

<script lang="ts">
  import { ABILITIES, abilityName, skillName, srd } from '../hero/srd'
  import type { Ability } from '../protocol/dnd5e/Ability'
  import type { Skill } from '../protocol/dnd5e/Skill'
  import { CONDITIONS } from '../table/conditions'

  let { rule: raw, onChange }: { rule: unknown; onChange: (rule: ZoneRule) => void } = $props()
  const rule = $derived(raw as ZoneRule)

  const TYPES = ['дробящий', 'колющий', 'рубящий', 'огонь', 'холод', 'электричество', 'кислота', 'яд', 'звук', 'некротическая энергия', 'излучение', 'психическая энергия', 'силовое поле']
  // Истощение копится уровнями, а захвату нужен держатель.
  const STATES = CONDITIONS.filter((c) => c.id !== 'exhaustion' && c.id !== 'grappled')
  const dice = $derived.by(() => {
    const m = /^(\d+)d(\d+)(?:\+(\d+))?$/.exec(rule.kind === 'damage' ? rule.damage : '')
    return m ? { n: Number(m[1]), die: Number(m[2]), plus: Number(m[3] ?? 0) } : { n: 2, die: 6, plus: 0 }
  })
  const val = (e: Event) => (e.currentTarget as HTMLInputElement | HTMLSelectElement).value
  const num = (e: Event, min: number, max: number, or: number) => {
    const n = Math.round(Number(val(e)))
    return val(e) === '' || !Number.isFinite(n) ? or : Math.max(min, Math.min(max, n))
  }

  function roll(e: Event) {
    if (rule.kind !== 'check') return
    const [kind, id] = val(e).split(':')
    onChange({ ...rule, roll: kind === 'skill' ? { kind: 'skill', skill: id as Skill } : { kind: kind as 'save' | 'ability', ability: id as Ability } })
  }
  function hurt(patch: Partial<{ n: number; die: number; plus: number }>) {
    if (rule.kind !== 'damage') return
    const d = { ...dice, ...patch }
    onChange({ ...rule, damage: `${d.n}d${d.die}${d.plus ? `+${d.plus}` : ''}` })
  }
  const rollId = $derived(rule.kind !== 'check' ? '' : rule.roll.kind === 'skill' ? `skill:${rule.roll.skill}`
    : rule.roll.kind === 'save' || rule.roll.kind === 'ability' ? `${rule.roll.kind}:${rule.roll.ability}` : '')
</script>

{#if rule.kind === 'check'}
  <div class="two wide">
    <label><span class="lab">Что бросить</span>
      <select class="f" value={rollId} onchange={roll}>
        <optgroup label="Спасбросок">{#each ABILITIES as a (a)}<option value="save:{a}">Спасбросок: {abilityName(a)}</option>{/each}</optgroup>
        <optgroup label="Характеристика">{#each ABILITIES as a (a)}<option value="ability:{a}">{abilityName(a)}</option>{/each}</optgroup>
        <optgroup label="Навык">{#each srd.meta.skills as s (s.id)}<option value="skill:{s.id}">{skillName(s.id as Skill)}</option>{/each}</optgroup>
      </select></label>
    <label><span class="lab">СЛ</span>
      <input class="f" type="number" min="1" max="30" value={rule.dc} onchange={(e) => onChange({ ...rule, dc: num(e, 1, 30, 13) })} /></label>
  </div>
  <label><span class="lab">При провале</span>
    <select class="f" value={rule.condition} onchange={(e) => onChange({ ...rule, condition: val(e) })}>
      <option value="">ничего, только бросок</option>
      {#each STATES as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
    </select></label>
  <label class="chk"><input type="checkbox" checked={rule.hideDc} onchange={(e) => onChange({ ...rule, hideDc: (e.currentTarget as HTMLInputElement).checked })} />Не показывать СЛ игроку</label>
  <p class="hint">Игрок бросает сам кнопкой в летописи, за существ мастера бросает сервер. Состояние снимает мастер.</p>
{:else}
  <div class="three">
    <label><span class="lab">Костей</span>
      <input class="f" type="number" min="1" max="40" value={dice.n} onchange={(e) => hurt({ n: num(e, 1, 40, 2) })} /></label>
    <label><span class="lab">Кость</span>
      <select class="f" value={dice.die} onchange={(e) => hurt({ die: Number(val(e)) })}>
        {#each [4, 6, 8, 10, 12] as d (d)}<option value={d}>к{d}</option>{/each}
      </select></label>
    <label><span class="lab">Плюс</span>
      <input class="f" type="number" min="0" max="99" value={dice.plus} onchange={(e) => hurt({ plus: num(e, 0, 99, 0) })} /></label>
  </div>
  <label><span class="lab">Вид урона</span>
    <select class="f" value={rule.damageType} onchange={(e) => onChange({ ...rule, damageType: val(e) })}>
      {#each TYPES as t (t)}<option value={t}>{t}</option>{/each}
    </select></label>
  <div class="two wide">
    <label><span class="lab">Спасбросок</span>
      <select class="f" value={rule.save ?? ''} onchange={(e) => onChange({ ...rule, save: (val(e) || null) as Ability | null })}>
        <option value="">без спасброска</option>
        {#each ABILITIES as a (a)}<option value={a}>{abilityName(a)}</option>{/each}
      </select></label>
    {#if rule.save}<label><span class="lab">СЛ</span>
      <input class="f" type="number" min="1" max="30" value={rule.dc} onchange={(e) => onChange({ ...rule, dc: num(e, 1, 30, 13) })} /></label>{/if}
  </div>
  {#if rule.save}<label class="chk"><input type="checkbox" checked={rule.half} onchange={(e) => onChange({ ...rule, half: (e.currentTarget as HTMLInputElement).checked })} />При успехе — половина урона</label>{/if}
{/if}

<style>
  .two { display: grid; grid-template-columns: 1.7fr 0.8fr; gap: 8px; margin-bottom: 6px; }
  .three { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: 8px; margin-bottom: 6px; }
  .chk { display: flex; align-items: center; gap: 8px; padding: 6px 0 3px; cursor: pointer; }
  .chk input { accent-color: var(--accent); width: 15px; height: 15px; }
  .hint { margin: 6px 0 0; }
</style>
