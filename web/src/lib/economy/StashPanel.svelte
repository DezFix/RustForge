<!-- «Общая сумка» группы: видят и берут все, каждое действие — в летописи. -->
<script lang="ts">
  import type { StashAction } from '../protocol/dnd5e/StashAction'
  import type { TableLink, TableState } from '../table/state.svelte'
  import ItemArt from '../hero/ItemArt.svelte'
  import { askAmount } from '../ui/ask.svelte'
  import { itemArticleId } from '../wiki/art'
  import { copper, money } from './money'

  let { table, link }: { table: TableState; link: TableLink } = $props()
  const isMaster = $derived(!!table.me?.isMaster)
  const heroes = $derived(table.characters.filter((c) => !c.draft && c.sheet && (isMaster || c.owner === table.me?.id)))
  let pick = $state('')
  const hero = $derived(heroes.find((h) => h.id === pick) ?? heroes[0])
  const coins = $derived(copper(table.stash.coins))
  const own = $derived(hero ? copper(hero.sheet.coins) : 0)
  const send = (action: StashAction) => link.send({ type: 'stash', action })

  async function take(id: string, name: string, qty: number) {
    if (!hero) return
    const quantity = qty > 1 ? await askAmount(`Сколько взять: ${name}`, qty) : 1
    if (quantity) send({ kind: 'take', hero: hero.id, item: id, quantity })
  }
  async function move(kind: 'putCoins' | 'takeCoins', max: number) {
    if (!hero) return
    const gold = await askAmount(kind === 'putCoins' ? 'Сколько золотых положить' : 'Сколько золотых взять', Math.floor(max / 100))
    if (gold) send({ kind, hero: hero.id, coins: gold * 100 })
  }
</script>

<div class="stash">
  <div class="purse"><b>{coins ? money(coins) : 'Монет нет'}</b>
    <button class="b sm" disabled={!coins} title="Каждому герою поровну; неделимый остаток остаётся в сумке" onclick={() => send({ kind: 'split' })}>Разделить поровну</button>
    <button class="b sm ghost" disabled={own < 100} onclick={() => move('putCoins', own)}>Положить монеты</button>
    <button class="b sm ghost" disabled={!hero || coins < 100} onclick={() => move('takeCoins', coins)}>Взять монеты</button>
  </div>
  {#if heroes.length > 1}
    <label class="who">Берёт
      <select class="f" value={hero?.id} onchange={(e) => (pick = e.currentTarget.value)}>
        {#each heroes as h (h.id)}<option value={h.id}>{h.sheet.name}</option>{/each}
      </select>
    </label>
  {/if}
  {#each table.stash.items as it (it.id)}
    <div class="it">
      <ItemArt {link} seed={itemArticleId(it.item) || it.name} name={it.name} kind={it.kind ?? ''} asset={it.image ?? null} size={34} />
      <span>{it.name}{it.qty > 1 ? ` ×${it.qty}` : ''}</span>
      <button class="b sm" disabled={!hero} onclick={() => take(it.id, it.name, it.qty)}>Взять</button>
    </div>
  {:else}<p class="dim">Сумка пуста. Своё кладут из инвентаря: «В общую сумку».</p>{/each}
</div>

<style>
  .stash { padding: 10px; display: flex; flex-direction: column; gap: 6px; }
  .purse { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .purse b { flex: 1; font-size: 16px; color: var(--brass-hi); min-width: 110px; }
  .who { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--muted); }
  .it { display: flex; align-items: center; gap: 8px; padding: 5px 0; border-top: 1px solid #ffffff10; font-size: 13px; }
  .it span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .dim { color: var(--dim); margin: 8px 0; font-size: 12.5px; }
</style>
