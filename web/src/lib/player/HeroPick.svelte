<!-- «Кем вы придёте?» — выбор героя после входа (макет: экран «Выбор героя»).
     Свои и свободные герои — на выбор, занятые другими — бледные. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import Medallion from '../hero/Medallion.svelte'
  import type { TableLink, TableState } from '../table/state.svelte'

  let {
    table,
    link,
    onPick,
  }: {
    table: TableState
    link: TableLink
    /** `id` героя, 'new' / 'random' — создать, `null` — пока без героя. */
    onPick: (choice: string | 'new' | 'random' | null) => void
  } = $props()

  const me = $derived(table.me?.id)
  /** `''` — пока без героя. */
  let choice = $state<string | null>(null)
  $effect(() => {
    // По умолчанию — свой готовый герой.
    if (choice === null) choice = table.heroes.find((h) => h.owner === me && !h.draft)?.id ?? null
  })
  const chosen = $derived(choice ? table.hero(choice) : undefined)
  const label = $derived(
    choice === 'new' ? 'Создать героя' : choice === 'random' ? 'Бросить кубы' : choice === '' ? 'Войти без героя' : chosen ? `Войти в игру: ${chosen.name}` : 'Войти в игру',
  )

  function status(h: { owner?: string | null; draft: boolean; line: string }) {
    if (h.owner && h.owner !== me) return `играет ${table.playerName(h.owner)}`
    const line = h.draft ? 'черновик' : h.line.split(' · ').slice(1, 2).join('') || h.line
    return `${line} · ${h.owner === me ? 'ваш герой' : 'свободен'}`
  }

  function enter() {
    if (choice === null) return
    if (choice === '') return onPick(null)
    const h = table.hero(choice)
    if (h && !h.owner) link.send({ type: 'claimCharacter', id: h.id })
    onPick(choice)
  }
</script>

<div class="picks">
  {#each table.heroes as h (h.id)}
    {@const taken = !!h.owner && h.owner !== me}
    <button class="pick" class:on={choice === h.id} class:busy={taken} disabled={taken} onclick={() => (choice = h.id)} ondblclick={enter}>
      <Medallion portrait={h.portrait} color={h.color} name={h.name} {link} size={76} />
      <b>{h.name}</b>
      <small>{status(h)}</small>
    </button>
  {/each}
  <button class="pick" class:on={choice === 'new'} onclick={() => (choice = 'new')}>
    <span class="ghost">+</span><b>Новый</b><small>конструктор</small>
  </button>
  <button class="pick" class:on={choice === 'random'} onclick={() => (choice = 'random')}>
    <span class="ghost"><Icon name="dice" size={30} /></span><b>Случайный</b><small>кубы решат</small>
  </button>
  <button class="pick" class:on={choice === ''} onclick={() => (choice = '')}>
    <span class="ghost">·</span><b>Пока без героя</b><small>посмотреть стол</small>
  </button>
</div>
<div class="go">
  <button class="b primary big" disabled={choice === null} onclick={enter}>{label}</button>
</div>

<style>
  .picks { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 12px; max-width: 980px; margin: 0 auto; width: 100%; }
  .pick {
    border: 1px solid var(--line); border-radius: 8px; background: var(--panel); padding: 14px; display: flex; flex-direction: column;
    align-items: center; gap: 6px; text-align: center; cursor: pointer; color: var(--text); font: inherit;
  }
  .pick:hover:not(:disabled), .pick.on { border-color: var(--accent); box-shadow: 0 0 12px #ff640033 inset; }
  .pick b { font-size: 15px; }
  .pick small { color: var(--dim); font-size: 12px; }
  .pick.busy { opacity: .5; cursor: default; }
  .ghost { width: 76px; height: 76px; border-radius: 50%; border: 2px dashed var(--brass); display: grid; place-items: center; font: 700 30px var(--serif); color: var(--brass); }
  .go { text-align: center; margin-top: 16px; }
  .big { padding: 0 30px; }
  @media (max-width: 700px) {
    .picks { grid-template-columns: repeat(2, 1fr); gap: 8px; }
    .pick { padding: 10px 6px; }
  }
</style>
