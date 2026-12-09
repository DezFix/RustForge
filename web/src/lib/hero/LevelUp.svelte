<!-- Повышение уровня: хиты — среднее или бросок (бросает сервер, видно в летописи). -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import Modal from '../ui/Modal.svelte'
  import type { Character } from './character'
  import type { TableLink } from '../table/state.svelte'
  import { findClass, signed } from './srd'

  let { c, link, onClose }: { c: Character; link: TableLink; onClose: () => void } = $props()
  const cl = $derived(findClass(c.sheet.class))
  const next = $derived(c.sheet.level + 1)
  const con = $derived(c.derived.mods[2])
  const avg = $derived(Math.floor(c.derived.hitDie / 2) + 1)
  const newFeatures = $derived(cl?.features.filter((f) => f.level === next) ?? [])
  /** Подкласс выбирается здесь же, с 3 уровня, если ещё не выбран. */
  let picked = $state('')
  const sub = $derived(cl?.subclasses.find((s) => s.id === (c.sheet.subclass || picked)))
  const choose = $derived(next >= 3 && !c.sheet.subclass && !!cl?.subclasses.length)
  const subFeatures = $derived(sub?.features.filter((f) => f.level === next || (choose && f.level <= next)) ?? [])

  function go(roll: boolean) {
    link.send({ type: 'levelUp', id: c.id, rollHp: roll, subclass: choose ? picked : undefined })
    onClose()
  }
</script>

<Modal title="Повышение уровня" width={520} {onClose}>
    <h2>{c.sheet.name}: {cl?.name} {c.sheet.level} → {next}</h2>
    {#if choose && cl}
      <h3>{cl.subclassLabel}: выберите</h3>
      <div class="subs">
        {#each cl.subclasses as s (s.id)}
          <button class="sub" class:on={picked === s.id} onclick={() => (picked = s.id)}><b>{s.name}</b><small>{s.summary}</small></button>
        {/each}
      </div>
    {/if}
    {#if newFeatures.length || subFeatures.length}
      <ul>
        {#each [...newFeatures, ...subFeatures] as f (f.name)}<li><b>{f.name}.</b> {f.text}</li>{/each}
      </ul>
    {/if}
    <p class="muted">Хиты: кость к{c.derived.hitDie} {signed(con)} Тел.</p>
    <p class="note">Новые черты и заклинания выбираются потом в конструкторе — лист подскажет.</p>
    {#snippet foot()}
      <button class="b" onclick={onClose}>Отмена</button>
      <button class="b" disabled={choose && !picked} onclick={() => go(true)}><Icon name="dice" size={14} />Бросить к{c.derived.hitDie}</button>
      <button class="b primary" disabled={choose && !picked} title={choose && !picked ? 'Сначала выберите подкласс' : ''} onclick={() => go(false)}><Icon name="up" size={14} />Среднее: {avg} {signed(con)}</button>
    {/snippet}
</Modal>

<style>
  h2 { font: 600 19px var(--serif); color: var(--text); margin: 0; }
  ul { margin: 0; padding-left: 20px; font-size: 13.5px; line-height: 1.5; }
  b { color: var(--brass-hi); }
  p { margin: 0; }
  h3 { margin: 4px 0 0; font: 600 14px var(--sans); color: var(--brass); }
  .subs { display: grid; gap: 6px; }
  .sub { text-align: left; display: grid; gap: 2px; background: var(--panel-2); border: 1px solid var(--line); border-radius: 6px; padding: 6px 10px; color: var(--text); cursor: pointer; }
  .sub:hover { border-color: var(--line-hi); }
  .sub.on { border-color: var(--accent); box-shadow: 0 0 6px #ff640055 inset; }
  .sub small { color: var(--muted); font-size: 12px; }
</style>
