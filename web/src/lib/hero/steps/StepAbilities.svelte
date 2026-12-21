<!-- Шаг «Характеристики» (экран 6 макета): способ, пул значений, шесть гербов,
     бонусы предыстории. Значения можно выбирать списком или перетаскивать. -->
<script lang="ts">
  import Icon, { type IconName } from '../../ui/Icon.svelte'
  import type { AbilityMethod } from '../../protocol/dnd5e/AbilityMethod'
  import type { Character } from '../character'
  import type { Sheet } from '../../protocol/dnd5e/Sheet'
  import type { TableLink } from '../../table/state.svelte'
  import type { HeroActions } from '../heroes'
  import { ABILITIES, abilityName, findBackground, findClass, signed } from '../srd'

  let { c, actions, link }: { c: Character; actions: HeroActions; link: TableLink } = $props()

  const STANDARD = [15, 14, 13, 12, 10, 8]
  const COST: Record<number, number> = { 8: 0, 9: 1, 10: 2, 11: 3, 12: 4, 13: 5, 14: 7, 15: 9 }
  const methods: { id: AbilityMethod; icon: IconName; name: string; note: string }[] = [
    { id: 'standard', icon: 'scroll', name: 'Стандартный набор', note: '15 · 14 · 13 · 12 · 10 · 8' },
    { id: 'pointBuy', icon: 'hourglass', name: 'Покупка очков', note: '27 очков, от 8 до 15' },
    { id: 'roll', icon: 'dice', name: 'Броски 4d6', note: 'отбросить меньший, ×6' },
    { id: 'manual', icon: 'quill', name: 'Вручную', note: 'для своих правил' },
  ]

  const s = $derived(c.sheet)
  const cl = $derived(findClass(s.class))
  const bg = $derived(findBackground(s.background))
  const pool = $derived(s.method === 'standard' ? STANDARD : s.method === 'roll' ? s.rolled : [])
  const spent = $derived(s.base.reduce((sum, v) => sum + (COST[v] ?? 0), 0))

  /** Какие значения пула уже заняты (с учётом повторов). */
  const usedFlags = $derived.by(() => {
    const left = [...s.base]
    return pool.map((v) => {
      const i = left.indexOf(v)
      if (i < 0) return false
      left[i] = -1
      return true
    })
  })

  function setBase(base: number[]) {
    actions.edit(c, { base: base as Sheet['base'] })
  }

  function setMethod(m: AbilityMethod) {
    if (m === s.method) return
    actions.edit(c, { method: m, base: (m === 'pointBuy' ? [8, 8, 8, 8, 8, 8] : [0, 0, 0, 0, 0, 0]) as Sheet['base'] })
  }

  /** Значения, которые можно поставить в герб `i` (свободные + текущее). */
  function options(i: number): number[] {
    const left = [...pool]
    s.base.forEach((v, j) => {
      if (j === i || v === 0) return
      const k = left.indexOf(v)
      if (k >= 0) left.splice(k, 1)
    })
    return [...new Set(left)].sort((a, b) => b - a)
  }

  function assign(i: number, v: number) {
    const base = [...s.base]
    base[i] = v
    setBase(base)
  }

  // --- перетаскивание: значение из пула или обмен гербов ---
  function dragStart(e: DragEvent, payload: string) {
    e.dataTransfer?.setData('text/x-ability', payload)
  }
  function drop(e: DragEvent, i: number) {
    e.preventDefault()
    const data = e.dataTransfer?.getData('text/x-ability')
    if (!data) return
    const base = [...s.base]
    if (data.startsWith('crest:')) {
      const j = Number(data.slice(6))
      ;[base[i], base[j]] = [base[j], base[i]]
    } else {
      const v = Number(data.slice(5))
      // Одинаковых значений может выпасть несколько: занят ли именно этот
      // кубик, считаем по пулу. Свободных не осталось — меняем местами.
      if (!options(i).includes(v)) {
        const j = base.indexOf(v)
        if (j >= 0) base[j] = base[i]
      }
      base[i] = v
    }
    setBase(base)
  }

  // --- бонусы предыстории ---
  const bonusSum = $derived(s.bonus.reduce((a, b) => a + b, 0))
  function bonusOk(i: number, v: number): boolean {
    const others = s.bonus.filter((_, j) => j !== i)
    const sum = others.reduce((a, b) => a + b, 0) + v
    if (sum > 3) return false
    if (v === 2 && others.some((x) => x === 2)) return false
    if (v === 2 && others.filter((x) => x === 1).length > 1) return false
    if (v === 1 && others.includes(2) && others.includes(1)) return false
    return true
  }
  function setBonus(i: number, v: number) {
    const bonus = [...s.bonus]
    bonus[i] = v
    actions.edit(c, { bonus: bonus as Sheet['bonus'] })
  }
