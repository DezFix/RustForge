<!-- Лист героя в плавающем окне: панель (уровень, отдых, конструктор, экспорт,
     управление мастером) и сам лист. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import { effectName, remainingTime, shownEffects } from '../battle'
  import type { Character } from '../../hero/character'
  import { HeroActions } from '../../hero/heroes'
  import LevelUp from '../../hero/LevelUp.svelte'
  import RestDialog from '../../hero/RestDialog.svelte'
  import { findSpell, srd } from '../../hero/srd'
  import type { TableLink, TableState } from '../state.svelte'
  import SystemSheet from '../../sheet/SystemSheet.svelte'
  import { fill, type SheetAct } from '../../sheet/layout'
  import type { Intent } from '../../intent'
  import type { Play } from './play.svelte'

  let { c, table, link, play, onBuilder }: { c: Character; table: TableState; link: TableLink; play: Play; onBuilder: (step?: number) => void } = $props()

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
  const activeEffects = $derived([...new Set(table.tokens.filter(t => t.character === c.id)
    .flatMap(t => shownEffects(t).filter(e => !e.condition.startsWith("image:") && effectName(e.condition) !== t.concentration?.spell).map(e => effectName(e.condition) + " · " + remainingTime(e.untilRound, table.combat?.round))))])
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

<div class="sw">
  {#if dnd}
  <div class="bar">
    {#if !c.draft && !readOnly}
      <button class="b sm gold" onclick={() => (levelUp = true)} title={!isMaster && !levelReady && nextXp !== undefined && c.sheet.xp >= nextXp ? 'Доступно после долгого отдыха' : 'Повышение уровня'} disabled={c.sheet.level >= 20 || (!isMaster && !levelReady)}>
        <Icon name="star" size={14} />{levelReady ? 'Прокачать' : 'Уровень'}
      </button>
      <button class="b sm" onclick={() => (resting = true)} disabled={c.derived.hp === 0 || table.inCombat}>Отдых</button>
    {/if}
    {#if !readOnly && (isMaster || c.draft)}<button class="b sm" onclick={() => onBuilder()}><Icon name="quill" size={14} />Конструктор</button>{/if}
    <button class="b sm ghost" onclick={() => actions.export(c)} title="Скачать лист"><Icon name="download" size={14} /></button>
    <span class="sp"></span>
    {#if isMaster && !c.draft && !c.approved}
      <button class="b sm primary" onclick={() => link.send({ type: 'approveCharacter', id: c.id })}>Подтвердить героя</button>
    {:else if isMaster && c.owner && !c.draft}
      <button class="b sm" onclick={() => link.send({ type: 'setCharacterControl', id: c.id, masterControlled: !c.masterControlled })}>
        {c.masterControlled ? 'Вернуть игроку' : 'Взять управление'}
      </button>
    {:else if c.masterControlled}
      <span class="tag">Героем управляет мастер</span>
    {/if}
  </div>
  {/if}
  <div class="main">
    {#if focus?.concentration}
      {@const token = focus.id}
      <div class="active-effects">◉ Концентрация · {focus.concentration.spell} · {remainingTime(focus.concentration.untilRound, table.combat?.round)}
        {#if !readOnly}<button class="b sm ghost" onclick={() => link.send({ type: 'battle', action: { kind: 'endConcentration', token } })}>Завершить</button>{/if}
      </div>
    {/if}
    {#if activeEffects.length}
      <div class="active-effects">{activeEffects.join(' · ')}</div>
    {/if}
    {#if c.sheet.granted?.length}
      <div class="active-effects" title="Дар мастера: раз до долгого отдыха без ячейки или ячейкой нужного круга">Дар мастера:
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
          {#if attack.damage && attack.bonus != null}
            <button class="b sm" disabled={readOnly} onclick={() => table.attackPick={source:token.id,attack:{kind:'monster',id:attack.name}}}>{attack.name} · {attack.damage}</button>
          {/if}
        {/each}
      </div>
    {:else if sheets}
      <SystemSheet record={c as unknown as SheetRecord} {sheets} {link} {acts} {readOnly} {isMaster} heroes={table.heroes} onAct={(a) => play.act(c.id, a)} />
    {:else}
      <p class="none">Система мира не прислала разметку листа.</p>
    {/if}
  </div>
</div>

{#if levelUp && !readOnly}<LevelUp {c} {link} afterRest={table.levelAfterRest} onClose={() => (levelUp = false)} />{/if}
{#if resting && !readOnly}<RestDialog heroes={[c]} {link} onClose={() => (resting = false)} />{/if}

<style>
  .active-effects { color: var(--brass-hi); padding: 4px 12px; font-size: 13px; }
  .sw { height: 100%; display: flex; flex-direction: column; }
  .bar { display: flex; gap: 4px; align-items: center; padding: 4px 6px; border-bottom: 1px solid var(--line); flex: none; flex-wrap: wrap; }
  .sp { flex: 1; }
  .none { padding: 16px; color: var(--dim); }
  .main { flex: 1; min-height: 0; position: relative; overflow: auto; }
  .gift { margin-left: 6px; color: var(--brass); }
  .gift .x { background: none; border: 0; color: var(--dim); cursor: pointer; padding: 0 2px; }
  .gift .x:hover { color: var(--ember, #e0763a); }
</style>
