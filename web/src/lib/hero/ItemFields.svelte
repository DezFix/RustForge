<script lang="ts">
  import type { ItemTemplate } from '../protocol/dnd5e/ItemTemplate'
  import type { TableLink, TableState } from '../table/state.svelte'
  import ItemArt from './ItemArt.svelte'
  import { uploadItemImage } from './items'

  let { item = $bindable(), name, link, table }: { item: ItemTemplate; name: string; link: TableLink; table: TableState } = $props()
  let busy = $state(false)

  async function upload(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    busy = true
    try {
      const asset = await uploadItemImage(file, link, table)
      if (asset) item.image = asset
    } finally {
      busy = false
    }
  }
</script>

<div class="properties">
  <label>Вид<input class="f" bind:value={item.kind} maxlength="30" list="item-kinds" /></label>
  <datalist id="item-kinds">
    {#each ['Чудесный предмет', 'Оружие', 'Доспех', 'Зелье', 'Свиток', 'Бомба'] as kind (kind)}<option value={kind}></option>{/each}
  </datalist>
  <label>Редкость
    <select class="f" bind:value={item.rarity}>
      {#each ['обычный', 'необычный', 'редкий', 'очень редкий', 'легендарный', 'артефакт'] as rarity (rarity)}<option value={rarity}>{rarity}</option>{/each}
    </select>
  </label>
  <label>Вес, фнт<input class="f" type="number" min="0" max="1000" step="0.1" value={item.weightTenths / 10}
    oninput={(e) => (item.weightTenths = Math.round((e.currentTarget.valueAsNumber || 0) * 10))} /></label>
  <label>Цена<input class="f" bind:value={item.cost} maxlength="30" placeholder="15 зм" /></label>
  <label>Урон оружия<input class="f" value={item.damage ?? ''} maxlength="60" placeholder="1d8"
    oninput={(e) => (item.damage = e.currentTarget.value || null)} /></label>
  <label>КЗ доспеха<input class="f" type="number" min="1" max="30" value={item.armor ?? ''}
    oninput={(e) => (item.armor = e.currentTarget.valueAsNumber || null)} /></label>
  <label>Бросок действия<input class="f" value={item.formula ?? ''} maxlength="60" placeholder="2d4+2"
    oninput={(e) => (item.formula = e.currentTarget.value || null)} /></label>
  <label>Эффект броска
    <select class="f" bind:value={item.effect}>
      <option value={null}>В летопись</option>
      <option value="healing">Лечение</option>
      <option value="damage">Урон</option>
    </select>
  </label>
  <label>Максимум зарядов<input class="f" type="number" min="0" max="999" value={item.maxCharges}
    oninput={(e) => (item.maxCharges = e.currentTarget.valueAsNumber || 0)} /></label>
  <label class="check"><input type="checkbox" bind:checked={item.attunement} />Требуется настройка</label>
  <label class="check"><input type="checkbox" bind:checked={item.consumable} />Расходуется при использовании</label>
  <div class="image">
    <ItemArt {link} {name} seed={name} kind={item.kind} asset={item.image} size={38} />
    <label class="b file">{busy ? 'Загрузка…' : 'Загрузить картинку'}
      <input type="file" accept="image/png,image/jpeg,image/webp" disabled={busy} onchange={upload} />
    </label>
    {#if item.image}<button type="button" class="b ghost" onclick={() => (item.image = null)}>Убрать</button>{/if}
  </div>
</div>

<style>
  .properties { display: grid; grid-template-columns: repeat(auto-fit, minmax(128px, 1fr)); gap: 8px 10px; }
  label { display: grid; gap: 4px; min-width: 0; font-size: 12px; }
  .check { display: flex; align-items: center; gap: 6px; }
  .image { display: flex; flex-wrap: wrap; grid-column: 1 / -1; align-items: center; gap: 8px; }
  .file { display: inline-flex; position: relative; cursor: pointer; }
  .file input { position: absolute; opacity: 0; inset: 0; width: 100%; cursor: pointer; }
  .file:focus-within { outline: 1px solid currentColor; }
</style>
