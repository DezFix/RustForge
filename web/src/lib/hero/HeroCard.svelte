<!-- Карточка героя на пергаменте: считается на сервере на лету («Откуда цифры»). -->
<script lang="ts">
  import type { Character } from '../protocol/Character'
  import type { TableLink } from '../table/state.svelte'
  import Medallion from './Medallion.svelte'
  import { abilityName, signed } from './srd'

  let { c, link }: { c: Character; link: TableLink } = $props()
  const d = $derived(c.derived)
  const perception = $derived(d.passivePerception)
</script>

<div class="parch card">
  <div class="center">
    <Medallion portrait={c.sheet.portrait} color={c.sheet.color} name={c.sheet.name} {link} size={78} ring="#8a6a38" />
  </div>
  <h2 class="sc name">{c.sheet.name || 'Безымянный'}</h2>
  <div class="line">{d.line || 'вид, класс и предыстория ещё не выбраны'}</div>
  <div class="rule"></div>
  <div class="stats">
    <div><span class="rub">КЗ</span><b>{d.ac}</b></div>
    <div><span class="rub">Хиты</span><b>{d.hpMax}</b></div>
    <div><span class="rub">Мастерство</span><b>{signed(d.prof)}</b></div>
    <div><span class="rub">Иниц.</span><b>{signed(d.initiative)}</b></div>
    <div><span class="rub">Скорость</span><b>{d.speed}</b></div>
    <div><span class="rub">Внимат.</span><b>{perception}</b></div>
  </div>
  <div class="rule"></div>
  <div class="rub head">Откуда цифры</div>
  <div class="txt">
    {#each d.explain as e (e.label)}
      <div>{e.label} <em>{e.value}</em> = {e.formula}</div>
    {/each}
  </div>
  <div class="rub head">Спасброски</div>
  <div class="txt">
    {#each d.saves.filter((s) => s.proficient) as s (s.ability)}
      <span class="save">◆ {abilityName(s.ability)} {signed(s.bonus)}</span>
    {:else}
      <span class="none">класс ещё не выбран</span>
    {/each}
  </div>
</div>

<style>
  .card { border-radius: 3px; padding: 20px 18px; min-height: 100%; }
  .center { display: flex; justify-content: center; }
  .name { text-align: center; font-size: 26px; margin-top: 12px; color: #2a1608; }
  .line { text-align: center; font-family: var(--serif); font-style: italic; color: #5a4128; }
  .stats { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; text-align: center; font-family: var(--serif); margin: 12px 0; }
  .stats span { display: block; font-size: 11px; }
  .stats b { font-size: 26px; font-weight: normal; }
  .head { font-size: 13px; margin: 10px 0 4px; }
  .txt { font-family: var(--serif); font-size: 14px; line-height: 1.65; color: #3a2412; }
  .txt em { font-style: normal; color: #7a1a12; }
  .save { margin-right: 12px; white-space: nowrap; }
  .none { font-style: italic; color: #7a6448; }
</style>
