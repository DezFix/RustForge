<!-- Боевая часть карточки токена: хиты (быстрое изменение, временные), состояния
     (меняет только мастер, игрок их видит),
     инициатива и — у монстра — атаки одной кнопкой (попадание и урон). -->
<script lang="ts">
  import { summonOf } from '../economy/data'
  import { CREATURE_TYPES } from '../hero/creature'
  import { srd } from '../hero/srd'
  import Icon from '../ui/Icon.svelte'
  import type { HpChange } from '../protocol/HpChange'
  import type { Token } from '../protocol/Token'
  import type { MonsterAttack } from '../protocol/MonsterAttack'
  import type { AbilityUses } from '../protocol/dnd5e/AbilityUses'
  import type { AttackChoice } from '../protocol/dnd5e/AttackChoice'
  import type { TableLink, TableState } from './state.svelte'
  import Exhaustion from './Exhaustion.svelte'
  import LegendaryActs from './LegendaryActs.svelte'
  import Pips from './Pips.svelte'
  import StateButtons from './StateButtons.svelte'
  import { grappledBy, heldBy, hiding, readyOf, spentMark, stealthOf } from './combat'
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
  /** Легендарные действия: доступны не всегда, причина зависит от хода. */
  const legend = $derived(defense?.legendary)
  const legendTurn = $derived(defense?.legendary && `${table.combat?.id}:${table.combat?.turn}:${table.combat?.passing}`)
  // КЗ и скорость считает сервер: спрашиваем при каждом изменении токена.
  $effect(() => {
    void [token.conditions.join(), (token.effects ?? []).map((e) => e.condition).join(), hero?.derived.ac, spentMark(token), legendTurn]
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
    { id: 'hide', name: 'Засада', tip: 'Ловкость (Скрытность) СЛ 15' },
    { id: 'search', name: 'Поиск', tip: 'Мудрость (Восприятие)' },
    { id: 'study', name: 'Изучение', tip: 'Интеллект (Анализ)' },
    { id: 'influence', name: 'Влияние', tip: 'Харизма (Убеждение)' },
    { id: 'utilize', name: 'Использование', tip: 'предмет или механизм' },
  ]
  const battle = (action: Record<string, unknown>) => link.send({ type: 'battle', action: action as never })
  const grip = $derived(grappledBy(table, token))
  const held = $derived(heldBy(table, token.id))
  const plan = $derived(readyOf(token))
  const stealth = $derived(stealthOf(table, token))
  const dnd = $derived(table.gameSystem?.id === 'dnd5e')
  /** Действие боя по цели: щелчок по токену. */
  function aim(action: Record<string, unknown>) {
    table.areaTemplate = table.placedArea = table.summonPick = null
    table.attackPick = { source: token.id, run: { type: 'battle', action: { ...action, token: token.id, target: '$target' } } }
  }
  let helpSkill = $state('perception')
  const bonusFeatures = $derived((monster?.features ?? []).filter((f) => f.cost === 'bonus'))
  const reactions = $derived((monster?.features ?? []).filter((f) => f.cost === 'reaction'))
  /** Умения со счётом: «Перезарядка 5–6», «N/день». Остаток считает сервер. */
  const uses = $derived(defense?.uses ?? [])
  const usesOf = (name: string) => uses.find((u) => u.key === name)
  const spellUses = (id: string) => uses.find((u) => u.spells?.includes(id))
  /** Счётчики, рядом с которыми нет своей строки: особенности вроде сопротивления. */
  const otherUses = $derived(uses.filter((u) => !u.key.startsWith('spell/')
    && !npcAttacks.some((a) => a.name === u.key) && !monster?.attacks.some((a) => a.name === u.key)
    && !(inCombat && monster?.features?.some((f) => f.name === u.key))))
  const bareName = (name: string) => name.replace(/\s*\((?:перезарядка|\d+\/день)[^)]*\)/i, '')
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

