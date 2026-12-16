<!-- Решение о реакции над хотбаром (макет table-real-games.html): что случилось,
     чем ответить и сколько осталось времени. Бой ждёт ответа на сервере. -->
<script lang="ts">
  import type { TableLink, TableState } from '../state.svelte'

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

  const answer = (option: string) => prompt && link.send({ type: 'answerPrompt', id: prompt.id, option })
</script>

{#if prompt}
  <div class="react" role="dialog" aria-label="Реакция: {prompt.name}">
    <header>Реакция: {prompt.name}</header>
    <div class="in">
      <p><b>{prompt.who}</b> {prompt.text}</p>
      <div class="row">
        {#each prompt.options as o, i (o.id)}
          <button class="b sm" class:primary={i === 0} onclick={() => answer(o.id)}>{o.label}</button>
        {/each}
        <button class="b sm" onclick={() => answer('pass')}>Пропустить</button>
        {#if left !== null}<span class="left">{Math.ceil(left)} с</span>{/if}
      </div>
    </div>
    {#if left !== null && prompt.total}<div class="bar"><i style:width="{(100 * left) / prompt.total}%"></i></div>{/if}
  </div>
{/if}

<style>
  .react { width: min(440px, calc(100vw - 24px)); background: #000e; border: 1px solid var(--accent); border-radius: 5px; box-shadow: 0 8px 30px #000b; overflow: hidden; pointer-events: auto; }
  header { padding: 5px 10px; background: #0008; border-bottom: 1px solid var(--line); font-size: 13px; font-weight: 600; }
  .in { padding: 8px 10px; }
  p { margin: 0 0 8px; font-size: 13.5px; }
  p b { color: #ffb27a; }
  .row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .left { margin-left: auto; color: var(--dim); font-size: 12px; }
  .bar { height: 3px; background: #0008; }
  .bar i { display: block; height: 100%; background: var(--accent); transition: width .2s linear; }
</style>
