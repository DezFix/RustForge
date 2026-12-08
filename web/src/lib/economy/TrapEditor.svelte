<!-- Редактор правил ловушки D&D 5e: на кого срабатывает, спасбросок, СЛ и урон.
     Ловушка — заметка мастера ядра; правила хранит система на этой заметке. -->
<script lang="ts">
  import { ABILITIES, abilityName, skillName } from '../hero/srd'
  import type { Skill } from '../protocol/dnd5e/Skill'
  import type { Ability } from '../protocol/dnd5e/Ability'
  import type { TrapRule } from '../protocol/dnd5e/TrapRule'
  import type { TrapTrigger } from '../protocol/dnd5e/TrapTrigger'
  import type { Note } from '../protocol/Note'
  import type { TableLink } from '../table/state.svelte'

  let { note, link }: { note: Note; link: TableLink } = $props()

  const DEFAULT: TrapRule = {
    trigger: 'anyone', save: 'dex', dc: 13, damage: '2d10', damageType: 'колющий', half: true,
    detectDc: 15, detectSkill: 'perception', detectRadius: 10,
  }
  const DETECT_SKILLS: Skill[] = ['perception', 'insight', 'investigation']
  const TRIGGERS: { id: TrapTrigger; name: string }[] = [
    { id: 'anyone', name: 'Любое существо' },
    { id: 'heroes', name: 'Только герои игроков' },
    { id: 'others', name: 'Только существа мастера' },
  ]
  const TYPES = ['колющий', 'рубящий', 'дробящий', 'огонь', 'холод', 'кислота', 'яд', 'электричество', 'некротическая энергия']

  const rule = $derived((note as Note & { trap?: TrapRule }).trap ?? null)
  let damage = $state('')
  let damageType = $state('')
  $effect(() => {
    damage = rule?.damage ?? ''
    damageType = rule?.damageType ?? ''
  })

  function save(patch: Partial<TrapRule> | null) {
    const next = patch === null ? null : { ...(rule ?? DEFAULT), ...patch }
    link.send({ type: 'setTrap', note: note.id, rule: next })
  }
  const value = (e: Event) => (e.currentTarget as HTMLInputElement | HTMLSelectElement).value
</script>

<div class="trap">
  <div class="ph left">Правила ловушки (D&D 5e)</div>
  {#if !rule}
    <p class="hint">Без правил ловушка только останавливает героя и сообщает мастеру.</p>
    <button class="b wide" onclick={() => save({})}>Задать спасбросок и урон</button>
  {:else}
    <label class="fld"><span class="lab">Условие: на кого срабатывает</span>
      <select class="f" value={rule.trigger} onchange={(e) => save({ trigger: value(e) as TrapTrigger })}>
        {#each TRIGGERS as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
      </select></label>
    <div class="two">
      <label><span class="lab">Спасбросок</span>
        <select class="f" value={rule.save} onchange={(e) => save({ save: value(e) as Ability })}>
          {#each ABILITIES as a (a)}<option value={a}>{abilityName(a)}</option>{/each}
        </select></label>
      <label><span class="lab">СЛ</span>
        <input class="f" type="number" min="1" max="30" value={rule.dc}
          onchange={(e) => save({ dc: Math.max(1, Math.min(30, Math.round(Number(value(e)) || 13))) })} /></label>
      <label><span class="lab">Урон</span>
        <input class="f" placeholder="2d10" maxlength="40" bind:value={damage}
          onblur={() => damage !== rule.damage && save({ damage })} /></label>
      <label><span class="lab">Вид урона</span>
        <input class="f" list="trap-damage-types" maxlength="30" bind:value={damageType}
          onblur={() => damageType !== rule.damageType && save({ damageType })} /></label>
    </div>
    <datalist id="trap-damage-types">{#each TYPES as t (t)}<option value={t}></option>{/each}</datalist>
    <label class="chk"><input type="checkbox" checked={rule.half} onchange={(e) => save({ half: (e.currentTarget as HTMLInputElement).checked })} />При успехе — половина урона</label>
    <p class="hint">Сработав, ловушка бросает спасбросок {abilityName(rule.save)} СЛ {rule.dc}: при провале {rule.damage || 'без урона'}{rule.damage && rule.damageType ? ` (${rule.damageType})` : ''}{rule.damage ? (rule.half ? ', при успехе половина' : ', при успехе ничего') : ''}.</p>
    <div class="ph left">Обнаружение</div>
    <label class="chk"><input type="checkbox" checked={rule.detectDc !== null}
      onchange={(e) => save({ detectDc: (e.currentTarget as HTMLInputElement).checked ? 15 : null })} />Герой может заметить ловушку</label>
    {#if rule.detectDc !== null}
      <div class="three">
        <label><span class="lab">Навык</span>
          <select class="f" value={rule.detectSkill} onchange={(e) => save({ detectSkill: value(e) as Skill })}>
            {#each DETECT_SKILLS as s (s)}<option value={s}>{skillName(s)}</option>{/each}
          </select></label>
        <label><span class="lab">СЛ</span>
          <input class="f" type="number" min="1" max="30" value={rule.detectDc}
            onchange={(e) => save({ detectDc: Math.max(1, Math.min(30, Math.round(Number(value(e)) || 15))) })} /></label>
        <label><span class="lab">Радиус, фт</span>
          <input class="f" type="number" min="0" max="120" step="5" value={rule.detectRadius}
            onchange={(e) => save({ detectRadius: Math.max(0, Math.min(120, Math.round(Number(value(e)) || 0))) })} /></label>
      </div>
      <p class="hint">Когда герой проходит в {rule.detectRadius} фт от ловушки, сервер тихо бросает к20 + {skillName(rule.detectSkill)} против СЛ {rule.detectDc} — один раз на героя. Итог видит только мастер; заметивший получает шёпот, и ловушка появляется на карте у игроков.</p>
    {/if}
    <button class="b ghost wide" onclick={() => save(null)}>Убрать правила</button>
  {/if}
</div>

<style>
  .trap { margin: 4px 0 12px; }
  .ph { padding: 4px 0 6px; }
  .fld { display: block; margin-bottom: 8px; }
  .three { display: grid; grid-template-columns: 1.4fr 0.8fr 1fr; gap: 8px; margin-bottom: 6px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin-bottom: 6px; }
  .chk { display: flex; align-items: center; gap: 8px; padding: 3px 0; cursor: pointer; }
  .chk input { accent-color: var(--accent); width: 15px; height: 15px; }
  .hint { font: italic 13px var(--serif); color: var(--muted); margin: 6px 0; }
  .wide { width: 100%; }
</style>
