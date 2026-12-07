<!-- Окно «Действия» героя: атаки, заклинания, предметы и общие действия хода.
     Щелчок — сделать (атака бьёт выбранную цель или просит выбрать её на карте,
     заклинание с областью ставит шаблон). Любую строку можно перетащить в хотбар. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { Character } from '../../hero/character'
  import { findSpell, signed } from '../../hero/srd'
  import { knownSpells, automatedAreas } from '../battle'
  import type { TableLink, TableState } from '../state.svelte'
  import { dragSlot, type HotSlot, type Play } from './play.svelte'

  let { c, table, link, play, onRest }: { c: Character; table: TableState; link: TableLink; play: Play; onRest: () => void } = $props()

  const d = $derived(c.derived)
  const sc = $derived(d.spellcasting)
  const token = $derived(play.tokenOf(c.id))
  const readOnly = $derived(c.masterControlled && !table.me?.isMaster)
  const spells = $derived([...knownSpells(c)].map(findSpell).filter((s) => !!s).sort((a, b) => a.level - b.level || a.name.localeCompare(b.name)))
  const items = $derived(c.sheet.inventory.filter((it) => {
    const t = it.instance?.template
    return !!t && (t.consumable || t.maxCharges > 0 || !!t.formula)
  }))
  const target = $derived(play.ui.targets.map((id) => table.tokens.find((t) => t.id === id)).find((t) => t && t.id !== token?.id))
  const movement = $derived(table.movement && table.movement.token === token?.id ? table.movement : null)
  const myTurn = $derived(!!token && table.combat?.turn === token.id)

  function slotsLeft(level: number) {
    if (!sc || level === 0) return null
    return (sc.slots[level - 1] ?? 0) - (c.sheet.slotsUsed[level - 1] ?? 0)
  }

  function run(s: HotSlot) {
    if (!readOnly) play.run(s)
  }
</script>

<div class="acts">
  <div class="tgt">
    {#if !token}<span class="dim">Героя нет на этой сцене — атаки и заклинания бросаются без цели.</span>
    {:else if target}<Icon name="target" size={14} /> Цель: <b>{target.name}</b>
    {:else}<span class="dim">Цель не выбрана: атака попросит щёлкнуть по токену. Цель — клавиша Y или кнопка в HUD.</span>{/if}
  </div>

  {#if d.attacks.length}
    <h5>Атаки</h5>
    {#each d.attacks as a, i (i)}
      {@const s: HotSlot = { kind: 'attack', hero: c.id, index: i, name: a.name }}
      <div class="r" draggable="true" ondragstart={(e) => dragSlot(e, s)} role="listitem">
        <Icon name={a.ranged ? 'bow' : 'sword'} size={16} />
        <span class="n">{a.name}<small>{signed(a.toHit)} · {a.damage} {a.damageType}</small></span>
        <button class="b sm primary" disabled={readOnly} onclick={() => run(s)}>Атаковать</button>
      </div>
    {/each}
  {/if}

  {#if spells.length}
    <h5>Заклинания {#if sc}<small>СЛ {sc.dc} · атака {signed(sc.attack)}</small>{/if}</h5>
    {#each spells as sp (sp.id)}
      {@const s: HotSlot = { kind: 'spell', hero: c.id, spell: sp.id, name: sp.name }}
      {@const left = slotsLeft(sp.level)}
      <div class="r" draggable="true" ondragstart={(e) => dragSlot(e, s)} role="listitem">
        <Icon name="sparkle" size={16} />
        <span class="n">{sp.name}<small>{sp.level ? `${sp.level} круг` : 'заговор'}{left !== null ? ` · ячеек ${left}` : ''}{sp.damage ? ` · ${sp.damage}` : ''}{automatedAreas.has(sp.id) ? ' · область' : ''}</small></span>
        <button class="b sm" class:primary={!!sp.damage} disabled={readOnly || (left !== null && left <= 0)} onclick={() => run(s)}>
          {automatedAreas.has(sp.id) ? 'Наложить' : sp.attack ? 'Атаковать' : sp.damage ? 'Бросить' : 'Статья'}
        </button>
      </div>
    {/each}
  {/if}

  {#if items.length}
    <h5>Предметы</h5>
    {#each items as it (it.id)}
      {@const s: HotSlot = { kind: 'item', hero: c.id, item: it.id, name: it.name }}
      <div class="r" draggable="true" ondragstart={(e) => dragSlot(e, s)} role="listitem">
        <Icon name="bag" size={16} />
        <span class="n">{it.name}<small>{it.qty > 1 ? `×${it.qty}` : ''}{it.instance && it.instance.template.maxCharges > 0 ? ` · зарядов ${it.instance.charges}` : ''}</small></span>
        <button class="b sm" disabled={readOnly} onclick={() => run(s)}>Использовать</button>
      </div>
    {/each}
  {/if}

  <h5>Ход</h5>
  <div class="row">
    {#if movement}
      <button class="b sm" disabled={readOnly || movement.dashed} onclick={() => link.send({ type: 'dash', token: movement.token })}>Рывок · {movement.remaining} фт</button>
    {/if}
    {#if myTurn && !readOnly}
      <button class="b sm ember" onclick={() => link.send({ type: 'nextTurn' })}>Конец хода</button>
    {/if}
    <button class="b sm" disabled={readOnly || table.inCombat} onclick={onRest} title={table.inCombat ? 'Во время боя отдыхать нельзя' : ''}>Отдых</button>
    <button class="b sm ghost" draggable="true" ondragstart={(e) => dragSlot(e, { kind: 'roll', hero: c.id, roll: { kind: 'initiative' }, name: 'Инициатива' })}
      disabled={readOnly} onclick={() => run({ kind: 'roll', hero: c.id, roll: { kind: 'initiative' }, name: 'Инициатива' })}>Инициатива</button>
  </div>
  <p class="hint dim">Строки можно перетащить в хотбар внизу экрана.</p>
</div>

<style>
  .acts { padding: 8px 10px 12px; }
  .tgt { padding: 4px 6px; border: 1px solid var(--line); border-radius: 4px; background: #0004; font-size: 12.5px; display: flex; gap: 6px; align-items: center; }
  h5 { margin: 10px 0 2px; font: 600 12px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; display: flex; justify-content: space-between; }
  h5 small { color: var(--dim); text-transform: none; letter-spacing: 0; }
  .r { display: flex; align-items: center; gap: 8px; padding: 4px; border-bottom: 1px solid var(--line); cursor: grab; }
  .r :global(svg) { color: var(--brass); flex: none; }
  .n { flex: 1; min-width: 0; }
  .n small { display: block; color: var(--dim); font-size: 11.5px; }
  .row { display: flex; gap: 4px; flex-wrap: wrap; }
  .hint { font-size: 11.5px; margin: 8px 0 0; }
  .dim { color: var(--dim); }
</style>
