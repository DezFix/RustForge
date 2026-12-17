<!-- Вкладка «Бой»: раунд, порядок инициативы, чей ход, перемещение; мастер ведёт
     очередь, игрок в свой ход жмёт «Конец хода». Хиты чужих игроки видят словом. -->
<script lang="ts">
  import { calendarLabel } from '../travel'
  import Icon from '../../ui/Icon.svelte'
  import Medallion from '../../hero/Medallion.svelte'
  import { barValue, lifeStatus, turnLeft } from '../battle'
  import type { TableLink, TableState } from '../state.svelte'
  import type { Token } from '../../protocol/Token'

  let { table, link, isMaster, onSelect, onView }: { table: TableState; link: TableLink; isMaster: boolean; onSelect: (id: string) => void; onView?: (sceneId: string) => void } = $props()
  /** Одинаковые существа ходят на одной инициативе (правилами допустимо). */
  let group = $state(localStorage.getItem('rustforge.groupInitiative') === 'on')
  $effect(() => localStorage.setItem('rustforge.groupInitiative', group ? 'on' : 'off'))

  const c = $derived(table.combat)
  const here = $derived(!!c && c.sceneId === table.scene?.id)
  /** Бой идёт на другой сцене (мастер смотрит не ту, где игроки). */
  const elsewhere = $derived(c && !here ? table.library?.scenes.find((s) => s.id === c.sceneId)?.name ?? 'другой сцене' : null)
  const rows = $derived((c?.order ?? []).map((x) => ({ x, t: table.tokens.find((t) => t.id === x.token) })).filter((r) => !!r.t))
  const movement = $derived(table.turnMovement)
  const myTurn = $derived(table.tokens.some((t) => t.id === c?.turn && table.canMove(t)))
  function barText(t: Token) {
    const v = barValue(t)!
    const label = table.gameSystem?.resources.find((r) => r.id === t.bars[0])?.label.toLowerCase() ?? ''
    return `${label} ${v.current}/${v.max}`
  }
  const currentHero = $derived(table.tokens.find((t) => t.id === c?.turn)?.character)
</script>

