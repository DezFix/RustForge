<!-- Повышение уровня: хиты — среднее или бросок (бросает сервер, видно в летописи). -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Character } from '../protocol/Character'
  import type { TableLink } from '../table/state.svelte'
  import { findClass, signed } from './srd'

  let { c, link, onClose }: { c: Character; link: TableLink; onClose: () => void } = $props()
  const cl = $derived(findClass(c.sheet.class))
  const next = $derived(c.sheet.level + 1)
  const con = $derived(c.derived.mods[2])
  const avg = $derived(Math.floor(c.derived.hitDie / 2) + 1)
  const newFeatures = $derived(cl?.features.filter((f) => f.level === next) ?? [])
  const sub = $derived(cl?.subclasses.find((s) => s.id === c.sheet.subclass))
  const subFeatures = $derived(sub?.features.filter((f) => f.level === next) ?? [])

  function go(roll: boolean) {
    link.send({ type: 'levelUp', id: c.id, rollHp: roll })
    onClose()
  }
</script>

<div class="veil" role="dialog" aria-modal="true" aria-label="Повышение уровня">
  <div class="box">
    <div class="ph">Новый уровень</div>
    <h2 class="sc">{c.sheet.name}: {cl?.name} {c.sheet.level} → {next}</h2>
    {#if newFeatures.length || subFeatures.length || next === 3}
      <ul>
        {#if next === 3 && !sub}<li><b>{cl?.subclassLabel}</b> — выбор подкласса</li>{/if}
        {#each [...newFeatures, ...subFeatures] as f (f.name)}<li><b>{f.name}.</b> {f.text}</li>{/each}
      </ul>
    {/if}
    <p class="muted">Хиты: кость к{c.derived.hitDie} {signed(con)} Тел.</p>
    <div class="btns">
      <button class="b gold" onclick={() => go(false)}><Icon name="up" size={16} />Среднее: {avg} {signed(con)}</button>
      <button class="b" onclick={() => go(true)}><Icon name="dice" size={16} />Бросить к{c.derived.hitDie}</button>
      <button class="b ghost" onclick={onClose}>Отмена</button>
    </div>
    <p class="dim small">Новые черты, подкласс и заклинания выбираются потом в конструкторе — лист подскажет.</p>
  </div>
</div>

<style>
  .veil { position: fixed; inset: 0; z-index: 50; background: rgba(0, 0, 0, .7); display: grid; place-items: center; }
  .box { width: min(560px, 94vw); background: var(--noise), linear-gradient(#251b14, #15100c); border: 1px solid var(--seam2); border-radius: 6px; padding: 8px 26px 20px; box-shadow: 0 20px 50px #000; }
  h2 { font-size: 26px; color: var(--brass-hi); text-align: center; }
  ul { font: 14.5px/1.5 var(--serif); padding-left: 20px; }
  b { font-weight: normal; color: var(--brass-hi); }
  .btns { display: flex; gap: 10px; flex-wrap: wrap; }
</style>