{#snippet counter(u: AbilityUses)}
  <span class="uses" class:spent={!u.left}>
    {#if isMaster}<button class="b sm" aria-label="Потратить" title="Потратить" disabled={!u.left} onclick={() => battle({ kind: 'setUses', token: token.id, ability: u.key, left: u.left - 1 })}>−</button>{/if}
    <span title={u.die ? `В начале хода к6: ${u.die === 6 ? 6 : `${u.die}–6`} возвращает умение` : 'Сколько осталось'}>{u.die ? (u.left ? 'готово' : `ждёт ${u.die === 6 ? 6 : `${u.die}–6`}`) : `${u.left}/${u.max}`}</span>
    {#if isMaster}<button class="b sm" aria-label="Вернуть" title="Вернуть" disabled={u.left >= u.max} onclick={() => battle({ kind: 'setUses', token: token.id, ability: u.key, left: u.left + 1 })}>+</button>{/if}
  </span>
{/snippet}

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
    <StateButtons {token} {table} {link} disabled={!isMaster} />
  </div>
  {#if isMaster && dnd}<Exhaustion {token} {link} />{/if}
  {#if token.conditions.length}
    <div class="names">{token.conditions.map((id) => effectName(id)).join(', ')}</div>
  {/if}
  {#if shownEffects(token).length || token.concentration}
    <div class="atks">
      {#each shownEffects(token) as effect (`${effect.condition}:${effect.source ?? ''}`)}
        <span class="names">{#if effect.spell === 'hide' && hiding(token)}Прячется{stealth === undefined ? '' : ` · ${stealth}`}{:else}{effectName(effect.condition)} · {effect.condition.startsWith('image:') && effect.untilRound === 4294967295 ? 'до рассеяния' : remainingTime(effect.untilRound, table.combat?.round)}{/if} {effect.source && effect.source !== token.id ? table.tokens.find(t => t.id === effect.source)?.name ?? '' : ''}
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
        {@const u = usesOf(a.name)}
        <div class="spell"><button class="atk" disabled={u?.left === 0} onclick={() => pick({ kind: 'monster', id: a.name })} title={u?.left === 0 ? 'Уже потрачено' : 'Выбрать цель'}>
          <span class="an">{a.name}</span>
          <span class="dim small">{sign(a.bonus)} · {a.damage}{a.kind ? ` ${a.kind}` : ''}</span>
        </button>{#if u}{@render counter(u)}{/if}</div>
      {/each}
      {#each (monster?.attacks ?? []).filter((m) => !npcAttacks.some((n) => n.name === m.name)) as a (a.name)}
        {@const u = usesOf(a.name)}
        <div class="spell"><button class="atk" disabled={u?.left === 0} onclick={() => attack(a)} title={u?.left === 0 ? 'Уже потрачено' : a.auto && a.area ? 'Поставить область' : a.auto || (a.bonus !== null && a.damage) ? 'Выбрать цель' : 'Бросить попадание и урон'}>
          <span class="an">{a.name}</span>
          <span class="dim small">{a.bonus !== null ? sign(a.bonus) : a.save ?? ''}{a.damage ? ` · ${a.damage}` : ''}</span>
        </button>{#if u}{@render counter(u)}{/if}</div>
      {/each}
    </div>
  {/if}
  {#if legend}
    <div class="lhead"><h5 class="sec">Легендарные действия</h5>
      {#if isMaster}<button class="b sm sq" aria-label="Потратить" title="Потратить" disabled={!inCombat || !legend.left} onclick={() => battle({ kind: 'setUses', token: token.id, ability: 'legendary', left: legend.left - 1 })}>−</button>{/if}
      <Pips left={legend.left} max={legend.max} label="Осталось действий" />
      {#if isMaster}<button class="b sm sq" aria-label="Вернуть" title="Вернуть" disabled={!inCombat || legend.left >= legend.max} onclick={() => battle({ kind: 'setUses', token: token.id, ability: 'legendary', left: legend.left + 1 })}>+</button>{/if}
    </div>
    <div><LegendaryActs info={legend} /></div>
    <span class="names">{legend.blocked ?? (legend.muted ? 'До его хода не спрашиваем.' : 'После чужого хода появится карточка с выбором.')}</span>
    {#if isMaster && legend.lair !== undefined}
      <label class="lair"><input type="checkbox" checked={legend.lair} onchange={(e) => battle({ kind: 'lair', token: token.id, on: e.currentTarget.checked })} /> в логове: 4 действия вместо 3</label>
    {/if}
  {/if}
  {#if otherUses.length}
    <h5 class="sec">Особые умения</h5>
    {#each otherUses as u (u.key)}
      <div class="spell"><span class="an trait" class:spent={!u.left} title={u.key}>{bareName(u.key)}</span>{@render counter(u)}</div>
    {/each}
  {/if}
  {#if !token.character && (isMaster || table.canMove(token)) && inCombat}
    <div class="std">
      <button class="b sm" title="Действие: дополнительное движение" onclick={() => battle({ kind: 'dash', token: token.id })}>Рывок</button>
      <button class="b sm" title="Действие: до конца хода уход не вызывает атак по возможности" onclick={() => battle({ kind: 'disengage', token: token.id })}>Отход</button>
      {#each STANDARD as s (s.id)}
        <button class="b sm" title={s.tip} onclick={() => battle({ kind: 'standard', token: token.id, what: s.id })}>{s.name}</button>
      {/each}
      {#if dnd}
        <button class="b sm" title="Атака, заклинание или движение реакцией, когда случится повод" onclick={() => (table.readyFor = token.id)}>Подготовка…</button>
        <button class="b sm" title="Враг в 5 фт: следующая атака союзника по нему — с преимуществом" onclick={() => aim({ kind: 'help' })}>Помощь: отвлечь</button>
      {/if}
    </div>
    {#if dnd}
      <div class="std">
        <button class="b sm" title="Безоружный удар: спасбросок цели или она схвачена" onclick={() => pick({ kind: 'unarmed', id: 'grapple' })}>Захват</button>
        <button class="b sm" title="Безоружный удар: спасбросок цели или 5 футов назад" onclick={() => pick({ kind: 'unarmed', id: 'push' })}>Оттолкнуть</button>
        <button class="b sm" title="Безоружный удар: спасбросок цели или падение" onclick={() => pick({ kind: 'unarmed', id: 'prone' })}>Сбить с ног</button>
        <span class="aid"><select class="f" bind:value={helpSkill} aria-label="Навык для помощи">{#each srd.meta.skills as s (s.id)}<option value={s.id}>{s.name}</option>{/each}</select>
          <button class="b sm" title="Следующая проверка союзника этим навыком — с преимуществом" onclick={() => aim({ kind: 'help', skill: helpSkill })}>Помочь с проверкой</button></span>
      </div>
    {/if}
    {#if grip}
      <div class="feat"><button class="b sm" title="Действие" onclick={() => battle({ kind: 'escape', token: token.id })}>Высвободиться</button><small class="dim">{grip.text}</small></div>
    {/if}
    {#each held as t (t.id)}
      <button class="b sm" title="Без затрат хода" onclick={() => battle({ kind: 'release', token: token.id, target: t.id })}>Отпустить: {t.name}</button>
    {/each}
    {#if plan}<span class="names">Готовит: {plan.label} — {plan.text}</span>{/if}
    {#if bonusFeatures.length}
      <h5 class="sec">Бонусное действие</h5>
      {#each bonusFeatures as f (f.name)}
        {@const u = usesOf(f.name)}
        <div class="feat">
          <span class="an" class:spent={u?.left === 0} title={f.text}>{f.name}</span>{#if u}{@render counter(u)}{/if}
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
        {@const u = usesOf(f.name)}
        <div class="feat"><span class="an" class:spent={u?.left === 0} title={f.text}>{f.name}</span>{#if u}{@render counter(u)}{/if}<small class="dim">{f.text}</small></div>
      {/each}
    {/if}
  {/if}
  {#if isMaster && npcSpells.length}
    <div class="orn"></div>
    <div class="atks">
      {#each npcSpells as id (id)}
        {@const u = spellUses(id)}
        <div class="spell" class:spent={u?.left === 0}><button class="atk" onclick={() => (table.wikiTarget = id.includes('/') ? id : `spell/${id}`)} title="Открыть заклинание">
          <span class="an">{spellTitle(id)}</span>
          <span class="dim small">заклинание</span>
        </button>
        {#if u}{@render counter(u)}{/if}
        {#if table.inCombat && !id.includes('/')}
          <button class="b ghost" disabled={u?.left === 0} title="Объявить сотворение: герои рядом смогут ответить «Контрзаклинанием»" onclick={() => link.send({ type: 'battle', action: { kind: 'declare', source: token.id, spell: id } })}>Сотворить</button>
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
  .aid { display: flex; gap: 3px; }
  .aid select { width: auto; font-size: 12px; }
  .names { font: 12.5px var(--sans); color: var(--muted); }
  .initrow { display: flex; align-items: center; gap: 8px; }
  .effects select { flex: 1; min-width: 0; }
  .orn { height: 1px; background: var(--line); margin: 4px 0; }
  .atks { display: flex; flex-direction: column; gap: 2px; }
  .atk { display: flex; align-items: baseline; gap: 8px; background: none; border: 0; padding: 3px 0; cursor: pointer; text-align: left; color: var(--text); }
  .an { font: 13px var(--sans); color: var(--brass-hi); border-bottom: 1px dotted var(--brass); }
  .spell { display: flex; align-items: center; gap: 8px; }
  .spell .atk { flex: 1; min-width: 0; }
  .atk:disabled { opacity: .5; cursor: default; }
  .trait { flex: 1; min-width: 0; border-bottom: 0; }
  .an.spent, .spell.spent .atk { opacity: .5; }
  .uses { display: inline-flex; align-items: center; gap: 4px; font: 12px var(--sans); color: var(--text); white-space: nowrap; }
  .uses > span { min-width: 30px; text-align: center; }
  .uses.spent > span { color: var(--dim); }
  .uses .b { width: 22px; height: 22px; padding: 0; }
  .lhead { display: flex; align-items: center; gap: 6px; }
  .lhead .sec { flex: 1; }
  .lhead .sq { width: 22px; height: 22px; padding: 0; }
  .lair { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--muted); }
  .atk:hover .an { color: #fff3c8; }
  .sec { margin: 6px 0 0; font: 600 11.5px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; display: flex; gap: 6px; align-items: center; }
  .off { font-size: 10.5px; color: #e7b36a; border: 1px solid #e7b36a66; border-radius: 3px; padding: 0 5px; text-transform: none; letter-spacing: 0; }
  .std { display: flex; flex-wrap: wrap; gap: 3px; }
  .feat { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px; }
  .feat small { flex-basis: 100%; font-size: 11.5px; }
</style>
