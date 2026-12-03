<!-- «Кем вы придёте?» — выбор героя после входа (экран 4 макета).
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
  let choice = $state<string | null>(null)
  $effect(() => {
    // По умолчанию — свой готовый герой.
    if (choice === null) choice = table.heroes.find((h) => h.owner === me && !h.draft)?.id ?? null
  })

  function enter() {
    if (!choice) return
    const h = table.hero(choice)
    if (h && !h.owner) link.send({ type: 'claimCharacter', id: h.id })
    onPick(choice)
  }
</script>

<div class="rub ask">Кем вы придёте?</div>
<div class="heroes">
  {#each table.heroes as h (h.id)}
    {@const taken = !!h.owner && h.owner !== me}
    <button class="hero-c" class:on={choice === h.id} class:taken disabled={taken} onclick={() => (choice = h.id)}>
      <Medallion portrait={h.portrait} color={h.color} name={h.name} {link} size={52} />
      <span class="nm">{h.name}</span>
      <small>{taken ? `занят · ${table.playerName(h.owner)}` : h.draft ? 'черновик' : h.line.split(' · ').slice(1, 2).join('') || h.line}</small>
    </button>
  {/each}
  <button class="hero-c add" class:on={choice === 'new'} onclick={() => (choice = 'new')}>
    <span class="med plus">+</span><span class="nm">Новый</span><small>конструктор</small>
  </button>
  <button class="hero-c add" class:on={choice === 'random'} onclick={() => (choice = 'random')}>
    <span class="med plus"><Icon name="dice" size={24} /></span><span class="nm">Случайный</span><small>кубы решат</small>
  </button>
</div>
<div class="center">
  <button class="b gold big" disabled={!choice} onclick={enter}>Войти в игру</button>
  <button class="b ghost" onclick={() => onPick(null)}>Пока без героя</button>
</div>

<style>
  .ask { text-align: center; margin: 18px 0 10px; font-size: 16px; }
  .heroes { display: grid; grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); gap: 10px; margin-bottom: 18px; max-height: 300px; overflow-y: auto; padding: 4px; }
  .hero-c { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 10px 4px 8px; border: 1px solid transparent; border-radius: 6px; background: rgba(255, 250, 235, .3); cursor: pointer; font-family: var(--serif); color: #2a1608; }
  .hero-c:hover:not(:disabled) { border-color: #a08a68; }
  .hero-c.on { border-color: var(--rubric); background: rgba(255, 250, 235, .6); box-shadow: 0 0 0 1px var(--rubric); }
  .hero-c.taken { opacity: .45; cursor: default; filter: grayscale(.7); }
  .nm { font-size: 15px; }
  small { font-size: 11.5px; color: #7a6448; text-align: center; line-height: 1.2; }
  .plus { width: 52px; height: 52px; --c: #6a5438; font-size: 24px; }
  .center { display: flex; justify-content: center; gap: 10px; }
  .big { height: 44px; padding: 0 36px; font-size: 17px; }
  .center .ghost { color: #7a6448; }
</style>
