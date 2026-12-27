<!-- Решение о реакции или спасброске существа над хотбаром (макет table-real-games.html): что случилось,
     чем ответить и сколько осталось времени. Бой ждёт ответа на сервере. -->
<script lang="ts">
  import { legendary, spentMark, stopPicking } from '../combat'
  import type { TableLink, TableState } from '../state.svelte'
  import LegendaryActs from '../LegendaryActs.svelte'
  import Pips from '../Pips.svelte'

  let { table, link }: { table: TableState; link: TableLink } = $props()

  const prompt = $derived(table.prompt)
  let left = $state<number | null>(null)

  // Часы сервера и браузера могут расходиться: считаем от момента показа.
  $effect(() => {
    const start = prompt?.seconds
    void prompt?.id
    left = start ?? null
    if (start === undefined) return
    const from = performance.now()
    const timer = setInterval(() => (left = Math.max(0, start - (performance.now() - from) / 1000)), 200)
    return () => clearInterval(timer)
  })

  /** Решение после броска: варианты строками, «не спрашивать» — внизу. */
  const HUSH = 'hush'
  const listed = $derived(prompt?.options.filter((o) => o.id !== HUSH) ?? [])
  const rows = $derived(!!prompt && (listed.length !== prompt.options.length || listed.length > 2))
  /** «Божественная кара · 1 круг · +2к8» → название и подробности. */
  function split(label: string): [string, string] {
    const m = /^(.+?)(?: · |: )(.+)$/.exec(label)
    return m ? [m[1], m[2]] : [label, '']
  }

  const answer = (option: string) => prompt && link.send({ type: 'answerPrompt', id: prompt.id, option })

  /** Легендарные действия: список и остаток считает сервер. */
  const boss = $derived(prompt?.kind === 'legendary' ? table.tokens.find((t) => t.id === prompt.token) : undefined)
  const info = $derived(boss && table.defense[boss.id]?.legendary)
  const bossId = $derived(boss?.id)
  const mark = $derived(boss && spentMark(boss))
  const states = $derived(boss && [...boss.conditions, ...(boss.effects ?? []).map((e) => e.condition)].join())
  $effect(() => {
    void [prompt?.id, mark, states]
    if (bossId) link.send({ type: 'tokenDefense', token: bossId })
  })
  /** Пока цель, клетку или область выбирают на карте, карточка не мешает. */
  const picking = $derived(!!(table.attackPick || table.summonPick || table.areaTemplate))
  function decline(option: string) {
    stopPicking(table)
    answer(option)
  }
</script>

{#if prompt && boss}
{#if !picking}
  <div class="react" role="dialog" aria-label="Легендарные действия: {prompt.name}">
    <header class="top">Легендарные действия: {prompt.name}<span class="sp"></span>{#if info}<Pips left={info.left} max={info.max} label="Осталось действий" />{/if}</header>
    <div class="in">
      <p>{prompt.text}</p>
      {#if info}<div class="acts"><LegendaryActs {info} onpick={(a, attack) => legendary(table, link, boss.id, a, attack)} /></div>{/if}
      <div class="row">
        <button class="b sm" onclick={() => decline('pass')}>{prompt.pass ?? 'Пропустить'}</button>
        {#each prompt.options as o (o.id)}<button class="b sm ghost" onclick={() => decline(o.id)}>{o.label}</button>{/each}
      </div>
    </div>
  </div>
{/if}
{:else if prompt}
  <div class="react" role="dialog" aria-label="{prompt.title ?? 'Реакция'}: {prompt.name}">
    <header>{prompt.title ?? 'Реакция'}: {prompt.name}</header>
    <div class="in">
      <p><b>{prompt.who}</b> {prompt.text}</p>
      {#if rows}
        <div class="opts">
          {#each listed as o, i (o.id)}
            {@const [name, note] = split(o.label)}
            <button class:first={i === 0} onclick={() => answer(o.id)}><b>{name}</b>{#if note}<small>{note}</small>{/if}</button>
          {/each}
        </div>
      {/if}
      <div class="row">
        {#each rows ? prompt.options.filter((o) => o.id === HUSH) : prompt.options as o, i (o.id)}
          <button class="b sm" class:primary={!rows && i === 0} class:ghost={rows} onclick={() => answer(o.id)}>{o.label}</button>
        {/each}
        <button class="b sm" onclick={() => answer('pass')}>{prompt.pass ?? 'Пропустить'}</button>
        {#if left !== null}<span class="left">{Math.ceil(left)} с</span>{/if}
      </div>
    </div>
    {#if left !== null && prompt.total}<div class="bar"><i style:width="{(100 * left) / prompt.total}%"></i></div>{/if}
  </div>
{/if}

<style>
  .react { width: min(440px, calc(100vw - 24px)); background: #000e; border: 1px solid var(--accent); border-radius: 5px; box-shadow: 0 8px 30px #000b; overflow: hidden; pointer-events: auto; }
  header { padding: 5px 10px; background: #0008; border-bottom: 1px solid var(--line); font-size: 13px; font-weight: 600; }
  .top { display: flex; align-items: center; gap: 8px; }
  .sp { flex: 1; }
  .acts { max-height: 40vh; overflow: auto; margin: -4px 0 8px; }
  .in { padding: 8px 10px; }
  p { margin: 0 0 8px; font-size: 13.5px; }
  p b { color: #ffb27a; }
  .row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .opts { display: grid; gap: 4px; margin-bottom: 8px; max-height: 40vh; overflow-y: auto; }
  .opts button { display: flex; align-items: baseline; gap: 8px; padding: 6px 10px; border: 1px solid var(--line); border-radius: 4px; background: var(--panel-2); color: var(--text); font: 13px var(--sans); text-align: left; cursor: pointer; }
  .opts button:hover { border-color: var(--line-hi); }
  .opts button.first { border-color: var(--accent); }
  .opts b { font-weight: 600; }
  .opts small { margin-left: auto; color: var(--muted); font-size: 12px; }
  .left { margin-left: auto; color: var(--dim); font-size: 12px; }
  .bar { height: 3px; background: #0008; }
  .bar i { display: block; height: 100%; background: var(--accent); transition: width .2s linear; }
</style>
