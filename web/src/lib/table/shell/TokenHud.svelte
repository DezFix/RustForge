<!-- HUD токена: появляется вокруг токена по щелчку. Сверху и снизу — полосы
     ресурсов, которые выбрал мастер (хиты мастер правит: «−7», «+5» или новое
     значение; игроки хиты и состояния не меняют), слева — скрыть, цель, лист, настройки,
     справа — состояния, «в бою», «Действия», запрос броска. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { Token } from '../../protocol/Token'
  import type { ScreenRect } from '../Board.svelte'
  import type { TableLink, TableState } from '../state.svelte'
  import type { MasterActions } from '../actions'
  import { CONDITIONS, hex } from '../conditions'
  import type { TableUi } from '../ui.svelte'

  let {
    token,
    rect,
    table,
    link,
    ui,
    actions,
    onSheet,
    onSettings,
    onActions,
    onRequest,
  }: {
    token: Token
    rect: ScreenRect
    table: TableState
    link: TableLink
    ui: TableUi
    /** Только у мастера. */
    actions?: MasterActions
    onSheet: (hero: string) => void
    onSettings: (token: Token) => void
    onActions: (token: Token) => void
    onRequest: (hero: string | null) => void
  } = $props()

  const isMaster = $derived(!!actions && (table.me?.isMaster ?? false))
  const mine = $derived(table.canMove(token))
  const hero = $derived(table.hero(token.character))
  /** Значение полосы `i`, если ресурс есть и виден. */
  const barOf = (i: number) => { const id = token.bars[i]; const v = id ? token.resources[id] : undefined; return v && v.max > 0 ? { id, ...v } : null }
  const hp = $derived(barOf(0))
  const second = $derived(barOf(1))
  /** Хиты правятся намерением `changeHp`; другие ресурсы меняют только действия системы. */
  const editable = $derived(isMaster && hp?.id === 'hp')
  const label = (id: string) => table.gameSystem?.resources.find((r) => r.id === id)?.label ?? id
  const inCombat = $derived(!!table.combat?.order.some((x) => x.token === token.id))
  const fight = $derived(!!table.combat && table.combat.sceneId === table.scene?.id)
  const targeted = $derived(ui.targets.includes(token.id))
  let palette = $state(false)
  let hpText = $state('')
  $effect(() => {
    hpText = hp ? `${hp.current} / ${hp.max}` : ''
  })

  /** «−7» — урон, «+5» — лечение, «20» — новое значение. */
  function commitHp() {
    if (!hp) return
    const v = hpText.replace(/\s/g, '').replace('−', '-').split('/')[0]
    const n = Number(v)
    hpText = `${hp.current} / ${hp.max}`
    if (!v || !Number.isFinite(n)) return
    const send = (kind: 'damage' | 'heal', value: number) => value > 0 && link.send({ type: 'changeHp', id: token.id, change: { kind, value } })
    if (v.startsWith('-')) send('damage', Math.abs(n))
    else if (v.startsWith('+')) send('heal', n)
    else if (n < hp.current) send('damage', hp.current - n)
    else send('heal', n - hp.current)
  }

  let innerWidth = $state(window.innerWidth)
  const pct = $derived(hp && hp.max > 0 ? Math.round((100 * hp.current) / hp.max) : 0)
</script>

<svelte:window bind:innerWidth />

