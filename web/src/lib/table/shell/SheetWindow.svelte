<!-- Лист героя в плавающем окне: панель (уровень, отдых, конструктор, экспорт,
     управление мастером) и сам лист. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import { effectName, remainingTime, shownEffects } from '../battle'
  import { EXHAUSTION, exhaustionOf, exhaustionText, setExhaustion, stealthOf } from '../combat'
  import { payoutFor, shopOf } from '../../economy/data'
  import { money } from '../../economy/money'
  import CraftPanel from '../../economy/CraftPanel.svelte'
  import { askAmount } from '../../ui/ask.svelte'
  import type { Character } from '../../hero/character'
  import { HeroActions } from '../../hero/heroes'
  import LevelUp from '../../hero/LevelUp.svelte'
  import OptionsRow from '../../hero/OptionsRow.svelte'
  import RestDialog from '../../hero/RestDialog.svelte'
  import { findSpell, srd } from '../../hero/srd'
  import type { TableLink, TableState } from '../state.svelte'
  import SystemSheet from '../../sheet/SystemSheet.svelte'
  import { fill, type SheetAct } from '../../sheet/layout'
  import type { Intent } from '../../intent'
  import type { Play } from './play.svelte'

  let { c, table, link, play, onBuilder, onPossess }: {
    c: Character; table: TableState; link: TableLink; play: Play; onBuilder: (step?: number) => void
    /** Вселиться и выйти: та же кнопка, что у токена на поле. */
    onPossess?: (hero: string, on: boolean) => void
  } = $props()

  /** Разметка листа от системы мира (D&D 5e, «Простая к6» и другие). */
  const sheets = $derived(table.gameSystem?.sheets?.actor ? table.gameSystem.sheets : null)
  const layout = $derived(sheets?.actor ?? null)
  const lang = $derived(sheets?.lang ?? {})
  /** Лист D&D: панель уровня, отдыха и конструктора. */
  const dnd = $derived(table.gameSystem?.id === 'dnd5e' || !layout)
  // Системы, которые не кладут действия в запись, присылают их по запросу.
  // Запись изменилась — список действий тоже мог измениться (бонусы, ячейки).
  $effect(() => {
    void c
    const request = layout?.actions?.request
    if (request !== undefined && !layout?.actions?.items) link.send(fill(request, { record: c, lang, vars: { actor: c.id } }) as Intent)
  })
  const acts = $derived<SheetAct[]>(play.acts(c.id))
  type SheetRecord = { id: string; name: string } & Record<string, unknown>

  const actions = $derived(new HeroActions(table, link))
  const isMaster = $derived(table.me?.isMaster ?? false)
  const transformed = $derived(table.tokens.find(t=>t.character===c.id && t.effects?.some(e=>e.condition.startsWith('polymorph:'))))
  const beast = $derived(transformed?.effects?.find(e=>e.condition.startsWith('polymorph:'))?.condition.slice(10))
  const form = $derived(beast ? table.wikiCache['monster/'+beast] : undefined)
  $effect(() => {
    if (beast && !form) link.send({type:'wikiOpen',id:'monster/'+beast})
  })
  const focus = $derived(table.tokens.find(t => t.character === c.id && t.concentration))
  /** Состояния и эффекты с токена чипами: у состояния на срок — сколько осталось. */
  const marks = $derived.by(() => {
    const out = new Map<string, { name: string; left: string; drop?: () => void }>()
    for (const t of table.tokens.filter((t) => t.character === c.id)) {
      for (const id of t.conditions) {
        if (id === EXHAUSTION && dnd) {
          const level = exhaustionOf(t)
          out.set(id, { name: `Истощение ${level} / 6 · ${exhaustionText(level)}`, left: '', drop: () => setExhaustion(link, t, 0) })
          continue
        }
        out.set(id, { name: effectName(id), left: '', drop: () => link.send({ type: 'setCondition', id: t.id, condition: id, on: false }) })
      }
      for (const e of shownEffects(t)) {
        if (e.condition.startsWith('image:') || effectName(e.condition) === t.concentration?.spell) continue
        if (e.spell === 'hide' && e.condition === 'invisible') {
          out.set(e.condition, { name: `Прячется · ${stealthOf(table, t) ?? '?'}`, left: '' })
          continue
        }
        out.set(e.condition, { ...out.get(e.condition), name: effectName(e.condition), left: remainingTime(e.untilRound, table.combat?.round) })
      }
    }
    return [...out.entries()]
  })
  /** Рядом открыта лавка — в карточке предмета появляется «Продать». */
  const shopToken = $derived(play.ui.windows.list.some((w) => w.kind === 'economy' && !w.min) && play.ui.selected?.kind === 'token'
    ? table.tokens.find((t) => t.id === play.ui.selected?.id) : undefined)
  async function toStash(item: { id: string; name: string; qty: number }) {
    const quantity = item.qty > 1 ? await askAmount(`Сколько положить: ${item.name}`, item.qty) : 1
    if (quantity) link.send({ type: 'stash', action: { kind: 'put', hero: c.id, item: item.id, quantity } })
  }
  function itemActs(row: { id: string }) {
    const token = shopToken
    const item = c.sheet.inventory.find((i) => i.id === row.id)
    const payout = item && payoutFor(shopOf(token), item.item)
    const stash = item && dnd && !readOnly ? [{ label: 'В общую сумку', run: () => toStash(item) }] : []
    if (!token || payout == null) return stash
    return [...stash, { label: `Продать · ${money(payout)}`, run: () => link.send({ type: 'economy', action: { kind: 'sell', token: token.id, hero: c.id, item: row.id } }) }]
  }
  const readOnly = $derived(!isMaster && c.masterControlled)
  const nextXp = $derived(srd.meta.xp[c.sheet.level])
  // По SRD хватает опыта; домашнее правило мира требует ещё и долгого отдыха.
  const levelReady = $derived(c.sheet.levelReady
    || (!table.levelAfterRest && nextXp !== undefined && c.sheet.xp >= nextXp))
  let levelUp = $state(false)
  let resting = $state(false)
  $effect(() => {
    if (readOnly) {
      levelUp = false
      resting = false
    }
  })
