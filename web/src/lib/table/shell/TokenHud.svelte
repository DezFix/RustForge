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
  import { TOKEN_STATES, hex } from '../conditions'
  import type { TableUi } from '../ui.svelte'
  import { summonOf } from '../../economy/data'
  import { confirmAction } from '../../ui/ask.svelte'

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
    onForms,
    onPossess,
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
    /** Окно форм героя (мастер). */
    onForms?: (hero: string) => void
    /** Вселиться в героя игрока или вернуть его (мастер). */
    onPossess?: (hero: string, on: boolean) => void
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
  let heightOpen = $state(false)
  const feet = $derived(token.elevation ?? 0)
  /** Высоту считает сервер: игроку нужна скорость полёта, в бою — движение. */
  function setHeight(value: number, flying = value > 0 && (token.flying || !isMaster || feet === 0)) {
    const next = Math.max(0, Math.min(1000, Math.round(value) || 0))
    if (next !== feet || flying !== !!token.flying) link.send({ type: 'setElevation', id: token.id, feet: next, flying })
  }
  /** Формы героя D&D: список видят владелец и мастер. */
  const sheet = $derived(table.gameSystem?.id === 'dnd5e' ? table.character(token.character)?.sheet : undefined)
  let formsOpen = $state(false)
  /** Вселиться можно в готового героя, у которого есть игрок. */
  const possessable = $derived(isMaster && hero?.owner && !hero.draft && hero.approved ? table.character(hero.id) : undefined)
  /** Призванное существо: кто, чем и до какого срока. */
  const summon = $derived(table.gameSystem?.id === 'dnd5e' ? summonOf(token) : undefined)
  function changeForm(form: string | null) {
    formsOpen = false
    if (!hero || (sheet?.form ?? '') === (form ?? '')) return
    link.send({ type: 'changeForm', hero: hero.id, ...(form ? { form } : {}) })
  }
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

  /** Вывод из боя — с подтверждением; при возврате инициатива прежняя. */
  async function toggleCombat() {
    if (inCombat && !(await confirmAction(`Убрать «${token.name}» из инициативы? Если вернуть его в этот же бой, прежняя инициатива сохранится.`, 'Убрать'))) return
    link.send({ type: inCombat ? 'leaveCombat' : 'joinCombat', token: token.id })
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
  {#if (summon || second) && (isMaster || mine)}
    <div class="bar bot">
      {#if second}<span class="hp ro" title={label(second.id)}>{label(second.id)}: {second.current} / {second.max}</span>{/if}
      {#if summon}<span class="hp ro sum" title="Призванное существо">Призвал {summon.heroName} · {summon.spellName} · {summon.term}</span>{/if}
    </div>
  {/if}
  <div class="colL">
    {#if isMaster && actions}
      <button class="hb" class:on={token.hidden} data-tip={token.hidden ? 'Показать игрокам' : 'Скрыть от игроков'} aria-label={token.hidden ? 'Показать игрокам' : 'Скрыть от игроков'}
        onclick={() => actions.updateToken(token, { hidden: !token.hidden })}><Icon name={token.hidden ? 'eyeoff' : 'eye'} /></button>
    {/if}
    {#if token.effects?.some(e => e.condition === 'mage-hand') && table.canMove(token)}
      <button class="hb" data-tip="Управлять рукой" aria-label="Управлять рукой" onclick={() => table.guideHand(token)}><Icon name="hand" /></button>
    {/if}
    <button class="hb" class:on={targeted} data-tip={targeted ? 'Снять цель' : 'Выбрать целью'} aria-label={targeted ? 'Снять цель' : 'Выбрать целью'} onclick={() => ui.toggleTarget(token.id)}><Icon name="target" /></button>
    {#if hero && (isMaster || mine || hero.owner === table.me?.id)}
      <button class="hb" data-tip="Открыть лист" aria-label="Открыть лист" onclick={() => onSheet(hero.id)}><Icon name="user" /></button>
    {/if}
    {#if possessable && onPossess}
      {@const inside = possessable.masterControlled}
      <button class="hb" class:on={inside} data-tip={inside ? 'Выйти и вернуть игроку' : 'Вселиться'} aria-label={inside ? 'Выйти и вернуть игроку' : 'Вселиться'}
        onclick={() => onPossess(possessable.id, !inside)}><Icon name="mask" /></button>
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
            {#each TOKEN_STATES as c (c.id)}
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
      <button class="hb" class:on={inCombat} data-tip={inCombat ? 'Убрать из инициативы' : 'Добавить в инициативу'} aria-label={inCombat ? 'Убрать из инициативы' : 'Добавить в инициативу'}
        onclick={toggleCombat}><Icon name="hourglass" /></button>
    {/if}
    {#if isMaster || mine}
      <div class="wrap">
        <button class="hb" class:on={heightOpen || feet > 0} data-tip="Высота" aria-label="Высота" aria-expanded={heightOpen} onclick={() => (heightOpen = !heightOpen)}><Icon name="height" /></button>
        {#if heightOpen}
          <div class="height" role="group" aria-label="Высота токена">
            <div>
              <button class="b sm" disabled={feet === 0} onclick={() => setHeight(feet - 5)} aria-label="Ниже на 5 футов">−5</button>
              <input class="f" type="number" min="0" max="1000" step="5" value={feet} aria-label="Высота, футы" onchange={(e) => setHeight(Number((e.currentTarget as HTMLInputElement).value))} />
              <span>фт</span>
              <button class="b sm" onclick={() => setHeight(feet + 5)} aria-label="Выше на 5 футов">+5</button>
            </div>
            <div>
              <button class="b sm" disabled={feet === 0} onclick={() => setHeight(0)}>На землю</button>
              {#if isMaster}
                <button class="b sm" class:on={token.flying} disabled={feet === 0} aria-pressed={!!token.flying} title="Летит сам; выключено — стоит на крыше или балконе" onclick={() => setHeight(feet, !token.flying)}>Летит</button>
              {/if}
            </div>
          </div>
        {/if}
      </div>
    {/if}
    {#if summon && (isMaster || mine)}
      <button class="hb" data-tip="Отпустить существо" aria-label="Отпустить существо"
        onclick={() => link.send({ type: 'dismiss', token: token.id })}><Icon name="close" /></button>
    {/if}
    {#if isMaster || mine}
      <button class="hb" data-tip="Действия: атака, заклинание, предмет" aria-label="Действия" onclick={() => onActions(token)}><Icon name="bolt" /></button>
    {/if}
    {#if hero && sheet && (isMaster || mine) && (isMaster || sheet.forms.length > 0)}
      <div class="wrap">
        <button class="hb" class:on={formsOpen || !!sheet.form} data-tip="Сменить форму" aria-label="Сменить форму" aria-expanded={formsOpen}
          onclick={() => (formsOpen = !formsOpen)}><Icon name="paw" /></button>
        {#if formsOpen}
          <div class="menu" role="menu" aria-label="Формы героя">
            <button role="menuitemradio" aria-checked={!sheet.form} class:on={!sheet.form} onclick={() => changeForm(null)}>Свой облик</button>
            {#each sheet.forms as f (f.id)}
              <button role="menuitemradio" aria-checked={sheet.form === f.id} class:on={sheet.form === f.id} onclick={() => changeForm(f.id)}>{f.name}</button>
            {/each}
            {#if isMaster && onForms}
              <button class="edit" onclick={() => { formsOpen = false; onForms(hero.id) }}>Назначить формы…</button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
    {#if isMaster}
      <button class="hb" data-tip="Запросить проверку или спасбросок" aria-label="Запросить бросок" onclick={() => onRequest(hero?.id ?? null)}><Icon name="shield" /></button>
    {/if}
  </div>
</div>

<style>
  .hud { position: fixed; z-index: 15; pointer-events: none; }
  .colL, .colR { position: absolute; top: 50%; transform: translateY(-50%); display: flex; flex-direction: column; gap: 3px; pointer-events: auto; }
  .hb :global(svg) { width: 16px; height: 16px; }
  /* Колонки лежат на краю самого токена и почти не заходят на соседние клетки:
     соседнего врага можно выбрать целью. */
  .colL { right: calc(100% - 16px); }
  .colR { left: calc(100% - 16px); }
  /* У края экрана колонки уходят на другую сторону токена. */
  .flipL .colL { right: auto; left: calc(100% + 22px); }
  .flipR .colR { left: auto; right: calc(100% + 22px); }
  .flipR .colL { right: calc(100% - 16px); }
  .bar { position: absolute; left: 50%; transform: translateX(-50%); pointer-events: auto; display: flex; flex-direction: column; align-items: center; gap: 2px; }
  .bar.top { bottom: calc(100% - 8px); }
  /* Ниже боковых колонок кнопок (до четырёх по 36 px) и имени токена на карте. */
  .bar.bot { top: max(calc(100% + 16px), calc(50% + 70px)); gap: 4px; z-index: 1; }
  .hp.sum { font-weight: 500; font-size: 13px; background: #000e; border-color: #80603c; }
  .hp { width: 76px; text-align: center; background: #000c; border: 1px solid var(--line); border-radius: 4px; color: #fff; font: 600 13px var(--sans); padding: 1px 3px; }
  .hp.ro { display: block; width: auto; min-width: 70px; white-space: nowrap; padding: 3px 8px; }
  .meter { display: block; width: 84px; height: 4px; background: #2a0f0b; border-radius: 2px; }
  .meter i { display: block; height: 100%; background: #c9473b; border-radius: 2px; }
  .hb { width: 28px; height: 28px; display: grid; place-items: center; background: #000c; border: 1px solid var(--line); border-radius: 6px; color: var(--dim); position: relative; cursor: pointer; padding: 0; }
  .hb:hover, .hb.on { color: #fff; border-color: var(--accent); }
  .hb[data-tip]:hover::after { content: attr(data-tip); position: absolute; bottom: calc(100% + 4px); left: 50%; transform: translateX(-50%); white-space: nowrap; background: #000e; border: 1px solid var(--line); padding: 2px 7px; border-radius: 4px; color: var(--text); font-size: 12px; z-index: 3; }
  .wrap { position: relative; }
  .palette { position: absolute; left: calc(100% + 6px); top: 0; display: grid; grid-template-columns: repeat(4, 30px); gap: 3px; padding: 4px; background: #000d; border: 1px solid var(--line); border-radius: 6px; }
  .palette button { width: 30px; height: 30px; display: grid; place-items: center; background: none; border: 1px solid transparent; border-radius: 4px; color: var(--dim); cursor: pointer; padding: 0; }
  .palette button.on { color: var(--c); border-color: var(--c); }
  .palette svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
  .menu { position: absolute; left: calc(100% + 6px); top: 0; min-width: 170px; display: flex; flex-direction: column; padding: 4px; background: #000d; border: 1px solid var(--line); border-radius: 6px; }
  .height { position: absolute; left: calc(100% + 6px); top: 0; display: grid; gap: 6px; padding: 8px; background: #000d; border: 1px solid var(--line); border-radius: 6px; z-index: 2; }
  .height div { display: flex; align-items: center; gap: 6px; white-space: nowrap; }
  .height .f { width: 62px; text-align: center; padding: 0 4px; }
  .flipR .menu, .flipR .height, .flipR .palette { left: auto; right: calc(100% + 6px); }
  .menu button { background: none; border: 1px solid transparent; border-radius: 4px; color: var(--text); text-align: left; padding: 5px 8px; cursor: pointer; white-space: nowrap; font: 14px var(--sans); }
  .menu button:hover { border-color: var(--line); }
  .menu button.on { color: var(--accent); border-color: var(--accent); }
  .menu .edit { color: var(--dim); border-top: 1px solid var(--line); border-radius: 0; margin-top: 3px; }
  @media (pointer: coarse) { .hb { width: 44px; height: 44px; } }
</style>
