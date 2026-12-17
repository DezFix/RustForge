<!-- «Случайный НПЦ» (макет table-real-games.html): роль, народ, пол — и готовый
     персонаж. Создаётся обычной заготовкой НПЦ, дальше правится как любая. -->
<script lang="ts">
    import Medallion from './Medallion.svelte'
  import type { NpcSheet } from '../protocol/dnd5e/NpcSheet'
  import { newId, type TableLink, type TableState } from '../table/state.svelte'
  import { FOLKS, ROLES, TRADES, kindOf, needsPrice, randomGoods, randomName, randomNpc, roleOf, tradeOf, type Trade, type Folk, type RandomNpc, type Role, type Sex } from './randomNpc'

  let { table, link, onOpen }: {
    table: TableState; link: TableLink
    /** Открыть лист созданного НПЦ. */
    onOpen: (id: string) => void
  } = $props()

  let role = $state<Role>('innkeeper')
  let folk = $state<Folk | ''>('')
  let sex = $state<Sex | ''>('')
  let npc = $state<RandomNpc>(randomNpc('innkeeper', '', ''))
  let made = $state('')
  let trade = $state<Trade>('grocer')
  let goods = $state<NpcSheet['goods']>([])
  let busy = $state(false)

  const stat = $derived(roleOf(npc.role).stat)
  // Числа — у существа бестиария.
  const creature = $derived(table.wikiCache[`monster/${stat}`]?.use.token)
  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
    if (!table.wikiCache[`monster/${stat}`]) link.send({ type: 'wikiOpen', id: `monster/${stat}` })
  })

  function roll() {
    npc = randomNpc(role, folk, sex, npc, trade)
    made = ''
    stock()
  }
  function stock() {
    goods = npc.trade ? randomGoods(table.wikiCatalog ?? [], npc.trade) : []
    made = ''
  }
  // Оглавление вики пришло позже выбора торговца.
  $effect(() => {
    if (table.wikiCatalog && npc.trade && !goods?.length) stock()
  })

  async function create() {
    if (!creature || busy) return
    busy = true
    // Портрет галереи кладём в мир: заготовка и токен ссылаются на файл мира.
    let img: string | undefined
    try {
      const r = await fetch(`/portraits/${npc.face}.webp`)
      if (r.ok) img = (await link.uploadImage(await r.blob(), 'webp')) ?? undefined
    } catch {
      // Без портрета останется картинка из бестиария.
    }
    busy = false
    const merchant = npc.role === 'trader'
    const id = newId()
    const sheet: NpcSheet = { ac: creature.ac, attacks: [], merchant, goods: merchant ? (goods ?? []).map((g) => ({ ...g })) : [] }
    link.send({
      type: 'saveTemplate', id,
      template: {
        name: npc.name.slice(0, 40), size: 1, color: roleOf(npc.role).color, note: kindOf(npc).slice(0, 60), img,
        npc: { stat, resources: { hp: { current: creature.hp, max: creature.hp, temp: 0 } }, bars: ['hp'], notes: `${npc.looks}\n${npc.trait}`, data: sheet },
      },
    })
    table.flash(`НПЦ «${npc.name}» — во вкладке «Персонажи».`)
    made = id
  }
</script>

<div class="pad">
  <div class="row">
    {#each ROLES as r (r.id)}
      <button class="b sm" class:on={role === r.id} aria-pressed={role === r.id} onclick={() => { role = r.id; roll() }}>{r.title}</button>
    {/each}
  </div>
  {#if role === 'trader'}
    <div class="row" aria-label="Вид лавки">
      {#each TRADES as t (t.id)}
        <button class="b sm" class:on={trade === t.id} aria-pressed={trade === t.id} onclick={() => { trade = t.id; roll() }}>{t.title}</button>
      {/each}
    </div>
  {/if}
  <div class="row">
    <label>Народ <select class="f" bind:value={folk} onchange={roll}><option value="">Любой</option>{#each FOLKS as f (f.id)}<option value={f.id}>{f.title}</option>{/each}</select></label>
    <label>Пол <select class="f" bind:value={sex} onchange={roll}><option value="">Любой</option><option value="m">Мужской</option><option value="f">Женский</option></select></label>
  </div>
  <div class="card">
    <Medallion portrait={{ kind: 'gallery', id: npc.face }} color={roleOf(npc.role).color} name={npc.name} {link} size={72} />
    <div>
    <div><b>{npc.name}</b> <span class="dim">{kindOf(npc)}</span></div>
    <p>{npc.looks} {npc.trait}</p>
    <small class="dim">{creature ? `КЗ ${creature.ac} · хиты ${creature.hp} · как «${creature.name}» из бестиария${npc.role === 'trader' ? ' · сразу лавка с товаром' : ''}` : 'Загружаем числа из бестиария…'}</small>
    </div>
  </div>
  <!-- Товары лавки — в своей прокрутке: кнопки внизу окна не уезжают, когда появляется список. -->
  <div class="stock">
  {#if npc.trade}
    <div class="goods" aria-label="Товары: {tradeOf(npc.trade)?.title}">
      {#each goods ?? [] as g (g.article)}
        <span>{g.name}</span><span class="dim">{g.quantity} шт.</span><span class:need={needsPrice(g)} class="dim">{needsPrice(g) ? 'нужна цена' : 'по статье'}</span>
      {/each}
    </div>
    {#if goods?.some(needsPrice)}<small class="dim">В правилах у волшебных предметов нет цены: назначьте её в листе НПЦ или в лавке, до этого товар не продаётся.</small>{/if}
  {/if}
  </div>
  <div class="row">
    <button class="b sm" onclick={roll}>↻ Другой</button>
    {#if npc.trade}<button class="b sm" onclick={stock}>Другие товары</button>{/if}
    <button class="b sm" onclick={() => { npc = { ...npc, name: randomName(npc.folk, npc.sex, npc.name) }; made = '' }}>Только имя</button>
    <span class="sp"></span>
    {#if made}<button class="b sm" onclick={() => onOpen(made)}>Открыть лист</button>
    {:else}<button class="b sm primary" disabled={busy || !creature || (npc.role === 'trader' && !table.wikiCatalog)} onclick={create}>Создать НПЦ</button>{/if}
  </div>
</div>

<style>
  .pad { padding: 10px; display: flex; flex-direction: column; gap: 10px; height: 100%; box-sizing: border-box; }
  .stock { flex: 1; min-height: 0; overflow: auto; display: flex; flex-direction: column; gap: 6px; }
  .row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  label { display: flex; align-items: center; gap: 6px; font-size: 13px; color: var(--muted); }
  label .f { width: auto; }
  .card { display: flex; gap: 12px; align-items: flex-start; border-top: 1px solid var(--line); border-bottom: 1px solid var(--line); padding: 10px 2px; min-height: 92px; }
  .card b { font: 600 17px var(--serif); }
  .card p { margin: 6px 0; color: var(--muted); }
  .dim { color: var(--dim); }
  .sp { flex: 1; }
  .goods { display: grid; grid-template-columns: 1fr auto auto; gap: 3px 14px; font-size: 13px; }
  .need { color: #ffb27a; }
</style>