</script>

<div class="meth">
  {#each methods.filter((m) => m.id !== 'manual' || actions.table.me?.isMaster) as m (m.id)}
    <button class="mc" class:on={s.method === m.id} onclick={() => setMethod(m.id)}>
      <Icon name={m.icon} size={24} />
      <b>{m.name}</b><small>{m.note}</small>
    </button>
  {/each}
</div>

{#if s.method === 'roll' && s.rolled.length !== 6}
  <div class="pool">
    <button class="b primary" onclick={() => link.send({ type: 'rollAbilities', id: c.id })}><Icon name="dice" size={16} />Бросить 4d6 ×6</button>
    <span class="dim small">броски делает мастерский сервер и показывает в летописи</span>
  </div>
{:else if pool.length}
  <div class="pool">
    <span class="muted small">Значения:</span>
    {#each pool as v, k (k)}
      <span class="chipv" class:used={usedFlags[k]} draggable={!usedFlags[k]} ondragstart={(e) => dragStart(e, `pool:${v}`)} role="listitem">{v}</span>
    {/each}
    <span class="dim small">
      {usedFlags.every(Boolean) ? 'все распределены · перетащите, чтобы поменять местами' : 'перетащите значение на герб или выберите его списком'}
    </span>
    {#if s.method === 'roll'}
      <button class="b ghost" onclick={() => link.send({ type: 'rollAbilities', id: c.id })} title="Бросить заново (увидят все)"><Icon name="refresh" size={15} />Заново</button>
    {/if}
  </div>
{:else if s.method === 'pointBuy'}
  <div class="pool"><span class="muted">Потрачено <b class="gold">{spent}</b> из 27 очков</span></div>
{:else}
  <div class="pool"><span class="muted small">{actions.table.me?.isMaster ? 'Впишите значения от 3 до 20.' : 'Значения задал мастер.'}</span></div>
{/if}

<div class="crests">
  {#each ABILITIES as a, i (a)}
    {@const base = s.base[i]}
    {@const total = c.derived.scores[i]}
    <div class="abw" class:key={cl?.primary.includes(a)} draggable={base > 0 && pool.length > 0} ondragstart={(e) => dragStart(e, `crest:${i}`)}
      ondragover={(e) => e.preventDefault()} ondrop={(e) => drop(e, i)} role="group" aria-label={abilityName(a)}>
      <div class="ab">
        <span class="nm">{abilityName(a)}</span>
        {#if s.method === 'manual' && !actions.table.me?.isMaster}
          <span>{s.base[i]}</span>
        {:else if s.method === 'manual'}
          <input class="val num" type="number" min="3" max="20" value={base || ''} placeholder="—"
            onchange={(e) => assign(i, Math.max(0, Math.min(20, Number((e.currentTarget as HTMLInputElement).value) || 0)))} />
        {:else if s.method === 'pointBuy'}
          <span class="val">{total}</span>
          <span class="pb">
            <button disabled={base <= 8} onclick={() => assign(i, base - 1)} aria-label="меньше">−</button>
            <button disabled={base >= 15 || spent - (COST[base] ?? 0) + (COST[base + 1] ?? 99) > 27} onclick={() => assign(i, base + 1)} aria-label="больше">+</button>
          </span>
        {:else}
          <span class="val">{base ? total : '—'}</span>
          {#if pool.length}
            <select class="pick" value={base} onchange={(e) => assign(i, Number((e.currentTarget as HTMLSelectElement).value))} aria-label="Значение">
              <option value={0}>—</option>
              {#each options(i) as v (v)}<option value={v}>{v}</option>{/each}
            </select>
          {/if}
        {/if}
        <span class="mod">{base ? signed(c.derived.mods[i]) : '·'}</span>
        <span class="bon" title={s.bonus[i] ? 'Прибавка предыстории' : 'Прибавка черт'}>{base && total !== base ? `${base} + ${total - base}` : ''}</span>
      </div>
    </div>
  {/each}
</div>

<div class="lower">
  {#if bg}
    <div class="glass box">
      <div class="bt">Дар предыстории «{bg.name}»</div>
      <div class="muted small">+2 и +1 (или +1 трижды) к {bg.abilities.map((a) => abilityName(a)).join(', ')} · распределено {bonusSum} из 3</div>
      <div class="bonus">
        {#each bg.abilities as a (a)}
          {@const i = ABILITIES.indexOf(a)}
          <div class="brow">
            <span>{abilityName(a)}</span>
            {#each [0, 1, 2] as v (v)}
              <button class="chip" class:on={s.bonus[i] === v && v > 0} disabled={!bonusOk(i, v)} onclick={() => setBonus(i, v)}>{v ? `+${v}` : '0'}</button>
            {/each}
          </div>
        {/each}
      </div>
    </div>
  {:else}
    <div class="glass box"><span class="hint">Сначала выберите предысторию — она даёт +2 и +1 к характеристикам.</span></div>
  {/if}
  {#if cl}
    <div class="glass box tip">
      <Icon name="star" size={22} />
      <div>Классу «{cl.name}» важнее всего {cl.primary.map((a) => abilityName(a)).join(' и ')}{cl.spellcasting ? `; заклинания — через ${abilityName(cl.spellcasting.ability).toLowerCase()}` : ''}. Не забудьте Телосложение — это хиты.</div>
    </div>
  {/if}
</div>

<style>
  .meth { display: grid; grid-template-columns: repeat(4, 1fr); gap: 14px; margin: 0 0 22px; }
  .mc { padding: 14px 14px 12px; border-radius: 4px; background: #0004; border: 1px solid var(--seam); text-align: left; color: var(--muted); cursor: pointer; display: flex; flex-direction: column; }
  .mc b { display: block; font: 15px var(--sans); font-weight: normal; color: var(--text); margin-top: 6px; }
  .mc small { color: var(--muted); }
  .mc.on { border-color: var(--brass); background: #ff640018;  color: var(--brass-hi); }
  .pool { display: flex; align-items: center; flex-wrap: wrap; gap: 10px; margin-bottom: 20px; min-height: 42px; }
  .chipv { width: 42px; height: 42px; display: grid; place-items: center; border-radius: 50%; font: 17px var(--sans); background: radial-gradient(circle at 35% 30%, #4a4542, #1b1a19); box-shadow: 0 0 0 1px #000, 0 0 0 2px var(--brass-lo); cursor: grab; }
  .chipv.used { opacity: .28; cursor: default; }
  .gold { color: var(--brass-hi); font-weight: normal; }

  .crests { display: grid; grid-template-columns: repeat(6, 1fr); gap: 18px; }
  .abw { position: relative; filter: drop-shadow(0 6px 10px #000); }
  .abw::before { content: ''; position: absolute; inset: -2px; background: var(--seam2); clip-path: polygon(50% 0, 100% 9%, 100% 66%, 50% 100%, 0 66%, 0 9%); }
  .abw.key::before { background: var(--accent); }
  .ab { position: relative; height: 210px; display: flex; flex-direction: column; align-items: center; padding-top: 22px; background: var(--panel-2); clip-path: polygon(50% 0, 100% 9%, 100% 66%, 50% 100%, 0 66%, 0 9%); }
  .nm { font: 13px var(--sans); color: var(--muted); }
  .abw.key .nm { color: var(--brass-hi); }
  .val { font: 52px/1.05 var(--serif); margin: 4px 0 2px; }
  .num { width: 74px; text-align: center; background: transparent; border: 0; border-bottom: 1px solid var(--seam2); color: var(--text); font: 44px var(--serif); outline: none; appearance: textfield; -moz-appearance: textfield; }
  .num::-webkit-inner-spin-button { display: none; }
  .pick { position: absolute; top: 40px; left: 50%; transform: translateX(-50%); width: 70px; height: 60px; opacity: 0; cursor: pointer; }
  .pb { display: flex; gap: 6px; margin-bottom: 4px; }
  .pb button { width: 24px; height: 22px; border-radius: 4px; border: 1px solid var(--seam2); background: var(--panel-2); color: var(--text); cursor: pointer; }
  .pb button:disabled { opacity: .3; cursor: default; }
  .mod { width: 52px; height: 30px; border-radius: 15px; display: grid; place-items: center; background: #0006; border: 1px solid var(--brass-lo); color: var(--brass-hi); font: 17px var(--serif); }
  .bon { font-size: 10.5px; color: var(--life); margin-top: 9px; height: 14px; text-align: center; padding: 0 6px; }

  .lower { display: flex; gap: 16px; margin-top: 26px; flex-wrap: wrap; }
  .box { flex: 1; min-width: 280px; padding: 14px 16px; }
  .bt { font: 15px var(--sans); color: var(--brass-hi); }
  .bonus { display: flex; flex-direction: column; gap: 6px; margin-top: 10px; }
  .brow { display: flex; align-items: center; gap: 6px; font: 13px var(--sans); }
  .brow span { width: 130px; }
  .tip { display: flex; gap: 10px; color: var(--brass-hi); font: 13.5px/1.5 var(--sans); border-color: var(--brass-lo); }
  .tip div { color: var(--text); }

  @media (max-width: 1250px) {
    .crests { grid-template-columns: repeat(3, 1fr); }
    .meth { grid-template-columns: repeat(2, 1fr); }
  }
</style>
