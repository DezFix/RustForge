<script lang="ts">
  import { chestOf, payoutFor, shopOf } from './data'
  import type { EconomyAction } from '../protocol/dnd5e/EconomyAction'
  import type { Token } from '../protocol/Token'
  import type { SceneObject } from '../protocol/SceneObject'
  import type { TableLink, TableState } from '../table/state.svelte'
  import Icon from '../ui/Icon.svelte'
  import ItemArt from '../hero/ItemArt.svelte'
  import ArticlePicker from './ArticlePicker.svelte'
  import { copper, money } from './money'
  import { BAG_MIME, dragTrade, readBag } from '../table/shell/catalog'

  let { token, object, table, link, manage = false, onClose }: {
    token?: Token; object?: SceneObject; table: TableState; link: TableLink; manage?: boolean; onClose?: () => void
  } = $props()
  const shop = $derived(shopOf(token))
  const chest = $derived(chestOf(object))
  const articles = $derived((table.wikiCatalog ?? []).filter((a) => a.inventoryItem))
  const heroes = $derived(table.characters.filter((c) => !c.draft))
  let heroId = $state('')
  const hero = $derived(heroes.find((c) => c.id === heroId) ?? heroes[0])
  const offers = $derived(shop?.offers ?? [])
  const funds = $derived(hero ? copper(hero.sheet.coins) : 0)
  const sellable = $derived(hero?.sheet.inventory.flatMap((item) => {
    const payout = payoutFor(shop, item.item)
    return payout == null ? [] : [{ item, payout }]
  }) ?? [])
  let article = $state('')
  let quantity = $state<number | undefined>(1)
  let price = $state<number | undefined>(0)
  let payout = $state<number | undefined>()
  let name = $state('')
  let locked = $state(false)
  let hidden = $state(false)

  $effect(() => {
    if (manage && !table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })

  $effect(() => {
    name = chest?.name ?? ''
    locked = chest?.locked ?? false
    hidden = chest?.hidden ?? false
  })

  /** Предмет из сумки брошен в окно лавки — продать одну штуку. */
  let selling = $state(false)
  const buys = (e: DragEvent) => !manage && !!shop && !!token && !!e.dataTransfer?.types.includes(BAG_MIME)
  function overShop(e: DragEvent) {
    if (!buys(e)) return
    e.preventDefault()
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
    selling = true
  }
  function sellBag(e: DragEvent) {
    selling = false
    const bag = buys(e) ? readBag(e) : null
    if (!bag || !token || !shop) return
    e.preventDefault()
    const item = heroes.find((h) => h.id === bag.actor)?.sheet.inventory.find((i) => i.id === (bag.row as { id?: string } | undefined)?.id)
    if (!item) return
    if (payoutFor(shop, item.item) == null) return table.flash(`Лавка не выкупает «${item.name}».`)
    send({ kind: 'sell', token: token.id, hero: bag.actor, item: item.id })
  }

  const send = (action: EconomyAction) => link.send({ type: 'economy', action })
  function editStock() {
    if (!article || quantity == null) return
    if (token && price != null) {
      send({ kind: 'setOffer', token: token.id, article, quantity, price, payout: payout ?? null })
    } else if (object) {
      send({ kind: 'setLoot', chest: object.id, article, quantity })
    }
  }
</script>

<section class="economy" class:bag-over={selling} aria-label={chest?.name ?? 'Магазин'} ondragover={overShop}
  ondragleave={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) selling = false }} ondrop={sellBag}>
  {#if manage}
    {#if token && !shop}
      {#if !token.character && !token.owner}
        <button class="b" onclick={() => token && send({ kind: 'setShop', token: token.id, enabled: true })}>
          <Icon name="coins" size={16} />Открыть магазин
        </button>
      {/if}
    {:else if token || chest}
      <h3><Icon name={chest ? 'chest' : 'coins'} size={18} />{chest ? 'Сундук' : 'Ассортимент'}</h3>
      {#if chest && object}
        {@const id = object.id}
        <input class="f" aria-label="Название сундука" bind:value={name} maxlength="80" />
        <div class="row">
          <label><input type="checkbox" bind:checked={hidden} /> Скрыт</label>
          <label><input type="checkbox" bind:checked={locked} /> Заперт</label>
          <button class="b" disabled={!name.trim()} onclick={() => send({ kind: 'setChest', chest: id, name, locked, hidden })}>Сохранить сундук</button>
        </div>
      {/if}
      <div class="records">
        {#each offers as offer (offer.stock.article)}
          <div class="line">
            <button class="entry" onclick={() => {
              article = offer.stock.article
              quantity = offer.stock.quantity
              price = offer.price
              payout = offer.payout ?? undefined
            }}>{offer.stock.name}<small>{offer.stock.quantity + offer.used.length} шт. · {offer.unpriced ? 'нужна цена' : money(offer.price)}{offer.payout == null ? '' : ` · выкуп ${money(offer.payout)}`}</small></button>
            <button class="b sq ghost" title="Убрать товар" aria-label={`Убрать ${offer.stock.name}`}
              onclick={() => token && send({ kind: 'removeOffer', token: token.id, article: offer.stock.article })}><Icon name="trash" size={15} /></button>
          </div>
        {/each}
        {#each chest?.loot ?? [] as stock (stock.article)}
          <div class="line">
            <button class="entry" onclick={() => { article = stock.article; quantity = stock.quantity }}>{stock.name}<small>{stock.quantity} шт.</small></button>
            <button class="b sq ghost" title="Убрать из сундука" aria-label={`Убрать ${stock.name}`}
              onclick={() => object && send({ kind: 'setLoot', chest: object.id, article: stock.article, quantity: 0 })}><Icon name="trash" size={15} /></button>
          </div>
        {/each}
      </div>
      <ArticlePicker {articles} label={token ? 'Товар' : 'Добыча'} bind:value={article} />
      <div class="numbers">
        <label>{token ? 'Новый запас' : 'Количество'}<input class="f" type="number" min="0" max="9999" bind:value={quantity} /></label>
        {#if token}
          <label>Цена, мм<input class="f" type="number" min="0" max="99999900" bind:value={price} /></label>
          <label>Выкуп, мм<input class="f" type="number" min="0" max={price ?? 0} placeholder="Нет" bind:value={payout} /></label>
        {/if}
      </div>
      <button class="b primary" disabled={!article || quantity == null || (token && price == null)} onclick={editStock}>
        Сохранить {token ? 'товар' : 'добычу'}
      </button>
      {#if token && !offers.length}
        <button class="b ghost" onclick={() => token && send({ kind: 'setShop', token: token.id, enabled: false })}>Убрать магазин</button>
      {/if}
    {/if}
  {:else if shop || chest}
    <header>
      <Icon name={chest ? 'chest' : 'coins'} size={21} />
      <h3>{chest?.name ?? token?.name}</h3>
      <button class="b sq ghost" title="Закрыть" aria-label="Закрыть витрину или сундук" onclick={onClose}><Icon name="close" size={15} /></button>
    </header>
    {#if heroes.length > 1}
      <select class="f" aria-label="Герой для торговли и добычи" value={hero?.id} onchange={(e) => (heroId = e.currentTarget.value)}>
        {#each heroes as h (h.id)}<option value={h.id}>{h.sheet.name}</option>{/each}
      </select>
    {/if}
    {#if hero}<div class="balance">{hero.sheet.name}{#if shop}<span>{money(funds)}</span>{/if}</div>
    {:else if !table.me?.isMaster}<p class="dim">Для этого нужен готовый герой.</p>{/if}
    {#if shop && token}
      {@const id = token.id}
      {#each offers as offer (offer.stock.article)}
        {@const available = offer.stock.quantity + offer.used.length}
        <div class="sale" class:grab={available > 0 && !offer.unpriced} role="listitem" draggable={available > 0 && !offer.unpriced} title={available && !offer.unpriced ? 'Перетащите на лист героя, чтобы купить' : undefined}
          ondragstart={(e) => dragTrade(e, { type: 'economy', action: { kind: 'buy', token: id, hero: '$to', article: offer.stock.article } })}>
          <ItemArt {link} seed={offer.stock.article} name={offer.stock.name} size={34} />
          <div>{offer.stock.name}<small>{available ? `${available} шт. · ${offer.unpriced ? (table.me?.isMaster ? 'нужна цена' : 'цена не назначена') : money(offer.price)}` : 'Закончился'}</small></div>
          <button class="b" disabled={!hero || !available || offer.unpriced || funds < offer.price}
            onclick={() => hero && send({ kind: 'buy', token: id, hero: hero.id, article: offer.stock.article })}>Купить</button>
        </div>
      {:else}<p class="dim">Витрина пуста.</p>{/each}
      {#if sellable.length}
        <h4>Продать из инвентаря</h4>
        {#each sellable as { item, payout } (item.id)}
          <div class="line"><span>{item.name} ×{item.qty}<small>{money(payout)}</small></span>
            <button class="b" onclick={() => hero && send({ kind: 'sell', token: id, hero: hero.id, item: item.id })}>Продать</button>
          </div>
        {/each}
      {/if}
    {:else if chest && object}
      {@const id = object.id}
      {#if chest.locked}
        <p class="dim"><Icon name="lock" size={16} /> Сундук заперт.</p>
      {:else if !chest.opened}
        <button class="b primary" disabled={!hero && !table.me?.isMaster} onclick={() => send({ kind: 'openChest', chest: id })}>Открыть сундук</button>
      {:else}
        {#each chest.loot as row (row.article)}
          <div class="sale grab" role="listitem" draggable="true" title="Перетащите на лист героя, чтобы взять"
            ondragstart={(e) => dragTrade(e, { type: 'economy', action: { kind: 'loot', chest: id, hero: '$to', article: row.article } })}>
            <ItemArt {link} seed={row.article} name={row.name} size={34} />
            <div>{row.name}<small>{row.quantity} шт.</small></div>
            <button class="b" disabled={!hero} onclick={() => hero && send({ kind: 'loot', chest: id, hero: hero.id, article: row.article })}>Взять</button>
          </div>
        {:else}<p class="dim">Сундук пуст.</p>{/each}
      {/if}
    {/if}
  {/if}
</section>

<style>
  .economy { display: grid; gap: 8px; min-width: 0; }
  header, h3, .row, .balance { display: flex; align-items: center; gap: 7px; }
  header h3 { flex: 1; }
  h3 { font: 600 19px var(--serif); color: var(--brass-hi); overflow-wrap: anywhere; }
  h4 { color: var(--brass); margin-top: 8px; font: 600 12px var(--sans); text-transform: uppercase; letter-spacing: .5px; }
  .row { flex-wrap: wrap; font-size: 13px; }
  .line, .sale { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 7px; padding: 6px 0; border-bottom: 1px solid #ffffff10; font-size: 13px; }
  .sale { grid-template-columns: auto minmax(0, 1fr) auto; }
  .grab { cursor: grab; }
  small { display: block; color: var(--muted); font: 11px var(--sans); margin-top: 2px; }
  .balance { justify-content: space-between; color: var(--muted); font: 13px var(--sans); }
  .balance span { color: var(--brass-hi); }
  .numbers { display: flex; gap: 6px; }
  .numbers label { flex: 1; min-width: 0; font-size: 11px; color: var(--muted); }
  .numbers input { width: 100%; }
  .entry { border: 0; background: none; color: var(--text); text-align: left; cursor: pointer; font: inherit; }
  .entry:hover { color: var(--brass-hi); }
</style>