<div class="ct">
  {#if c && here}
    <div class="enc">
      {#if isMaster}<button class="b sm ghost sq" onclick={() => link.send({ type: 'rollInitiative' })} title="Бросить инициативу за всех заново"><Icon name="dice" size={14} /></button>{/if}
      <b>Раунд {c.round}</b>
      {#if isMaster}<button class="b sm ghost sq" onclick={() => link.send({ type: 'progress', action: { kind: 'previewReward' } })} title="Завершить бой"><Icon name="close" size={14} /></button>{/if}
    </div>
    <div class="list">
      {#each rows as { x, t } (x.token)}
        {@const hero = table.hero(t!.character)}
        {@const dead = lifeStatus(t!) === 'Мёртв'}
        <button class="cb" class:active={c.turn === x.token} class:defeated={dead} class:hid={t!.hidden} onclick={() => onSelect(x.token)}>
          <Medallion portrait={hero?.look ?? hero?.portrait} color={t!.color} name={t!.name} {link} size={34} />
          <span class="nm">{t!.name}{t!.owner && t!.owner === table.me?.id ? ' (вы)' : ''}
            <small>
              {#if lifeStatus(t!)}{lifeStatus(t!)}
              {:else if barValue(t!)}{barText(t!)}
              {:else if t!.health}{t!.health}{/if}
              {#if t!.hidden} · скрыт{/if}
            </small>
          </span>
          {#if isMaster}
            <input class="init" type="number" value={x.initiative} aria-label="Инициатива {t!.name}"
              onclick={(e) => e.stopPropagation()}
              onchange={(e) => link.send({ type: 'setInitiative', token: x.token, value: Number((e.currentTarget as HTMLInputElement).value) || 0 })} />
          {:else}
            <span class="init">{x.initiative}</span>
          {/if}
        </button>
      {/each}
    </div>
    {#if c.resources.length}
      <div class="mv">Ход {table.tokens.find((t) => t.id === c.turn)?.name ?? ''} · осталось: <b>{turnLeft(c.resources) || 'ничего'}</b></div>
    {:else if movement && movement.limit > 0}
      <div class="mv">Перемещение: <b>{movement.remaining}</b> из {movement.limit} фт</div>
    {/if}
    {#if c.deathSaveAvailable && currentHero && (isMaster || myTurn)}
      <div class="foot"><button class="b ember" onclick={() => currentHero && link.send({ type: 'sheetRoll', id: currentHero, roll: { kind: 'deathSave' }, audience: { kind: 'public' } })}>Спасбросок от смерти · d20</button></div>
    {/if}
    {#if c.waiting && !table.prompt}<div class="mv">Решается реакция…</div>{/if}
    <div class="foot">
      {#if isMaster}
        <button class="b ghost" disabled={!table.combatUndo || c.waiting}
          title={table.combatUndo ? `Отменить: ${table.combatUndo}` : 'Отменять нечего'}
          onclick={() => link.send({ type: 'undoCombat' })}><Icon name="undo" size={14} />Отменить</button>
        <button class="b primary" disabled={c.waiting} onclick={() => link.send({ type: 'nextTurn' })}>Следующий ход<Icon name="chevr" size={14} /></button>
      {:else if myTurn}
        <button class="b ember" onclick={() => link.send({ type: 'nextTurn' })}>Конец хода</button>
      {:else}
        <span class="dim">Ждём своего хода.</span>
      {/if}
    </div>
  {:else if c && elsewhere}
    <div class="away">
      <Icon name="swords" size={16} />
      <span>Идёт бой на сцене «{elsewhere}» · раунд {c.round}</span>
      {#if onView}<button class="b sm" onclick={() => onView(c.sceneId)}>Перейти к бою</button>{/if}
    </div>
    <p class="empty dim">Новый бой можно начать после окончания этого.</p>
  {:else}
    <p class="empty">Боя нет.</p>
    {#if table.gameSystem?.id === 'dnd5e' && table.calendar && table.scene?.mapKind !== 'world'}
      {@const clock = table.calendar}
      <div class="mv">{calendarLabel(clock)}</div>
      {#if isMaster && !table.combat}
        <div class="foot">
          {#each [1, 10, 60] as minutes}
            <button class="b sm" title="Продвинуть время всей кампании" onclick={() => table.scene && link.send({ type: 'travel', action: { kind: 'setCalendar', scene: table.scene.id, calendar: { ...clock, minute: clock.minute + minutes } } })}>+{minutes === 60 ? '1 ч' : minutes + ' мин'}</button>
          {/each}
        </div>
      {/if}
    {/if}
    {#if isMaster && table.scene && table.scene.mapKind !== 'world'}
      <div class="foot col">
        <label class="grp" title="Одинаковые существа («Гоблин-воин 1», «Гоблин-воин 2») ходят на одной инициативе"><input type="checkbox" bind:checked={group} /> общая инициатива одинаковым</label>
        <button class="b ember" onclick={() => table.scene && link.send({ type: 'startCombat', sceneId: table.scene.id, group })} title="В бой войдут все токены этой сцены; инициатива бросится сама">
          <Icon name="swords" size={16} />Начать бой
        </button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .ct { display: flex; flex-direction: column; flex: 1; min-height: 0; }
  .enc { display: flex; align-items: center; gap: 6px; padding: 6px 8px; border-bottom: 1px solid var(--line); }
  .enc b { flex: 1; text-align: center; font: 600 15px var(--sans); }
  .list { flex: 1; overflow: auto; padding: 6px; display: flex; flex-direction: column; gap: 2px; }
  .cb { display: flex; align-items: center; gap: 8px; padding: 5px 6px; border-radius: 4px; border: 1px solid transparent; background: none; color: var(--text); text-align: left; cursor: pointer; }
  .cb:hover { background: #ffffff0d; }
  .cb.active { border-color: var(--accent); background: #ff640014; }
  .cb.defeated { opacity: .45; text-decoration: line-through; }
  .cb.hid { opacity: .6; }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .nm small { display: block; color: var(--dim); font-size: 11.5px; }
  .init { width: 40px; text-align: center; font: 700 15px var(--sans); background: #0006; border: 1px solid var(--line); border-radius: 4px; color: var(--text); padding: 2px; }
  .mv { padding: 6px 8px; border-top: 1px solid var(--line); font-size: 12.5px; }
  .foot { display: flex; gap: 4px; padding: 6px 8px; border-top: 1px solid var(--line); }
  .foot :global(.b) { flex: 1; }
  .away { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin: 10px 8px 0; padding: 8px; border: 1px solid var(--accent); border-radius: 4px; background: #ff640014; font-size: 12.5px; }
  .away span { flex: 1; }
  .foot.col { flex-direction: column; }
  .grp { display: flex; gap: 6px; align-items: center; font-size: 12px; color: var(--muted); }
  .empty { color: var(--dim); text-align: center; margin: 24px 0 10px; }
  .dim { color: var(--dim); }
</style>
