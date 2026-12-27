<script lang="ts">
  import type { ItemTemplate } from '../protocol/dnd5e/ItemTemplate'
  import type { TableLink, TableState } from '../table/state.svelte'
  import ItemArt from './ItemArt.svelte'
  import { uploadItemImage } from './items'
  import { srd } from './srd'
  import { PROPS, propText } from './props'

  let { item = $bindable(), name, link, table }: { item: ItemTemplate; name: string; link: TableLink; table: TableState } = $props()
  let busy = $state(false)

  const bases = srd.items.filter((i) => i.weapon || i.armor)
  const ammo = srd.items.filter((i) => i.kind === 'ammo')
  const DICE = ['1d4', '1d6', '1d8', '1d10', '1d12', '2d6', '2d8', '3d6']
  const KINDS = PROPS.find((p) => p.id === 'resist')?.values ?? []
  let prop = $state(PROPS[0].id)
  let value = $state(PROPS[0].values[0].id)
  const values = $derived(PROPS.find((p) => p.id === prop)?.values ?? [])
  const given = $derived(item.props ?? [])
  const has = $derived(given.some((p) => p.prop === prop && p.value === value))

  function setExtra(damage: string, damageType: string) {
    item.extra = damage ? { damage, damageType } : undefined
  }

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
  <section>
    <h4>Служит как</h4>
    <div class="row">
      <label>Оружие или доспех SRD
        <select class="f" value={item.base ?? ''} onchange={(e) => (item.base = e.currentTarget.value || undefined)}>
          <option value="">Ничем из них</option>
          <optgroup label="Оружие">{#each bases.filter((i) => i.weapon) as b (b.id)}<option value={b.id}>{b.name}</option>{/each}</optgroup>
          <optgroup label="Доспехи">{#each bases.filter((i) => i.armor) as b (b.id)}<option value={b.id}>{b.name}</option>{/each}</optgroup>
        </select>
      </label>
      <label>Боеприпас
        <select class="f" value={item.ammo ?? ''} onchange={(e) => { item.ammo = e.currentTarget.value || undefined; if (!item.ammo) item.signal = undefined }}>
          <option value="">Не боеприпас</option>
          {#each ammo as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
        </select>
      </label>
      <label>Добавочный урон при попадании
        <span class="pair">
          <select class="f" aria-label="Кости добавочного урона" value={item.extra?.damage ?? ''} onchange={(e) => setExtra(e.currentTarget.value, item.extra?.damageType || 'огонь')}>
            <option value="">Нет</option>
            {#each DICE as d (d)}<option value={d}>{d.replace('d', 'к')}</option>{/each}
          </select>
          <select class="f" aria-label="Вид добавочного урона" disabled={!item.extra} value={item.extra?.damageType ?? 'огонь'} onchange={(e) => setExtra(item.extra?.damage ?? '', e.currentTarget.value)}>
            {#each KINDS as k (k.id)}<option value={k.name}>{k.name}</option>{/each}
          </select>
        </span>
      </label>
      {#if item.ammo}
        <label class="check"><input type="checkbox" checked={!!item.signal} onchange={(e) => (item.signal = e.currentTarget.checked || undefined)} />Сигнальный: свистит и не ранит</label>
      {/if}
    </div>
  </section>
  <section>
    <h4>Пока надет</h4>
    {#each given as p, i (p.prop + p.value)}
      <div class="line"><span>{propText(p)}</span>
        <button type="button" class="b sm ghost" aria-label="Убрать свойство" onclick={() => (item.props = given.filter((_, n) => n !== i))}>×</button></div>
    {:else}<p class="hint">Свойств нет.</p>{/each}
    <div class="row">
      <select class="f" aria-label="Свойство" value={prop} onchange={(e) => { prop = e.currentTarget.value; value = PROPS.find((p) => p.id === prop)?.values[0].id ?? '' }}>
        {#each PROPS as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
      </select>
      <select class="f" aria-label="Значение свойства" bind:value>
        {#each values as v (v.id)}<option value={v.id}>{v.name}</option>{/each}
      </select>
      <button type="button" class="b" disabled={has || !value || given.length >= 12} onclick={() => (item.props = [...given, { prop, value }])}>Добавить</button>
    </div>
    {#if item.attunement && given.length}<p class="hint">Работает после настройки.</p>{/if}
  </section>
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
  section { grid-column: 1 / -1; display: flex; flex-direction: column; gap: 6px; border-top: 1px solid var(--line); padding-top: 8px; }
  h4 { margin: 0; font-size: 12.5px; }
  .row { display: flex; flex-wrap: wrap; gap: 8px 10px; align-items: end; }
  .row > label:not(.check), .row > select { flex: 1 1 150px; }
  .pair { display: flex; gap: 6px; }
  .pair select { flex: 1; min-width: 0; }
  .line { display: flex; align-items: center; gap: 8px; font-size: 13px; }
  .line span { flex: 1; }
  .hint { margin: 0; color: var(--dim); font-size: 12px; }
  .check { display: flex; align-items: center; gap: 6px; }
  .image { display: flex; flex-wrap: wrap; grid-column: 1 / -1; align-items: center; gap: 8px; }
  .file { display: inline-flex; position: relative; cursor: pointer; }
  .file input { position: absolute; opacity: 0; inset: 0; width: 100%; cursor: pointer; }
  .file:focus-within { outline: 1px solid currentColor; }
</style>
