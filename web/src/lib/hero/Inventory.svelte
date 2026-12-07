<!-- Инвентарь героя: карточки, действия с экземплярами и выдача из справочника. -->
<script lang="ts">
  import { dragSlot } from '../table/shell/play.svelte'
  import type { Character } from './character'
  import type { ItemDraft } from '../wiki/item'
  import type { InventoryItem } from '../protocol/dnd5e/InventoryItem'
  import type { InventoryAction } from '../protocol/dnd5e/InventoryAction'
  import type { HeroActions } from './heroes'
  import { findItem, srd } from './srd'
  import { newId } from '../table/state.svelte'
  import Icon from '../ui/Icon.svelte'
  import ItemArt from './ItemArt.svelte'
  import ItemFields from './ItemFields.svelte'
  import { newItemTemplate, uploadItemImage } from './items'
  import { renderMarkdown } from '../wiki/markdown'
  import { itemArticleId } from '../wiki/art'
  import RecipeBook from '../economy/RecipeBook.svelte'

  let { c, actions }: { c: Character; actions: HeroActions } = $props()
  const s = $derived(c.sheet)
  const table = $derived(actions.table)
  const link = $derived(actions.link)
  const master = $derived(!!table.me?.isMaster)
  const readOnly = $derived(c.masterControlled && !master)
  const capacity = $derived(c.derived.capacity)
  const total = $derived(c.derived.carried)
  const over = $derived(total > capacity)

  let query = $state('')
  let pickQuery = $state('')
  let pick = $state('')
  let grantQuantity = $state(1)
  let selected = $state('')
  let quantity = $state(1)
  let recipient = $state('')
  let spell = $state('')
  let spend = $state(1)
  let uploading = $state(false)
  let customName = $state('')
  let customWeight = $state(1)
  let customDamage = $state('')
  let customCost = $state('')
  let customArmor = $state<number | undefined>()
  let template = $state(newItemTemplate())
  let templateName = $state('')
  let templateDescription = $state('')
  let templateVisible = $state(false)

  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })

  const norm = (v: string) => v.trim().toLocaleLowerCase('ru').replaceAll('ё', 'е')
  const srdItem = (it: InventoryItem) => it.item ? findItem(it.item) : undefined
  const categories: Record<string, string> = {
    weapon: 'Оружие', armor: 'Доспех', gear: 'Снаряжение', tool: 'Инструмент',
    ammo: 'Боеприпасы', focus: 'Фокусировка', pack: 'Набор',
  }
  const kindOf = (it: InventoryItem) => it.kind ?? categories[srdItem(it)?.kind ?? ''] ?? ''
  const canEquip = (it: InventoryItem) => !!(srdItem(it)?.weapon || srdItem(it)?.armor || it.damage || it.armor)
  const canUse = (it: InventoryItem) => {
    const t = it.instance?.template
    return !!t && (t.consumable || t.maxCharges > 0 || !!t.formula)
  }
  const visible = $derived(s.inventory.filter((it) =>
    norm([it.name, kindOf(it), it.instance?.template.rarity ?? ''].join(' ')).includes(norm(query)),
  ))
  const open = $derived(visible.find((it) => it.id === selected))
  const catalog = $derived((table.wikiCatalog ?? []).filter((a) => a.inventoryItem
    && norm(`${a.title} ${a.subtitle}`).includes(norm(pickQuery))))
  const articles = $derived(new Map((table.wikiCatalog ?? []).filter((a) => a.inventoryItem).map((a) => [a.id, a])))
  const receivers = $derived(table.heroes.filter((h) => h.id !== c.id))

  function send(action: InventoryAction) {
    if (readOnly) return
    link.send({ type: 'inventory', hero: c.id, action })
  }
  function selectItem(id: string) {
    selected = selected === id ? '' : id
    recipient = ''
    quantity = 1
    spend = 1
    spell = ''
  }
  function useItem(id: string) {
    send({ kind: 'use', item: id, spell: null, charges: spend || 1 })
    spend = 1
  }
  function addCustom() {
    if (!customName.trim()) return
    send({
      kind: 'addCustom', name: customName, weight: customWeight ?? 0, cost: customCost,
      damage: customDamage.trim() || null, armor: customArmor ?? null,
    })
    customName = ''
    customDamage = ''
    customCost = ''
    customArmor = undefined
  }
  function createTemplate() {
    if (!templateName.trim() || !template.kind.trim()) return
    const draft: ItemDraft = {
      title: templateName, body: templateDescription, summary: '', section: 'homebrew',
      visible: templateVisible, item: { ...template },
    }
    link.send({ type: 'wikiSave', id: `world/${newId()}`, draft })
    template = newItemTemplate()
    templateName = ''
    templateDescription = ''
  }
  function stats(it: InventoryItem) {
    const src = srdItem(it)
    const parts: string[] = []
    if (src?.weapon) parts.push(`${src.weapon.damage} ${src.weapon.damageType}`)
    else if (src?.armor) parts.push(`КЗ ${src.armor.base}`)
    else if (it.damage) parts.push(it.damage)
    else if (it.armor) parts.push(`КЗ ${it.armor}`)
    const cost = src?.cost || it.cost
    if (cost) parts.push(cost)
    const weight = (src?.weight ?? it.weight ?? 0) * it.qty
    if (weight > 0) parts.push(`${weight.toFixed(1)} фнт`)
    return parts.join(' · ')
  }
  async function upload(e: Event, item: string) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    uploading = true
    try {
      const asset = await uploadItemImage(file, link, table)
      if (asset) send({ kind: 'image', item, asset })
    } finally {
      uploading = false
    }
  }
