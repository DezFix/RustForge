<!-- Задание у мастера: цели с галочкой и глазом, награда, «Выполнено и наградить».
     Игроки видят только открытые цели и награду, если она открыта. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Quest } from '../protocol/Quest'
  import type { QuestDraft } from '../protocol/QuestDraft'
  import type { QuestGoal } from '../protocol/QuestGoal'
  import { newId, type TableLink, type TableState } from '../table/state.svelte'

  let { quest, table, link, onTitle, onDeleted }: {
    quest: Quest; table: TableState; link: TableLink
    /** Название задания — в заголовок окна. */
    onTitle: (name: string) => void
    onDeleted: () => void
  } = $props()

  $effect(() => onTitle(quest.name))

  const dnd = $derived(table.gameSystem?.id === 'dnd5e')
  const reward = $derived((quest.reward ?? {}) as { gold?: number; xp?: number })
  const heroes = $derived(table.characters.filter((c) => !c.draft))
  let fresh = $state('')
  let asking = $state(false)
  let left = $state<Record<string, boolean>>({})
  let dropping = $state(false)
  const inParty = (id: string, owner: string | null) => left[id] ?? Boolean(owner)
  const party = $derived(heroes.filter((h) => inParty(h.id, h.owner)))

  function save(patch: Partial<QuestDraft>) {
    const { name, goals, reward, rewardOpen, done } = $state.snapshot(quest) as Quest
    link.send({ type: 'saveQuest', id: quest.id, quest: { name, goals, reward, rewardOpen, done, ...patch } })
  }
  const goal = (g: QuestGoal, patch: Partial<QuestGoal>) =>
    save({ goals: quest.goals.map((x) => ({ ...$state.snapshot(x), ...(x.id === g.id ? patch : {}) })) })
  function add() {
    const text = fresh.trim()
    if (!text) return
    save({ goals: [...$state.snapshot(quest.goals), { id: newId(), text, open: false, done: false }] })
    fresh = ''
  }
  const amount = (e: Event) => Math.max(0, Math.trunc((e.currentTarget as HTMLInputElement).valueAsNumber || 0))
  function finish(ids: string[]) {
    link.send({ type: 'finishQuest', id: quest.id, heroes: ids })
    asking = false
  }
</script>

<div class="q">
  <div class="row">
    <input class="f grow title" value={quest.name} maxlength="80" aria-label="Название задания"
      onchange={(e) => { if (e.currentTarget.value.trim()) save({ name: e.currentTarget.value }); else e.currentTarget.value = quest.name }} />
    {#if quest.done}<span class="tag ok">выполнено</span>{/if}
  </div>

  {#each quest.goals as g (g.id)}
    <div class="it">
      <input type="checkbox" checked={g.done} onchange={(e) => goal(g, { done: e.currentTarget.checked })} aria-label="Выполнено: {g.text}" />
      <input class="f grow" class:done={g.done} value={g.text} maxlength="200" aria-label="Цель"
        onchange={(e) => { if (e.currentTarget.value.trim()) goal(g, { text: e.currentTarget.value }); else e.currentTarget.value = g.text }} />
      <button class="b sm" class:on={g.open} title={g.open ? 'Игроки видят эту цель' : 'Игроки об этой цели не знают'} onclick={() => goal(g, { open: !g.open })}>{g.open ? 'открыта' : 'скрыта'}</button>
      <button class="b sq ghost" title="Убрать цель" aria-label="Убрать цель: {g.text}" onclick={() => save({ goals: quest.goals.filter((x) => x.id !== g.id).map((x) => $state.snapshot(x)) })}><Icon name="close" size={12} /></button>
    </div>
  {/each}
  <form class="row" onsubmit={(e) => { e.preventDefault(); add() }}>
    <input class="f grow" bind:value={fresh} maxlength="200" placeholder="Новая цель" aria-label="Новая цель" />
    <button class="b" disabled={!fresh.trim()}>+ Цель</button>
  </form>

  {#if dnd}
    <div class="row rw">
      <span class="lbl">Награда</span>
      <label><input class="f n" type="number" min="0" max="999999" value={reward.gold ?? 0} aria-label="Награда, золотые" onchange={(e) => save({ reward: { ...reward, gold: amount(e) } })} /> зм</label>
      <label><input class="f n" type="number" min="0" max="355000" value={reward.xp ?? 0} aria-label="Награда, опыт" onchange={(e) => save({ reward: { ...reward, xp: amount(e) } })} /> опыта</label>
      <label class="c"><input type="checkbox" checked={quest.rewardOpen} onchange={(e) => save({ rewardOpen: e.currentTarget.checked })} />игроки знают</label>
    </div>
  {/if}

  {#if asking}
    <div class="pay" {@attach (el) => el.scrollIntoView({ block: 'nearest' })}>
      <b>Кого наградить</b>
      {#each heroes as h (h.id)}
        <label class="c"><input type="checkbox" checked={inParty(h.id, h.owner)} onchange={(e) => (left[h.id] = e.currentTarget.checked)} />{h.sheet.name || h.name}</label>
      {:else}<p class="hint">Готовых героев нет.</p>{/each}
      <p class="hint">Опыт делится поровну, монеты — в общую сумку.</p>
      <div class="row"><button class="b" onclick={() => (asking = false)}>Отмена</button><span class="grow"></span>
        <button class="b" onclick={() => finish([])}>Без награды</button>
        <button class="b primary" disabled={!party.length} onclick={() => finish(party.map((h) => h.id))}>Наградить: {quest.rewardText}</button></div>
    </div>
  {:else}
    <div class="row end">
      {#if dropping}
        <button class="b sm ember" onclick={() => { link.send({ type: 'deleteQuest', id: quest.id }); onDeleted() }}>Точно удалить?</button>
      {:else}<button class="b sm ghost" onclick={() => (dropping = true)}><Icon name="trash" size={13} />Удалить</button>{/if}
      <span class="grow"></span>
      {#if quest.done}<button class="b" onclick={() => save({ done: false })}>Вернуть в работу</button>
      {:else}<button class="b primary" onclick={() => (quest.rewardText ? (asking = true) : finish([]))}>{quest.rewardText ? 'Выполнено и наградить' : 'Выполнено'}</button>{/if}
    </div>
  {/if}
</div>

<style>
  .q { display: flex; flex-direction: column; gap: 8px; padding: 10px; }
  .row, .it { display: flex; align-items: center; gap: 8px; }
  .rw { flex-wrap: wrap; }
  .rw label { display: inline-flex; flex-direction: row; align-items: center; gap: 5px; font-size: 13px; }
  .grow { flex: 1; min-width: 0; }
  .title { font: 600 15px var(--serif); }
  .done { text-decoration: line-through; color: var(--dim); }
  .lbl { color: var(--muted); font-size: 13px; }
  .n { width: 78px; text-align: center; }
  .c { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; }
  .pay { display: flex; flex-direction: column; gap: 6px; padding: 8px 10px; border: 1px solid var(--accent); border-radius: 4px; }
  .hint { margin: 0; color: var(--dim); font-size: 12px; }
  .end { border-top: 1px solid var(--line); padding-top: 8px; }
</style>
