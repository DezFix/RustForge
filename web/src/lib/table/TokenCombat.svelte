<!-- Боевая часть карточки токена: хиты (быстрое изменение, временные), состояния
     (меняет только мастер, игрок их видит),
     инициатива и — у монстра — атаки одной кнопкой (попадание и урон). -->
<script lang="ts">
  import { summonOf } from '../economy/data'
  import { CREATURE_TYPES } from '../hero/creature'
  import Icon from '../ui/Icon.svelte'
  import type { HpChange } from '../protocol/HpChange'
  import type { Token } from '../protocol/Token'
  import type { MonsterAttack } from '../protocol/MonsterAttack'
  import type { AttackChoice } from '../protocol/dnd5e/AttackChoice'
  import type { TableLink, TableState } from './state.svelte'
  import { TOKEN_STATES, hex } from './conditions'
  import { timedEffects, effectName, remainingTime, shownEffects } from './battle'
  import type { NpcSheet } from '../protocol/dnd5e/NpcSheet'

  let { token, table, link, isMaster }: { token: Token; table: TableState; link: TableLink; isMaster: boolean } = $props()

  let amount = $state(5)
  let rounds = $state(1)
  let condition = $state('shield')
  const hp = $derived(token.resources.hp)
  const inCombat = $derived(table.combat?.order.find((x) => x.token === token.id))
  const beast = $derived(token.effects?.find(e => e.condition.startsWith('polymorph:'))?.condition.slice(10))
  const stat = $derived(beast || token.stat)
  const monster = $derived(stat ? table.wikiCache[`monster/${stat}`]?.use.token : undefined)
  const defense = $derived(table.defense[token.id])
  /** Атаки НПЦ мастера — из его заготовки (игрокам заготовки не приходят). */
  const npcSpells = $derived(beast ? [] : [...new Set([...((table.templates.find((x) => x.id === token.template)?.npc?.data as Partial<NpcSheet> | undefined)?.spells ?? []), ...(defense?.spells ?? [])])])
  const spellTitle = (id: string) => table.wikiCatalog?.find((a) => a.id === `spell/${id}` || a.id === id)?.title ?? id
  const npcAttacks = $derived(beast ? [] : ((table.templates.find((x) => x.id === token.template)?.npc?.data as Partial<NpcSheet> | undefined)?.attacks ?? []))
  const hero = $derived(table.character(token.character))
  // КЗ и скорость считает сервер: спрашиваем при каждом изменении токена.
  $effect(() => {
    void [token.conditions.join(), (token.effects ?? []).map((e) => e.condition).join(), hero?.derived.ac]
    // Игроку сервер скажет КЗ только своих токенов и героев.
    if (isMaster || table.canMove(token) || token.character) link.send({ type: 'tokenDefense', token: token.id })
  })

  function pick(attack: AttackChoice) {
    table.areaTemplate = null
    table.placedArea = null
    table.attackPick = { source: token.id, attack }
  }

  function timedEffect(id: string, count: number) {
    link.send({ type: 'battle', action: { kind: 'effect', token: token.id, condition: id, rounds: count } })
  }

  // Атаки монстра — из его статьи в вики.
  $effect(() => {
    if (stat && !table.wikiCache[`monster/${stat}`]) link.send({ type: 'wikiOpen', id: `monster/${stat}` })
  })

  const hpChange = (change: HpChange) => link.send({ type: 'changeHp', id: token.id, change })
  const setMax = (e: Event) => {
    const v = Math.max(1, Math.min(9999, Number((e.currentTarget as HTMLInputElement).value) || 0))
    hpChange({ kind: 'setMax', value: v })
  }
  const sign = (n: number) => (n >= 0 ? `+${n}` : `${n}`)

  /** Стандартные действия 2024 — у любого существа в бою. */
  const STANDARD: { id: string; name: string; tip: string }[] = [
    { id: 'dodge', name: 'Уклонение', tip: 'атаки по нему с помехой до его следующего хода' },
    { id: 'help', name: 'Помощь', tip: 'союзник получает преимущество' },
    { id: 'hide', name: 'Засада', tip: 'Ловкость (Скрытность) СЛ 15' },
    { id: 'ready', name: 'Подготовка', tip: 'отложить действие до условия' },
    { id: 'search', name: 'Поиск', tip: 'Мудрость (Внимательность)' },
    { id: 'study', name: 'Изучение', tip: 'Интеллект (Анализ)' },
    { id: 'influence', name: 'Влияние', tip: 'Харизма (Убеждение)' },
    { id: 'utilize', name: 'Использование', tip: 'предмет или механизм' },
  ]
  const battle = (action: Record<string, unknown>) => link.send({ type: 'battle', action: action as never })
  const bonusFeatures = $derived((monster?.features ?? []).filter((f) => f.cost === 'bonus'))
  const reactions = $derived((monster?.features ?? []).filter((f) => f.cost === 'reaction'))
  /** Существо в бою, но сейчас не его ход: мастер действует «вне хода». */
  const offTurn = $derived(!!inCombat && table.combat?.turn !== token.id)

  function attack(a: MonsterAttack) {
    if (a.auto && a.area) {
      table.attackPick = null
      table.placedArea = null
      table.areaTemplate = { area: a.area, label: a.name, ability: { source: token.id, name: a.name } }
      return
    }
    if (a.auto || (a.bonus !== null && a.damage)) {
      pick({ kind: 'monster', id: a.name })
      return
    }
    const aud = token.hidden ? ({ kind: 'master' } as const) : ({ kind: 'public' } as const)
    if (a.bonus !== null) link.send({ type: 'roll', formula: `1d20${a.bonus >= 0 ? '+' : ''}${a.bonus}`, label: `${token.name}: ${a.name} — атака`, audience: aud })
    if (a.damage) link.send({ type: 'roll', formula: a.damage, label: `${token.name}: ${a.name} — урон${a.save ? `, спасбросок ${a.save}` : ''}`, audience: aud, effect: 'damage' })
  }
