<!-- Карточка героя в правой колонке «Героев»: портрет, главные числа и
     «Откуда цифры» (считается на сервере). Для систем без этих чисел —
     только портрет, имя и строка из каталога. -->
<script lang="ts">
  import type { Character } from './character'
  import type { TableLink } from '../table/state.svelte'
  import Medallion from './Medallion.svelte'
  import { abilityName, signed } from './srd'

  let { c, line = '', link, onPortrait }: { c: Character; line?: string; link: TableLink; onPortrait?: () => void } = $props()
  // Числа D&D (у других систем в записи их нет).
  const d = $derived(c.derived?.explain ? c.derived : undefined)
  const sheet = $derived(c.sheet)
</script>

<div class="hcard">
  <button class="portrait" onclick={onPortrait} disabled={!onPortrait} title={onPortrait ? 'Сменить портрет' : ''}>
    <Medallion portrait={sheet?.portrait} color={sheet?.color ?? '#555'} name={sheet?.name || c.name} {link} size={96} />
  </button>
  <h2>{sheet?.name || c.name || 'Безымянный'}</h2>
  <div class="sub">{d?.line || line || 'вид, класс и предыстория ещё не выбраны'}</div>
  {#if d}
    <div class="kv">
      <div><b>{d.ac}</b><small>КЗ</small></div>
      <div><b>{d.hpMax}</b><small>Хиты</small></div>
      <div><b>{signed(d.prof)}</b><small>Мастер.</small></div>
      <div><b>{signed(d.initiative)}</b><small>Иниц.</small></div>
      <div><b>{d.speed}</b><small>Скорость</small></div>
      <div><b>{d.passivePerception}</b><small>Внимат.</small></div>
    </div>
    {#if d.explain.length}
      <div class="why"><b>Откуда цифры:</b>
        {#each d.explain as e, i (e.label)}{i ? ' · ' : ' '}{e.label} {e.value} = {e.formula}{/each}
      </div>
    {/if}
    <div class="why"><b>Спасброски:</b>
      {#each d.saves.filter((s) => s.proficient) as s, i (s.ability)}{i ? ', ' : ' '}{abilityName(s.ability)} {signed(s.bonus)}{:else} класс ещё не выбран{/each}
    </div>
  {/if}
</div>

<style>
  .portrait { display: block; margin: 4px auto 8px; background: none; border: 0; padding: 0; border-radius: 50%; cursor: pointer; }
  .portrait:disabled { cursor: default; }
  .portrait:hover:not(:disabled) { box-shadow: 0 0 0 2px var(--accent); }
  h2 { text-align: center; margin: 0; font: 600 22px var(--serif); }
  .sub { text-align: center; color: var(--dim); font-size: 12.5px; margin-bottom: 10px; }
  .kv { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; }
  .kv div { border: 1px solid var(--line); border-radius: 4px; text-align: center; padding: 3px; background: #0004; }
  .kv b { display: block; font-size: 18px; }
  .kv small { color: var(--dim); font-size: 10.5px; text-transform: uppercase; }
  .why { margin-top: 10px; font-size: 12.5px; color: var(--dim); line-height: 1.5; }
  .why b { color: var(--text); }
</style>
