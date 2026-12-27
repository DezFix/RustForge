<!-- Обучение «Знакомство со столом»: список шагов и подсветка нужной кнопки
     (макет first-run.html). Игроку сначала предлагается, отказ — одной кнопкой. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import { catchUp, look, MASTER_STEPS, PLAYER_STEPS, type Before, type TourCtx } from './steps'

  let { ctx, asking, onStart, onEnd }: {
    ctx: TourCtx
    /** Ещё не начато: предложить. */
    asking: boolean
    onStart: () => void
    onEnd: () => void
  } = $props()

  const steps = $derived(ctx.table.me?.isMaster ? MASTER_STEPS : PLAYER_STEPS)
  let step = $state(0)
  let before = $state.raw<Before | null>(null)
  const current = $derived(steps[step])

  // Начало шага: запомнить стол, с которым сравнивать.
  $effect(() => {
    void step
    if (asking || !ctx.table.me || !ctx.table.scene) return
    untrack(() => (before = look(ctx)))
  })
  $effect(() => {
    const next = before && catchUp(before, look(ctx))
    if (next) untrack(() => (before = next))
  })
  $effect(() => {
    if (asking || !current || !before || !current.done(ctx, before)) return
    untrack(() => {
      before = null
      step += 1
    })
  })

  // Рамка у кнопки. Кнопки появляются и переезжают вместе с вкладками, поэтому
  // место перепроверяется несколько раз в секунду.
  let ring = $state<{ x: number; y: number; w: number; h: number } | null>(null)
  function find() {
    for (const id of current?.at ?? []) {
      const el = document.querySelector(`[data-tour="${id}"]`)
      const r = el?.getBoundingClientRect()
      if (r && r.width > 0 && r.height > 0 && r.bottom > 0 && r.top < innerHeight) return { x: r.x, y: r.y, w: r.width, h: r.height }
    }
    return null
  }
  $effect(() => {
    if (asking || !current) {
      ring = null
      return
    }
    const tick = () => {
      const now = find()
      if (now?.x !== ring?.x || now?.y !== ring?.y || now?.w !== ring?.w || now?.h !== ring?.h) ring = now
    }
    untrack(tick)
    const timer = setInterval(tick, 250)
    return () => clearInterval(timer)
  })
</script>

<div class="tour glass" role="region" aria-label="Знакомство со столом">
  <div class="hd"><b>Знакомство со столом</b>{#if !asking && current}<span>{step + 1} из {steps.length}</span>{/if}</div>
  {#if asking}
    <p>Четыре коротких шага: герой, движение, бросок и атака. Займёт пару минут.</p>
    <div class="row"><button class="b sm primary" onclick={onStart}>Показать</button><button class="b sm ghost" onclick={onEnd}>Не нужно</button></div>
  {:else}
    <ol>
      {#each steps as s, i (i)}
        <li class:done={i < step} class:now={i === step} aria-current={i === step ? 'step' : undefined}>
          <span class="n">{#if i < step}<Icon name="check" size={12} />{:else}{i + 1}{/if}</span>
          <div>{s.text(ctx)}{#if i === step}<small>{s.hint(ctx)}</small>{/if}</div>
        </li>
      {/each}
    </ol>
    {#if current}
      <div class="row"><button class="b sm" onclick={onEnd}>Закончить</button><button class="b sm ghost" onclick={() => (step += 1)} title="Перейти к следующему шагу, не выполняя этот">Пропустить шаг</button></div>
    {:else}
      <p>Готово: основное вы уже умеете. Клавиши — по «?», обучение можно повторить из «Настроек».</p>
      <div class="row"><button class="b sm primary" onclick={onEnd}>Закончить</button></div>
    {/if}
  {/if}
</div>
{#if ring}<div class="ring" style:left="{ring.x - 4}px" style:top="{ring.y - 4}px" style:width="{ring.w + 8}px" style:height="{ring.h + 8}px" aria-hidden="true"></div>{/if}

<style>
  .tour { width: 290px; padding: 10px 12px; background: var(--panel-solid); border: 1px solid var(--brass); border-radius: 6px; box-shadow: 0 6px 20px #000a; font-size: 13px; }
  .hd { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; margin-bottom: 6px; }
  .hd b { font: 600 15px var(--serif); color: var(--brass-hi); }
  .hd span { color: var(--dim); font-size: 12px; }
  p { margin: 0 0 8px; color: var(--muted); }
  ol { list-style: none; margin: 0 0 8px; padding: 0; display: grid; gap: 5px; }
  li { display: flex; gap: 8px; color: var(--muted); }
  li.now { color: var(--text); font-weight: 600; }
  li.done { color: var(--dim); text-decoration: line-through; }
  .n { flex: none; width: 19px; height: 19px; display: grid; place-items: center; border-radius: 50%; border: 1px solid var(--line); font-size: 11.5px; }
  .now .n { border-color: var(--accent); color: #ffb27a; }
  small { display: block; margin-top: 2px; font-weight: 400; color: var(--muted); font-size: 12.5px; }
  .row { display: flex; gap: 6px; }
  .ring { position: fixed; z-index: 200; pointer-events: none; border: 2px solid var(--accent); border-radius: 7px; animation: tour-pulse 1.4s ease-in-out infinite; }
  @keyframes tour-pulse { 0%, 100% { box-shadow: 0 0 0 0 #ff640088; } 50% { box-shadow: 0 0 0 7px #ff640000, 0 0 14px #ff6400aa; } }
  @media (prefers-reduced-motion: reduce) { .ring { animation: none; } }
</style>
