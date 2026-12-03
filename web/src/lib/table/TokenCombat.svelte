<!-- Боевая часть карточки токена: хиты (быстрое изменение, временные), состояния,
     инициатива и — у монстра — атаки одной кнопкой (попадание и урон). -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { HpChange } from '../protocol/HpChange'
  import type { Token } from '../protocol/Token'
  import type { TableLink, TableState } from './state.svelte'
  import { CONDITIONS, hex } from './conditions'

  let { token, table, link, isMaster }: { token: Token; table: TableState; link: TableLink; isMaster: boolean } = $props()

  let amount = $state(5)
  const hp = $derived(token.hp)
  const inCombat = $derived(table.combat?.order.find((x) => x.token === token.id))
  const monster = $derived(token.stat ? table.wikiCache[`monster/${token.stat}`]?.use.token : undefined)

  // Атаки монстра — из его статьи в вики.
  $effect(() => {
    if (token.stat && !table.wikiCache[`monster/${token.stat}`]) link.send({ type: 'wikiOpen', id: `monster/${token.stat}` })
  })

  const hpChange = (change: HpChange) => link.send({ type: 'changeHp', id: token.id, change })
  const setMax = (e: Event) => {
    const v = Math.max(1, Math.min(9999, Number((e.currentTarget as HTMLInputElement).value) || 0))
    hpChange({ kind: 'setMax', value: v })
  }
  const sign = (n: number) => (n >= 0 ? `+${n}` : `${n}`)

  function attack(a: { name: string; bonus: number | null; damage: string | null; save: string | null }) {
    const aud = token.hidden ? ({ kind: 'master' } as const) : ({ kind: 'public' } as const)
    if (a.bonus !== null) link.send({ type: 'roll', formula: `1d20${a.bonus >= 0 ? '+' : ''}${a.bonus}`, label: `${token.name}: ${a.name} — атака`, audience: aud })
    if (a.damage) link.send({ type: 'roll', formula: a.damage, label: `${token.name}: ${a.name} — урон${a.save ? `, спасбросок ${a.save}` : ''}`, audience: aud, effect: 'damage' })
  }
</script>

<div class="cb">
  {#if hp && hp.max > 0}
    <div class="hprow">
      <span class="lab">Хиты</span>
      <b class="cur">{hp.current}</b><span class="dim">/{hp.max}</span>
      {#if hp.temp}<span class="tmp">+{hp.temp} врем.</span>{/if}
      {#if monster}<span class="dim ac">КЗ {monster.ac}</span>{/if}
    </div>
    <div class="bar"><i style="width:{Math.round((100 * hp.current) / hp.max)}%"></i></div>
    <div class="ctl">
      <button class="b sq" onclick={() => hpChange({ kind: 'damage', value: amount })} title="Урон">−</button>
      <input class="f num" type="number" min="1" max="999" bind:value={amount} aria-label="Сколько" />
      <button class="b sq" onclick={() => hpChange({ kind: 'heal', value: amount })} title="Лечение">+</button>
      <button class="b ghost" onclick={() => hpChange({ kind: 'setTemp', value: amount })} title="Временные хиты">врем.</button>
    </div>
  {:else if isMaster && !token.character}
    <label class="maxrow"><span class="lab">Хиты</span><input class="f num" type="number" min="1" placeholder="макс." onchange={setMax} /></label>
  {:else if token.health}
    <div class="dim">Состояние: {token.health}</div>
  {/if}
  {#if isMaster && hp && !token.character}
    <label class="maxrow small"><span class="dim">максимум</span><input class="f num mini" type="number" min="1" value={hp.max} onchange={setMax} /></label>
  {/if}

  <span class="lab">Состояния</span>
  <div class="conds">
    {#each CONDITIONS as c (c.id)}
      {@const on = token.conditions.includes(c.id)}
      <button class="cond" class:on style="--c:{hex(c.color)}" onclick={() => link.send({ type: 'setCondition', id: token.id, condition: c.id, on: !on })} title={c.name}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={c.path} /></svg>
      </button>
    {/each}
  </div>
  {#if token.conditions.length}
    <div class="names">{token.conditions.map((id) => CONDITIONS.find((c) => c.id === id)?.name).join(', ')}</div>
  {/if}

  {#if isMaster && table.combat && table.combat.sceneId === table.scene?.id}
    <div class="initrow">
      {#if inCombat}
        <span class="lab">Инициатива</span>
        <input class="f num mini" type="number" value={inCombat.initiative} onchange={(e) => link.send({ type: 'setInitiative', token: token.id, value: Number((e.currentTarget as HTMLInputElement).value) || 0 })} />
        <button class="b ghost" onclick={() => link.send({ type: 'leaveCombat', token: token.id })}>Из боя</button>
      {:else}
        <button class="b" onclick={() => link.send({ type: 'joinCombat', token: token.id })}><Icon name="swords" size={14} />В бой</button>
      {/if}
    </div>
  {/if}

  {#if isMaster && monster?.attacks.length}
    <div class="orn"></div>
    <div class="atks">
      {#each monster.attacks as a (a.name)}
        <button class="atk" onclick={() => attack(a)} title="Бросить попадание и урон">
          <span class="an">{a.name}</span>
          <span class="dim small">{a.bonus !== null ? sign(a.bonus) : a.save ?? ''}{a.damage ? ` · ${a.damage}` : ''}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .cb { margin-top: 10px; display: flex; flex-direction: column; gap: 6px; }
  .hprow { display: flex; align-items: baseline; gap: 6px; font-family: var(--serif); }
  .hprow .lab { margin: 0 4px 0 0; }
  .cur { font-size: 20px; font-weight: normal; color: #ffb0a0; }
  .tmp { font-size: 12px; color: #8fb7ef; }
  .ac { margin-left: auto; }
  .bar { height: 6px; border-radius: 3px; background: #2a0f0b; }
  .bar i { display: block; height: 100%; border-radius: 3px; background: linear-gradient(90deg, #8f2a20, #e0604a); }
  .ctl { display: flex; gap: 6px; align-items: center; }
  .ctl .b { height: 28px; }
  .ctl .sq { width: 28px; }
  .num { width: 64px; height: 28px; text-align: center; padding: 0 4px; }
  .mini { width: 60px; height: 24px; font-size: 12px; }
  .maxrow { display: flex; align-items: center; gap: 8px; }
  .lab { margin: 4px 0 0; }
  .conds { display: flex; flex-wrap: wrap; gap: 4px; }
  .cond { width: 26px; height: 26px; border-radius: 50%; border: 1px solid var(--seam2); background: #120d09; display: grid; place-items: center; cursor: pointer; padding: 0; color: var(--dim); }
  .cond svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .cond.on { border-color: var(--c); color: var(--c); box-shadow: 0 0 8px color-mix(in srgb, var(--c) 50%, transparent); }
  .names { font: italic 12.5px var(--serif); color: var(--muted); }
  .initrow { display: flex; align-items: center; gap: 8px; }
  .orn { height: 1px; background: linear-gradient(90deg, transparent, var(--brass-lo), transparent); margin: 4px 0; }
  .atks { display: flex; flex-direction: column; gap: 2px; }
  .atk { display: flex; align-items: baseline; gap: 8px; background: none; border: 0; padding: 3px 0; cursor: pointer; text-align: left; color: var(--text); }
  .an { font: 14px var(--serif); color: var(--brass-hi); border-bottom: 1px dotted var(--brass); }
  .atk:hover .an { color: #fff3c8; }
</style>
