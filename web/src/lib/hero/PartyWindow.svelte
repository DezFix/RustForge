<!-- Сводка партии для мастера: все готовые герои одной таблицей — хиты, КЗ,
     пассивное Восприятие, спасброски, состояния и концентрация с токена
     героя на активной сцене. Щелчок по строке открывает лист, предмет из сумки,
     брошенный на строку, переходит этому герою. -->
<script lang="ts">
  import type { TableLink, TableState } from '../table/state.svelte'
  import type { Character } from './character'
  import Medallion from './Medallion.svelte'
  import StashPanel from '../economy/StashPanel.svelte'
  import { ABILITIES, abilityShort, findSpell, signed } from './srd'
  import { effectName, tokenConditions } from '../table/battle'
  import { bagTarget } from '../table/shell/catalog'

  let { table, link, onSheet, onPossess }: {
    table: TableState; link: TableLink; onSheet: (hero: string) => void
    /** Вселиться в героя игрока или вернуть его (мастер). */
    onPossess?: (hero: string, on: boolean) => void
  } = $props()

  const isMaster = $derived(!!table.me?.isMaster)
  const dnd = $derived(table.gameSystem?.id === 'dnd5e')
  let tab = $state<'heroes' | 'bag'>('heroes')
  /** Сводка героев — мастеру; игроку здесь нужна общая сумка. */
  const bag = $derived(dnd && (tab === 'bag' || !isMaster))
  const party = $derived(
    table.characters
      .filter((c) => !c.draft && c.derived)
      .sort((a, b) => Number(!a.owner) - Number(!b.owner) || a.name.localeCompare(b.name, 'ru')),
  )

  /** Токен героя на активной сцене (состояния и концентрация живут на токене). */
  const tokenOf = (c: Character) => table.tokens.find((t) => t.character === c.id)

  function life(c: Character) {
    const hp = c.sheet.hp
    if (hp.current !== 0) return null
    if (hp.deathFailures >= 3) return 'Мёртв'
    if (hp.deathSuccesses >= 3) return 'Стабилен'
    return `Без сознания · спасы ${hp.deathSuccesses}✓ ${hp.deathFailures}✗`
  }

  function hpClass(c: Character) {
    const k = c.derived.hpMax ? c.derived.hp / c.derived.hpMax : 1
    return k <= 0 ? 'down' : k <= 0.5 ? 'low' : ''
  }
</script>

<div class="party">
  {#if dnd}
    <div class="seg" role="tablist">
      {#if isMaster}<button class="b sm" class:on={!bag} role="tab" aria-selected={!bag} onclick={() => (tab = 'heroes')}>Герои</button>{/if}
      <button class="b sm" class:on={bag} role="tab" aria-selected={bag} onclick={() => (tab = 'bag')}>Общая сумка</button>
    </div>
  {/if}
  {#if bag}
    <StashPanel {table} {link} />
  {:else}
  {#if party.length === 0}
    <p class="dim pad">Готовых героев пока нет: черновики конструктора сюда не попадают.</p>
  {:else}
    <table>
      <thead>
        <tr>
          <th class="l">Герой</th><th>Хиты</th><th>КЗ</th><th title="Пассивное Восприятие">Вним.</th>
          {#each ABILITIES as a (a)}<th title="Спасбросок">{abilityShort(a)}</th>{/each}
          <th class="l">Состояния</th>{#if onPossess}<th></th>{/if}
        </tr>
      </thead>
      <tbody>
        {#each party as c (c.id)}
          {@const d = c.derived}
          {@const t = tokenOf(c)}
          {@const down = life(c)}
          <tr onclick={() => onSheet(c.id)} title="Открыть лист" use:bagTarget={{ to: c.id, link }}>
            <td class="l who">
              <Medallion portrait={c.sheet.portrait} color={c.sheet.color} name={c.name} {link} size={30} />
              <span><b>{c.sheet.name || c.name}</b><small>{table.playerName(c.owner)} · {d.line}</small></span>
            </td>
            <td class="hp {hpClass(c)}"><b>{d.hp}</b>/{d.hpMax}{#if c.sheet.hp.temp}<small> +{c.sheet.hp.temp}</small>{/if}</td>
            <td><b>{d.ac}</b></td>
            <td>{d.passivePerception}</td>
            {#each ABILITIES as a, i (a)}
              {@const s = d.saves.find((x) => x.ability === a)}
              <td class:prof={s?.proficient}>{signed(s?.bonus ?? d.mods[i])}</td>
            {/each}
            <td class="l st">
              {#if down}<span class="tag no">{down}</span>{/if}
              {#if t?.concentration}<span class="tag conc" title="Концентрация">◉ {findSpell(t.concentration.spell)?.name ?? t.concentration.spell}</span>{/if}
              {#each t ? tokenConditions(t) : [] as id (id)}<span class="tag">{effectName(id)}</span>{/each}
              {#if !t}<small class="dim">нет на сцене</small>{/if}
            </td>
            {#if onPossess}
              <td>{#if c.owner && c.approved}<button class="b sm" class:on={c.masterControlled}
                onclick={(e) => { e.stopPropagation(); onPossess(c.id, !c.masterControlled) }}>{c.masterControlled ? 'Выйти и вернуть игроку' : 'Вселиться'}</button>{/if}</td>
            {/if}
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  {/if}
</div>

<style>
  .seg { display: flex; gap: 4px; padding: 8px 10px 4px; }
  .party { padding: 6px 8px; overflow: auto; height: 100%; }
  .pad { padding: 12px; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th { color: var(--dim); font: 600 11px var(--sans); text-transform: uppercase; letter-spacing: .4px; padding: 4px 5px; border-bottom: 1px solid var(--line); text-align: center; white-space: nowrap; }
  td { padding: 5px; border-bottom: 1px solid #ffffff10; text-align: center; white-space: nowrap; }
  .l { text-align: left; }
  tbody tr { cursor: pointer; }
  tbody tr:hover { background: #ff640014; }
  .who { display: flex; align-items: center; gap: 8px; }
  .who span { display: flex; flex-direction: column; line-height: 1.2; }
  .who small { color: var(--dim); font-size: 11px; }
  .hp b { font-size: 15px; }
  .hp.low b { color: #e0a040; }
  .hp.down b { color: #e05a4a; }
  .hp small { color: #7ab0e0; }
  td.prof { color: var(--brass-hi, #e8c070); font-weight: 600; }
  .st { white-space: normal; min-width: 150px; }
  .tag { margin: 1px 3px 1px 0; }
  .tag.conc { border-color: #9b7fe0; color: #c0a8ff; }
</style>
