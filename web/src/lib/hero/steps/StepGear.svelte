<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { Character } from '../character'
  import type { InventoryItem } from '../../protocol/dnd5e/InventoryItem'
  import type { InventoryAction } from '../../protocol/dnd5e/InventoryAction'
  import type { Kit } from '../../protocol/dnd5e/Kit'
  import type { HeroActions } from '../heroes'
  import { findBackground, findClass, findItem } from '../srd'

  let { c, actions }: { c: Character; actions: HeroActions } = $props()
  const s = $derived(c.sheet)
  const cl = $derived(findClass(s.class))
  const bg = $derived(findBackground(s.background))
  const starterOnly = $derived(actions.table.economyActive && !actions.table.me?.isMaster)
  let custom = $state('')

  const kitText = (k: Kit) =>
    [...k.items.map((i) => `${findItem(i.item)?.name ?? i.item}${i.qty > 1 ? ` ×${i.qty}` : ''}`), ...(k.gold ? [`${k.gold} зм`] : [])].join(', ')

  function send(action: InventoryAction) {
    actions.link.send({ type: 'inventory', hero: c.id, action })
  }
  function addCustom() {
    const name = custom.trim()
    if (!name) return
    send({ kind: 'addCustom', name, weight: 0, cost: '', damage: null, armor: null })
    custom = ''
  }
  const wearable = (it: InventoryItem) => {
    const item = findItem(it.item)
    return !!(item?.weapon || item?.armor || it.damage || it.armor)
  }
</script>

{#if cl}
  <div class="sect">Снаряжение класса «{cl.name}»</div>
  <div class="cards">
    {#each cl.equipment as k, i (k.label)}
      <button class="choice" class:on={s.classKit === i} onclick={() => actions.edit(c, { classKit: i })}>
        <b>Набор {k.label}</b><small>{kitText(k)}</small>
      </button>
    {/each}
  </div>
{/if}
{#if bg}
  <div class="sect">Снаряжение предыстории «{bg.name}»</div>
  <div class="cards">
    {#each bg.equipment as k, i (k.label)}
      <button class="choice" class:on={s.backgroundKit === i} onclick={() => actions.edit(c, { backgroundKit: i })}>
        <b>Набор {k.label}</b><small>{kitText(k)}</small>
      </button>
    {/each}
  </div>
{/if}
{#if !cl && !bg}<p class="hint">Снаряжение зависит от класса и предыстории — выберите их сначала.</p>{/if}

<div class="sect">Снаряжение героя</div>
<p class="hint">Смена набора собирает снаряжение заново. Надетые доспехи и оружие в руках считаются в КЗ и атаках.</p>
<table class="inv">
  <tbody>
    {#each s.inventory as it (it.id)}
      <tr>
        <td class="eq">
          {#if wearable(it)}
            <button class="chip" class:on={it.equipped} onclick={() => send({ kind: 'equip', item: it.id, equipped: !it.equipped })}
              title="Надето / в руках">{it.equipped ? 'надето' : 'в сумке'}</button>
          {/if}
        </td>
        <td>{it.name}<span class="dim">{findItem(it.item)?.cost ? ` · ${findItem(it.item)?.cost}` : ''}</span></td>
        <td class="q"><input class="f qty" type="number" min="1" max="9999" value={it.qty} disabled={starterOnly || !!it.instance || !it.id.startsWith('i')}
          onchange={(e) => send({ kind: 'draftQuantity', item: it.id, quantity: Math.max(1, e.currentTarget.valueAsNumber || 1) })} /></td>
        <td><button class="b ghost sq" onclick={() => send({ kind: 'drop', item: it.id, quantity: it.qty })} title="Убрать"><Icon name="trash" size={15} /></button></td>
      </tr>
    {:else}
      <tr><td colspan="4" class="hint">Пока пусто.</td></tr>
    {/each}
  </tbody>
</table>
<div class="add">
  <input class="f" placeholder="Свой предмет: верёвка, карта сокровищ…" bind:value={custom} onkeydown={(e) => e.key === 'Enter' && addCustom()} maxlength="60" />
  <button class="b" onclick={addCustom} disabled={!custom.trim()}><Icon name="plus" size={15} />Добавить</button>
</div>
<div class="coins">
  {#each [['gp', 'зм'], ['sp', 'см'], ['cp', 'мм']] as [k, label] (k)}
    <label><span>{label}</span>
      <input class="f" type="number" min="0" value={s.coins[k as 'gp']} disabled={starterOnly}
        onchange={(e) => actions.edit(c, { coins: { ...s.coins, [k]: Math.max(0, Number((e.currentTarget as HTMLInputElement).value) || 0) } })} />
    </label>
  {/each}
</div>

<style>
  .inv { width: 100%; border-collapse: collapse; font: 15px var(--serif); }
  .inv td { padding: 5px 6px; border-bottom: 1px solid var(--seam); }
  .eq { width: 90px; }
  .q { width: 90px; }
  .qty { height: 28px; width: 76px; }
  .add { display: flex; gap: 8px; margin-top: 10px; max-width: 560px; }
  .coins { display: flex; gap: 12px; margin-top: 14px; }
  .coins label { display: flex; align-items: center; gap: 6px; font: 14px var(--serif); color: var(--brass-hi); }
  .coins input { width: 100px; }
</style>
