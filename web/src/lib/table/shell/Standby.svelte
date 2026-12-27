<!-- Над хотбаром: своё подготовленное действие ждёт слова участника
     («Сработало»), токен сейчас двигается реакцией или босс — легендарным
     действием, после которого может ударить. -->
<script lang="ts">
  import { fireReady, legendaryPending, readyOf, stopPicking } from '../combat'
  import type { TableLink, TableState } from '../state.svelte'

  let { table, link, target }: { table: TableState; link: TableLink; target?: (source: string) => string | undefined } = $props()
  const isMaster = $derived(table.me?.isMaster ?? false)
  const loose = $derived(table.tokens.find((t) => t.id === table.combat?.loose && table.canMove(t)))
  /** Босс между ходами движется не реакцией, а легендарным действием. */
  const pending = $derived(table.combat?.passing && loose ? legendaryPending(loose) : undefined)
  function strike(token: string, attack: string) {
    stopPicking(table)
    table.attackPick = { source: token, run: { type: 'battle', action: { kind: 'legendaryStrike', token, attack, target: '$target' } } }
  }
  function finish(token: string) {
    stopPicking(table)
    link.send({ type: 'battle', action: { kind: 'endMove', token } })
  }
  /** Мастеру — его существа: за героев решают игроки. */
  const waiting = $derived(table.combat ? table.tokens.filter((t) => table.canMove(t) && !(isMaster && (t.owner || table.hero(t.character)?.owner)) && readyOf(t)?.when.kind === 'other') : [])
</script>

{#if loose && pending}
  <div class="sb"><span><b>{loose.name}</b> · {pending.name}{#if table.turnMovement?.limit}: осталось {table.turnMovement.remaining} фт, перетащите токен{/if}</span>
    {#each pending.strikes as s (s)}<button class="b sm primary" title="Выбрать цель; удар завершит действие" onclick={() => strike(loose.id, s)}>{s}</button>{/each}
    <button class="b sm" onclick={() => finish(loose.id)}>Закончить</button></div>
{:else if loose}
  <div class="sb"><span><b>{loose.name}</b> движется реакцией: перетащите токен.</span>
    <button class="b sm primary" onclick={() => finish(loose.id)}>Закончить движение</button></div>
{/if}
{#each waiting as t (t.id)}
  {@const plan = readyOf(t)}
  <div class="sb"><span><b>{t.name}</b> ждёт: {plan?.text} — {plan?.label}</span>
    <button class="b sm primary" title="Потратить реакцию и выполнить подготовленное" onclick={() => fireReady(table, link, t, target?.(t.id))}>Сработало</button></div>
{/each}

<style>
  .sb { width: min(440px, calc(100vw - 24px)); box-sizing: border-box; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 4px; padding: 6px 10px; background: #000e; border: 1px solid var(--line); border-radius: 5px; font-size: 13px; pointer-events: auto; }
  span { flex: 1; min-width: 150px; }
  b { color: var(--brass-hi); }
  button { flex: none; }
</style>