<div class="hud" class:flipL={rect.x < 56} class:flipR={rect.x + rect.w + 56 > innerWidth - 320} style:left="{rect.x}px" style:top="{rect.y}px" style:width="{rect.w}px" style:height="{rect.h}px">
  {#if hp && hp.max > 0 && (isMaster || mine)}
    <div class="bar top">
      {#if editable}
        <input class="hp" bind:value={hpText} aria-label="Хиты: введите −7, +5 или новое значение" title="Хиты: −7 — урон, +5 — лечение, число — новое значение"
          onfocus={(e) => (e.currentTarget as HTMLInputElement).select()}
          onkeydown={(e) => { if (e.key === 'Enter') { commitHp(); (e.currentTarget as HTMLInputElement).blur() } else if (e.key === 'Escape') (e.currentTarget as HTMLInputElement).blur() }}
          onblur={commitHp} />
      {:else}
        <span class="hp ro" title={label(hp.id)}>{hp.current} / {hp.max}{hp.temp ? ` +${hp.temp}` : ''}</span>
      {/if}
      <i class="meter"><i style:width="{pct}%"></i></i>
    </div>
  {:else if token.health && !mine}
    <div class="bar top"><span class="hp ro">{token.health}</span></div>
  {/if}
  {#if second && (isMaster || mine)}
    <div class="bar bot"><span class="hp ro" title={label(second.id)}>{label(second.id)}: {second.current} / {second.max}</span></div>
  {/if}
  <div class="colL">
    {#if isMaster && actions}
      <button class="hb" class:on={token.hidden} data-tip={token.hidden ? 'Показать игрокам' : 'Скрыть от игроков'} aria-label={token.hidden ? 'Показать игрокам' : 'Скрыть от игроков'}
        onclick={() => actions.updateToken(token, { hidden: !token.hidden })}><Icon name={token.hidden ? 'eyeoff' : 'eye'} /></button>
    {/if}
    <button class="hb" class:on={targeted} data-tip={targeted ? 'Снять цель' : 'Выбрать целью'} aria-label={targeted ? 'Снять цель' : 'Выбрать целью'} onclick={() => ui.toggleTarget(token.id)}><Icon name="target" /></button>
    {#if hero && (isMaster || mine || hero.owner === table.me?.id)}
      <button class="hb" data-tip="Открыть лист" aria-label="Открыть лист" onclick={() => onSheet(hero.id)}><Icon name="user" /></button>
    {/if}
    {#if isMaster || (mine && !token.character)}
      <button class="hb" data-tip="Настройки токена" aria-label="Настройки токена" onclick={() => onSettings(token)}><Icon name="gear" /></button>
    {/if}
  </div>
  <div class="colR">
    {#if isMaster}
      <div class="wrap">
        <button class="hb" class:on={palette || token.conditions.length > 0} data-tip="Состояния" aria-label="Состояния" aria-expanded={palette} onclick={() => (palette = !palette)}><Icon name="sparkle" /></button>
        {#if palette}
          <div class="palette" role="group" aria-label="Состояния">
            {#each CONDITIONS as c (c.id)}
              {@const on = token.conditions.includes(c.id)}
              <button class:on style="--c:{hex(c.color)}" title={c.name} aria-label={c.name} aria-pressed={on}
                onclick={() => link.send({ type: 'setCondition', id: token.id, condition: c.id, on: !on })}>
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d={c.path} /></svg>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
    {#if isMaster && fight}
      <button class="hb" class:on={inCombat} data-tip={inCombat ? 'Вывести из боя' : 'В бой'} aria-label={inCombat ? 'Вывести из боя' : 'В бой'}
        onclick={() => link.send({ type: inCombat ? 'leaveCombat' : 'joinCombat', token: token.id })}><Icon name="swords" /></button>
    {/if}
    {#if isMaster || mine}
      <button class="hb" data-tip="Действия: атака, заклинание, предмет" aria-label="Действия" onclick={() => onActions(token)}><Icon name="bolt" /></button>
    {/if}
    {#if isMaster}
      <button class="hb" data-tip="Запросить проверку или спасбросок" aria-label="Запросить бросок" onclick={() => onRequest(hero?.id ?? null)}><Icon name="shield" /></button>
    {/if}
  </div>
</div>

<style>
  .hud { position: fixed; z-index: 15; pointer-events: none; }
  .colL, .colR { position: absolute; top: 50%; transform: translateY(-50%); display: flex; flex-direction: column; gap: 4px; pointer-events: auto; }
  .colL { right: calc(100% + 10px); }
  .colR { left: calc(100% + 10px); }
  /* У края экрана колонки уходят на другую сторону токена. */
  .flipL .colL { right: auto; left: calc(100% + 56px); }
  .flipR .colR { left: auto; right: calc(100% + 10px); }
  .flipR .colL { right: calc(100% + 56px); }
  .bar { position: absolute; left: 50%; transform: translateX(-50%); pointer-events: auto; display: flex; flex-direction: column; align-items: center; gap: 2px; }
  .bar.top { bottom: calc(100% + 6px); }
  .bar.bot { top: calc(100% + 6px); }
  .hp { width: 84px; text-align: center; background: #000c; border: 1px solid var(--line); border-radius: 4px; color: #fff; font: 600 14px var(--sans); padding: 3px; }
  .hp.ro { display: block; width: auto; min-width: 70px; white-space: nowrap; padding: 3px 8px; }
  .meter { display: block; width: 84px; height: 4px; background: #2a0f0b; border-radius: 2px; }
  .meter i { display: block; height: 100%; background: #c9473b; border-radius: 2px; }
  .hb { width: 36px; height: 36px; display: grid; place-items: center; background: #000c; border: 1px solid var(--line); border-radius: 6px; color: var(--dim); position: relative; cursor: pointer; padding: 0; }
  .hb:hover, .hb.on { color: #fff; border-color: var(--accent); }
  .hb[data-tip]:hover::after { content: attr(data-tip); position: absolute; bottom: calc(100% + 4px); left: 50%; transform: translateX(-50%); white-space: nowrap; background: #000e; border: 1px solid var(--line); padding: 2px 7px; border-radius: 4px; color: var(--text); font-size: 12px; z-index: 3; }
  .wrap { position: relative; }
  .palette { position: absolute; left: calc(100% + 6px); top: 0; display: grid; grid-template-columns: repeat(4, 30px); gap: 3px; padding: 4px; background: #000d; border: 1px solid var(--line); border-radius: 6px; }
  .palette button { width: 30px; height: 30px; display: grid; place-items: center; background: none; border: 1px solid transparent; border-radius: 4px; color: var(--dim); cursor: pointer; padding: 0; }
  .palette button.on { color: var(--c); border-color: var(--c); }
  .palette svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
  @media (pointer: coarse) { .hb { width: 44px; height: 44px; } }
</style>