</script>

<div class="cb">
  {#if stat && monster}
    <button class="b ghost" onclick={() => (table.wikiTarget = `monster/${stat}`)}><Icon name="book" size={14} />Статья в бестиарии</button>
  {/if}
  {#if hp && hp.max > 0}
    <div class="hprow">
      <span class="lab">Хиты</span>
      <b class="cur">{hp.current}</b><span class="dim">/{hp.max}</span>
      {#if hp.temp}<span class="tmp">+{hp.temp} врем.</span>{/if}
      {#if defense}<span class="dim ac" title={defense.acNote}>КЗ {defense.ac}</span>{/if}
    </div>
    <div class="bar"><i style="width:{Math.round((100 * hp.current) / hp.max)}%"></i></div>
    {#if isMaster}<div class="ctl">
      <button class="b sq" onclick={() => hpChange({ kind: 'damage', value: amount })} title="Урон">−</button>
      <input class="f num" type="number" min="1" max="999" bind:value={amount} aria-label="Сколько" />
      <button class="b sq" onclick={() => hpChange({ kind: 'heal', value: amount })} title="Лечение">+</button>
      <button class="b ghost" onclick={() => hpChange({ kind: 'setTemp', value: amount })} title="Временные хиты">врем.</button>
    </div>{/if}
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
    {#each TOKEN_STATES as c (c.id)}
      {@const on = token.conditions.includes(c.id)}
      <button class="cond" class:on style="--c:{hex(c.color)}" disabled={!isMaster} onclick={() => link.send({ type: 'setCondition', id: token.id, condition: c.id, on: !on })} title={c.name}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={c.path} /></svg>
      </button>
    {/each}
  </div>
  {#if token.conditions.length}
    <div class="names">{token.conditions.map((id) => effectName(id)).join(', ')}</div>
  {/if}
  {#if shownEffects(token).length || token.concentration}
    <div class="atks">
      {#each shownEffects(token) as effect (`${effect.condition}:${effect.source ?? ''}`)}
        <span class="names">{effectName(effect.condition)} · {effect.condition.startsWith('image:') && effect.untilRound === 4294967295 ? 'до рассеяния' : remainingTime(effect.untilRound, table.combat?.round)} {effect.source ? table.tokens.find(t => t.id === effect.source)?.name ?? '' : ''}
          {#if effect.condition === 'mage-hand' && table.canMove(token) && token.character}
            <button class="b ghost" onclick={() => table.guideHand(token)}>Управлять рукой</button>
          {/if}
          {#if isMaster && !effect.condition.startsWith('image:') && !effect.condition.startsWith('polymorph:')}<button class="b ghost" onclick={() => timedEffect(effect.condition, 0)}>Снять</button>{/if}
        </span>
      {/each}
      {#if token.concentration}
        <span class="names">◉ {token.concentration.spell} · {remainingTime(token.concentration.untilRound, table.combat?.round)}</span>
        <button class="b ghost" onclick={() => link.send({ type: 'battle', action: { kind: 'endConcentration', token: token.id } })}>Завершить концентрацию</button>
      {/if}
    </div>
  {/if}
  {#if defense && hp && hp.max > 0}
    <span class="names">КЗ {defense.ac}: {defense.acNote}</span>
  {/if}
  {#if defense?.creature}
    <span class="names" title="Видит только мастер">Тип: {CREATURE_TYPES[defense.creature].toLowerCase()}</span>
  {/if}
  {#if defense?.speedNote}
    <span class="names">Скорость {defense.speed} фт · {defense.speedNote}</span>
  {/if}
  {#if isMaster && table.inCombat}
    <form class="initrow effects" onsubmit={(e) => { e.preventDefault(); if (rounds > 0) timedEffect(condition, rounds) }}>
      <select class="f" aria-label="Эффект" bind:value={condition}>
        {#each timedEffects as id (id)}<option value={id}>{effectName(id)}</option>{/each}
      </select>
      <input class="f num mini" type="number" min="1" max="600" required bind:value={rounds} aria-label="Раунды" />
      <button class="b ghost" type="submit">Наложить</button>
    </form>
  {/if}

  {#if isMaster && table.combat && table.combat.sceneId === table.scene?.id}
    <div class="initrow">
      {#if inCombat}
        <span class="lab">Инициатива</span>
        <input class="f num mini" type="number" value={inCombat.initiative} onchange={(e) => link.send({ type: 'setInitiative', token: token.id, value: Number((e.currentTarget as HTMLInputElement).value) || 0 })} />
        <button class="b ghost" onclick={() => link.send({ type: 'leaveCombat', token: token.id })}>Убрать из инициативы</button>
      {:else}
        <button class="b" onclick={() => link.send({ type: 'joinCombat', token: token.id })}><Icon name="hourglass" size={14} />Добавить в инициативу</button>
      {/if}
    </div>
  {/if}

  {#if summonOf(token)?.spell !== 'find-familiar' && (isMaster || ((beast || summonOf(token)) && table.canMove(token))) && (npcAttacks.length || monster?.attacks.length)}
    <div class="orn"></div>
    <h5 class="sec">Действие {#if offTurn}<span class="off" title="Сейчас не ход этого существа: в хронике будет пометка «вне хода»">вне хода</span>{/if}</h5>
    <div class="atks">
      {#each npcAttacks as a (a.name)}
        <button class="atk" onclick={() => pick({ kind: 'monster', id: a.name })} title="Выбрать цель">
          <span class="an">{a.name}</span>
          <span class="dim small">{sign(a.bonus)} · {a.damage}{a.kind ? ` ${a.kind}` : ''}</span>
        </button>
      {/each}
      {#each (monster?.attacks ?? []).filter((m) => !npcAttacks.some((n) => n.name === m.name)) as a (a.name)}
        <button class="atk" onclick={() => attack(a)} title={a.auto && a.area ? 'Поставить область' : a.auto || (a.bonus !== null && a.damage) ? 'Выбрать цель' : 'Бросить попадание и урон'}>
          <span class="an">{a.name}</span>
          <span class="dim small">{a.bonus !== null ? sign(a.bonus) : a.save ?? ''}{a.damage ? ` · ${a.damage}` : ''}</span>
        </button>
      {/each}
    </div>
  {/if}
  {#if !token.character && (isMaster || table.canMove(token)) && inCombat}
    <div class="std">
      <button class="b sm" title="Действие: дополнительное движение" onclick={() => battle({ kind: 'dash', token: token.id })}>Рывок</button>
      <button class="b sm" title="Действие: до конца хода уход не вызывает атак по возможности" onclick={() => battle({ kind: 'disengage', token: token.id })}>Отход</button>
      {#each STANDARD as s (s.id)}
        <button class="b sm" title={s.tip} onclick={() => battle({ kind: 'standard', token: token.id, what: s.id })}>{s.name}</button>
      {/each}
    </div>
    {#if bonusFeatures.length}
      <h5 class="sec">Бонусное действие</h5>
      {#each bonusFeatures as f (f.name)}
        <div class="feat">
          <span class="an" title={f.text}>{f.name}</span>
          {#if /Отход/.test(f.text)}<button class="b sm" onclick={() => battle({ kind: 'disengage', token: token.id })}>Отход</button>{/if}
          {#if /Рывок/.test(f.text)}<button class="b sm" onclick={() => battle({ kind: 'dash', token: token.id })}>Рывок</button>{/if}
          {#if /Скрыт|Засад/.test(f.text)}<button class="b sm" onclick={() => battle({ kind: 'standard', token: token.id, what: 'hide' })}>Скрыться</button>{/if}
          <small class="dim">{f.text}</small>
        </div>
      {/each}
    {/if}
    {#if reactions.length}
      <h5 class="sec">Реакция</h5>
      {#each reactions as f (f.name)}
        <div class="feat"><span class="an" title={f.text}>{f.name}</span><small class="dim">{f.text}</small></div>
      {/each}
    {/if}
  {/if}
  {#if isMaster && npcSpells.length}
    <div class="orn"></div>
    <div class="atks">
      {#each npcSpells as id (id)}
        <div class="spell"><button class="atk" onclick={() => (table.wikiTarget = id.includes('/') ? id : `spell/${id}`)} title="Открыть заклинание">
          <span class="an">{spellTitle(id)}</span>
          <span class="dim small">заклинание</span>
        </button>
        {#if table.inCombat && !id.includes('/')}
          <button class="b ghost" title="Объявить сотворение: герои рядом смогут ответить «Контрзаклинанием»" onclick={() => link.send({ type: 'battle', action: { kind: 'declare', source: token.id, spell: id } })}>Сотворить</button>
        {/if}</div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .cb { margin-top: 10px; display: flex; flex-direction: column; gap: 6px; }
  .hprow { display: flex; align-items: baseline; gap: 6px; }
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
  .cond { width: 26px; height: 26px; border-radius: 50%; border: 1px solid var(--seam2); background: #0006; display: grid; place-items: center; cursor: pointer; padding: 0; color: var(--dim); }
  .cond svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .cond.on { border-color: var(--c); color: var(--c); box-shadow: 0 0 8px color-mix(in srgb, var(--c) 50%, transparent); }
  .names { font: 12.5px var(--sans); color: var(--muted); }
  .initrow { display: flex; align-items: center; gap: 8px; }
  .effects select { flex: 1; min-width: 0; }
  .orn { height: 1px; background: var(--line); margin: 4px 0; }
  .atks { display: flex; flex-direction: column; gap: 2px; }
  .atk { display: flex; align-items: baseline; gap: 8px; background: none; border: 0; padding: 3px 0; cursor: pointer; text-align: left; color: var(--text); }
  .an { font: 13px var(--sans); color: var(--brass-hi); border-bottom: 1px dotted var(--brass); }
  .spell { display: flex; align-items: center; gap: 8px; }
  .spell .atk { flex: 1; min-width: 0; }
  .atk:hover .an { color: #fff3c8; }
  .sec { margin: 6px 0 0; font: 600 11.5px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; display: flex; gap: 6px; align-items: center; }
  .off { font-size: 10.5px; color: #e7b36a; border: 1px solid #e7b36a66; border-radius: 3px; padding: 0 5px; text-transform: none; letter-spacing: 0; }
  .std { display: flex; flex-wrap: wrap; gap: 3px; }
  .feat { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px; }
  .feat small { flex-basis: 100%; font-size: 11.5px; }
</style>