</script>

{#snippet status()}
  {#if focus?.concentration || marks.length}
    <div class="chips marks" aria-label="Состояния и концентрация">
      {#if focus?.concentration}
        {@const token = focus.id}
        <span class="chip on" title="Концентрация · осталось {remainingTime(focus.concentration.untilRound, table.combat?.round)}">◉ {findSpell(focus.concentration.spell)?.name ?? focus.concentration.spell}
          {#if !readOnly}<button class="x" title="Завершить концентрацию" aria-label="Завершить концентрацию"
            onclick={() => link.send({ type: 'battle', action: { kind: 'endConcentration', token } })}>×</button>{/if}</span>
      {/if}
      {#each marks as [id, m] (id)}
        <span class="chip" title={m.left ? `Осталось ${m.left}` : undefined}>{m.name}{#if m.left}<small>{m.left}</small>{/if}
          {#if isMaster && m.drop}<button class="x" title="Снять состояние" aria-label="Снять: {m.name}" onclick={m.drop}>×</button>{/if}</span>
      {/each}
    </div>
  {/if}
{/snippet}

{#snippet craft()}<CraftPanel hero={c} {table} {link} />{/snippet}

<div class="sw">
  {#if dnd}
  <div class="bar">
    {#if !c.draft && !readOnly}
      <button class="b sm primary" onclick={() => (levelUp = true)} title={!isMaster && !levelReady && nextXp !== undefined && c.sheet.xp >= nextXp ? 'Доступно после долгого отдыха' : 'Повышение уровня'} disabled={c.sheet.level >= 20 || (!isMaster && !levelReady)}>
        <Icon name="star" size={14} />{levelReady ? 'Прокачать' : 'Уровень'}
      </button>
      <button class="b sm" onclick={() => (resting = true)} disabled={c.derived.hp === 0 || !!table.combat}
        title={table.combat ? 'Во время боя отдохнуть нельзя' : isMaster ? 'Отдых этого героя' : 'Потратить кости хитов в коротком отдыхе, который начал мастер'}>{isMaster ? 'Отдых' : 'Кости хитов'}</button>
    {/if}
    {#if !readOnly && (isMaster || c.draft)}<button class="b sm" onclick={() => onBuilder()}><Icon name="quill" size={14} />Конструктор</button>{/if}
    <button class="b sm ghost" onclick={() => actions.export(c)} title="Скачать лист"><Icon name="download" size={14} /></button>
    <span class="sp"></span>
    {#if isMaster && !c.draft && !c.approved}
      <button class="b sm primary" onclick={() => link.send({ type: 'approveCharacter', id: c.id })}>Подтвердить героя</button>
    {:else if onPossess && c.owner && !c.draft}
      <button class="b sm" class:on={c.masterControlled} onclick={() => onPossess(c.id, !c.masterControlled)}>
        <Icon name="mask" size={14} />{c.masterControlled ? 'Выйти и вернуть игроку' : 'Вселиться'}
      </button>
    {:else if c.masterControlled}
      <span class="tag">Героем управляет мастер</span>
    {/if}
  </div>
  {/if}
  <div class="main">
    {#if dnd && !c.draft && !readOnly}<OptionsRow {c} {link} {isMaster} inCombat={table.inCombat} />{/if}
    {#if transformed && beast && (focus?.concentration || marks.length)}<div class="active-effects">{@render status()}</div>{/if}
    {#if c.sheet.granted?.length}
      <div class="active-effects" title="Дар мастера: одно применение без ячейки, потом заклинание пропадает">Дар мастера:
        {#each c.sheet.granted as id (id)}
          <span class="gift">{findSpell(id)?.name ?? id}{#if isMaster}<button class="x" title="Забрать дар" aria-label="Забрать дар"
            onclick={() => new HeroActions(table, link).edit(c, { granted: c.sheet.granted.filter((g) => g !== id) })}>×</button>{/if}</span>
        {/each}
      </div>
    {/if}
    {#if transformed && beast}
      {@const token = transformed}
      <div class="active-effects">
        <strong>{form?.meta.title ?? 'Форма зверя'}</strong> · временные хиты {token.resources.hp?.temp ?? 0}
        <button class="b sm" onclick={() => table.wikiTarget='monster/'+beast}>Характеристики формы</button>
        {#each form?.use.token?.attacks ?? [] as attack}
          {#if attack.auto || (attack.damage && attack.bonus != null)}
            <button class="b sm" disabled={readOnly} onclick={() => {
              if (attack.auto && attack.area) table.areaTemplate = { area: attack.area, label: attack.name, ability: { source: token.id, name: attack.name } }
              else table.attackPick = { source: token.id, attack: { kind: 'monster', id: attack.name } }
            }}>{attack.name} · {attack.damage ?? attack.save}</button>
          {/if}
        {/each}
      </div>
    {:else if sheets}
      <SystemSheet record={c as unknown as SheetRecord} {sheets} {link} {acts} {readOnly} {isMaster} heroes={table.heroes} onAct={(a) => play.act(c.id, a)} effects={play.effects(c.id)} {itemActs} itemTab={dnd && !c.draft && !readOnly ? { label: 'Ремесло', body: craft } : undefined} {status} />
    {:else}
      <p class="none">Система мира не прислала разметку листа.</p>
    {/if}
  </div>
</div>

{#if levelUp && !readOnly}<LevelUp {c} {link} afterRest={table.levelAfterRest} singleClass={table.houseRules.singleClass} onClose={() => (levelUp = false)} />{/if}
{#if resting && !readOnly}<RestDialog heroes={[c]} {link} diceOnly={!isMaster} onClose={() => (resting = false)} />{/if}

<style>
  .active-effects { color: var(--brass-hi); padding: 4px 12px; font-size: 13px; }
  .sw { height: 100%; display: flex; flex-direction: column; }
  .bar { display: flex; gap: 4px; align-items: center; padding: 4px 6px; border-bottom: 1px solid var(--line); flex: none; flex-wrap: wrap; }
  .sp { flex: 1; }
  .none { padding: 16px; color: var(--dim); }
  .main { flex: 1; min-height: 0; position: relative; overflow: auto; }
  .marks { margin: 2px 0; }
  .marks .chip { cursor: default; color: var(--text); }
  .marks small { color: var(--muted); font-size: 11px; }
  .gift { margin-left: 6px; color: var(--brass); }
  .x { background: none; border: 0; color: var(--dim); cursor: pointer; padding: 0 2px; }
  .x:hover { color: var(--ember, #e0763a); }
</style>