</script>

<div class="inv">
  <div class="top">
    <span class="cap" class:over>Вес {total.toFixed(1)} / {capacity} фнт</span>
    <span class="coins">◉ {s.coins.gp} зм · {s.coins.sp} см · {s.coins.cp} мм</span>
    <label class="find"><Icon name="search" size={14} /><input class="f" aria-label="Поиск по инвентарю" placeholder="Поиск по инвентарю" bind:value={query} /></label>
  </div>

  <div class="grid">
    {#each visible as it (it.id)}
      {@const meta = it.instance}
      {@const seed = itemArticleId(it.item) ?? it.id}
      <div class="slot" class:on={it.equipped} draggable={canUse(it)} role="listitem"
        ondragstart={(e) => canUse(it) && dragSlot(e, { kind: 'item', hero: c.id, item: it.id, name: it.name })}>
        <ItemArt {link} {seed} kind={kindOf(it)} name={it.name} asset={it.image ?? articles.get(seed)?.art?.asset} />
        <div class="info">
          <div class="nm" title={it.name}>{it.name}{it.qty > 1 ? ` ×${it.qty}` : ''}</div>
          <div class="st">{[meta?.template.rarity, stats(it)].filter(Boolean).join(' · ')}</div>
          {#if meta?.template.maxCharges}
            <div class="st">Заряды {meta.charges} из {meta.template.maxCharges}</div>
          {/if}
        </div>
        <div class="ctl">
          {#if !readOnly && canEquip(it)}
            <button class="eq" class:on={it.equipped} disabled={!it.equipped && !!meta?.template.attunement && !meta.attuned}
              onclick={() => send({ kind: 'equip', item: it.id, equipped: !it.equipped })}>{it.equipped ? 'Снять' : 'Надеть'}</button>
          {/if}
          <button class="eq" aria-expanded={selected === it.id} aria-label={`Подробнее о предмете ${it.name}`}
            onclick={() => selectItem(it.id)}>Подробнее</button>
        </div>
      </div>
    {:else}
      <p class="empty">{query ? 'Подходящих предметов нет.' : 'Инвентарь пуст.'}</p>
    {/each}
  </div>

  {#if open}
    {@const item = open}
    {@const meta = item.instance}
    {@const article = articles.get(itemArticleId(item.item) ?? '')}
    <section class="detail" aria-label={item.name}>
      <strong>{item.name}</strong>
      {#if article}<button class="eq" onclick={() => (table.wikiTarget = article.id)}><Icon name="book" size={14} />Статья в вики</button>{/if}
      {#if meta?.description}<div class="description">{@html renderMarkdown(meta.description)}</div>{/if}
      {#if !readOnly}
      {#if meta?.template.attunement}
        <button class="eq" onclick={() => send({ kind: 'attune', item: item.id, attuned: !meta.attuned })}>
          {meta.attuned ? 'Снять настройку' : 'Настроиться'}
        </button>
      {/if}
      {#if meta?.template.maxCharges && master}
        <button class="eq" disabled={meta.charges >= meta.template.maxCharges}
          onclick={() => send({ kind: 'recharge', item: item.id })}>Восстановить заряды</button>
      {/if}
      {#if item.item === 'magic/spell-scroll' && master}
        <!-- Заклинание свитка выбирает мастер: из пачки вписывается один свиток. -->
        <div class="row">
          <select class="f" aria-label="Заклинание свитка" bind:value={spell}>
            <option value="">{meta?.spell ? 'Вписать другое заклинание' : 'Вписать заклинание'}</option>
            {#each srd.spells as sp (sp.id)}<option value={sp.id}>{sp.name} · {sp.level === 0 ? 'заговор' : `${sp.level} круг`}</option>{/each}
          </select>
          <button class="eq" disabled={!spell} onclick={() => { send({ kind: 'scrollSpell', item: item.id, spell }); spell = '' }}>Вписать</button>
        </div>
      {/if}
      {#if canUse(item)}
        <div class="row">
          {#if item.item === 'magic/spell-scroll' && !meta?.spell}
            <span class="dim">Заклинание ещё не вписано — это делает мастер.</span>
          {/if}
          {#if meta?.template.maxCharges && meta.charges > 1}
            <label>Потратить зарядов <input class="f number" type="number" min="1" max={meta.charges} bind:value={spend} /></label>
          {/if}
          <button class="b" disabled={(item.item === 'magic/spell-scroll' && !meta?.spell) || (!!meta?.template.attunement && !meta.attuned) || (!!meta?.template.maxCharges && (!spend || spend > meta.charges))}
            onclick={() => useItem(item.id)}>Использовать</button>
        </div>
      {/if}
      <div class="row">
        <label class="b file">{uploading ? 'Загрузка…' : 'Загрузить картинку'}
          <input type="file" accept="image/png,image/jpeg,image/webp" disabled={uploading} onchange={(e) => upload(e, item.id)} />
        </label>
        {#if item.image}<button class="eq" onclick={() => send({ kind: 'image', item: item.id, asset: null })}>Сбросить картинку</button>{/if}
      </div>
      <div class="row">
        {#if item.qty > 1}<label>Количество <input class="f number" type="number" min="1" max={item.qty} bind:value={quantity} /></label>{/if}
        <button class="eq" disabled={!quantity || quantity > item.qty}
          onclick={() => send({ kind: 'drop', item: item.id, quantity })}>{master ? 'Забрать' : 'Выбросить'}</button>
        {#if receivers.length}
          <select class="f" aria-label="Кому передать" bind:value={recipient}>
            <option value="">Кому передать</option>
            {#each receivers as h (h.id)}<option value={h.id}>{h.name}</option>{/each}
          </select>
          <button class="b" disabled={!recipient || !quantity || quantity > item.qty}
            onclick={() => send({ kind: 'transfer', item: item.id, quantity, to: recipient })}>Передать</button>
        {/if}
      </div>
      {/if}
    </section>
  {/if}

  {#if !readOnly}<details>
    <summary>Ремесло</summary>
    <RecipeBook hero={c} {table} {link} />
  </details>{/if}
  {#if !readOnly && (master || !table.economyActive)}
  <div class="add row">
    <input class="f" aria-label="Фильтр справочника" placeholder="Поиск в справочнике" bind:value={pickQuery} oninput={() => (pick = '')} />
    <select class="f catalog" aria-label="Предмет из справочника" bind:value={pick}>
      <option value="">Предмет из справочника</option>
      {#each catalog as entry (entry.id)}<option value={entry.id}>{entry.title} · {entry.subtitle}</option>{/each}
    </select>
    <input class="f number" aria-label="Количество для выдачи" type="number" min="1" max="9999" bind:value={grantQuantity} />
    <button class="b" disabled={!pick || !grantQuantity} onclick={() => send({ kind: 'add', article: pick, quantity: grantQuantity })}>
      <Icon name="plus" size={14} />{master ? 'Выдать' : 'Добавить'}
    </button>
  </div>
  {/if}
  <details>
    <summary>Свой обычный предмет</summary>
    <div class="row">
      <input class="f" aria-label="Название обычного предмета" placeholder="Название" bind:value={customName} maxlength="60" />
      <label>Вес, фнт <input class="f number" type="number" min="0" max="1000" step="0.1" bind:value={customWeight} /></label>
      <input class="f short" aria-label="Урон оружия" placeholder="Урон" bind:value={customDamage} maxlength="30" />
      <input class="f number" aria-label="КЗ доспеха" type="number" min="1" max="30" placeholder="КЗ" bind:value={customArmor} />
      <input class="f short" aria-label="Цена предмета" placeholder="Цена" bind:value={customCost} maxlength="30" />
      <button class="b" onclick={addCustom} disabled={!customName.trim()}>Добавить</button>
    </div>
  </details>
  {#if master}
    <details>
      <summary>Создать предмет мира</summary>
      <div class="template">
        <input class="f" aria-label="Название предмета мира" placeholder="Название предмета" bind:value={templateName} maxlength="80" />
        <ItemFields bind:item={template} name={templateName} {link} {table} />
        <textarea class="f" aria-label="Описание предмета мира" placeholder="Описание и правила предмета" bind:value={templateDescription}></textarea>
        <div class="row">
          <label><input type="checkbox" bind:checked={templateVisible} /> Видим игрокам</label>
          <button class="b" disabled={!templateName.trim() || !template.kind.trim()} onclick={createTemplate}>Сохранить в «Мой мир»</button>
        </div>
      </div>
    </details>
  {/if}
</div>

<style>
  .inv { margin-top: 4px; display: grid; gap: 9px; }
  .top, .row { display: flex; align-items: center; gap: 7px 11px; flex-wrap: wrap; }
  .top { justify-content: space-between; font: 13px var(--serif); color: #5a4128; }
  .cap.over { color: var(--rubric); }
  .find { display: flex; align-items: center; gap: 6px; }
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .slot { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 7px; padding: 6px 8px; border: 1px solid rgba(106, 74, 40, .45); border-radius: 4px; background: rgba(255, 250, 235, .3); }
  .slot.on { border-color: #7a1a12; box-shadow: inset 0 0 0 1px rgba(122, 26, 18, .25); }
  .nm { font: 14px var(--serif); color: #2a1608; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .st { font: 11.5px var(--serif); color: #705539; }
  .ctl { display: flex; flex-direction: column; align-items: flex-end; gap: 3px; }
  .eq { border: 1px solid #6a4a28; background: transparent; color: #5a3820; border-radius: 3px; font: 12px var(--serif); padding: 2px 7px; cursor: pointer; }
  .eq.on { background: #7a1a12; border-color: #7a1a12; color: #f3e4c8; }
  .eq:disabled { opacity: .45; cursor: default; }
  .empty { grid-column: 1 / -1; margin: 4px 0; font: italic 13px var(--serif); color: #7a6448; }
  .detail, details { color: #4a2e16; padding: 8px 10px; border: 1px solid #8e694c80; border-radius: 4px; }
  .detail { display: grid; justify-items: start; gap: 7px; }
  .description { max-height: 156px; overflow-y: auto; font: 14px/1.4 var(--serif); }
  .description :global(p) { margin: 4px 0; }
  details summary { cursor: pointer; font: 14px var(--serif); color: #6c261a; }
  details > .row, .template { margin-top: 8px; }
  .template { display: grid; gap: 8px; }
  .template textarea { min-height: 84px; }
  .inv :global(.f) { background: rgba(255, 250, 235, .45); border: 1px solid rgba(106, 74, 40, .5); color: #2a1608; height: 28px; font-size: 12.5px; }
  .catalog { width: min(260px, 100%); }
  .number { width: 58px; }
  .short { width: 68px; }
  .row .b { height: 28px; padding: 0 8px; font-size: 12.5px; }
  .file { position: relative; cursor: pointer; }
  .file input { position: absolute; opacity: 0; inset: 0; width: 100%; cursor: pointer; }
  .file:focus-within { outline: 1px solid currentColor; }
  @media (max-width: 900px) { .grid { grid-template-columns: 1fr; } }
  .dim { color: var(--dim); font-size: 12px; }
</style>
