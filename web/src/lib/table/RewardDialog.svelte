<!-- Награда за бой: опыт, добыча поверженных и монеты. Игроки видят её только
     после «Раздать». -->
<script lang="ts">
  import { locale } from '../i18n/lang'
  import Modal from '../ui/Modal.svelte'
  import type { CombatReward } from '../protocol/dnd5e/CombatReward'
  import type { TableLink, TableState } from './state.svelte'
  import ArticlePicker from '../economy/ArticlePicker.svelte'
  import ItemArt from '../hero/ItemArt.svelte'
  import { untrack } from 'svelte'

  let { reward, table, link }: { reward: CombatReward; table: TableState; link: TableLink } = $props()
  let xp = $state<Record<string, number>>({})
  let loot = $state(untrack(() => reward.loot.map((s) => ({ ...s, to: '' }))))
  let article = $state('')
  let quantity = $state<number | undefined>(1)
  let gp = $state<number | undefined>()
  let sp = $state<number | undefined>()
  let gather = $state(true)
  const total = $derived(reward.foes.reduce((sum, foe) => sum + foe.xp, 0))
  const articles = $derived((table.wikiCatalog ?? []).filter((a) => a.inventoryItem))
  const shot = $derived(reward.arrows.reduce((n, a) => n + a.shot, 0))
  const back = $derived(reward.arrows.reduce((n, a) => n + a.back, 0))
  const nameOf = (id: string) => (table.character(id)?.sheet?.name || table.character(id)?.name) || 'Безымянный герой'
  const whole = (n: number | undefined) => Math.max(0, Math.trunc(Number.isFinite(n) ? (n as number) : 0))
  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })

  function add() {
    const found = articles.find((a) => a.id === article)
    if (!found || !quantity) return
    loot.push({ article, name: found.title, quantity: Math.min(9999, Math.max(1, whole(quantity))), to: '' })
    article = ''
    quantity = 1
  }

  function finish(share: boolean) {
    const awards = reward.awards.map((award) => ({
      hero: award.hero,
      xp: Number.isFinite(xp[award.hero]) ? Math.min(999999, Math.max(0, Math.trunc(xp[award.hero]))) : award.xp,
    }))
    link.send({ type: 'progress', action: {
      kind: 'finishCombat', combat: reward.combat, awards, gather: gather && back > 0,
      loot: share ? loot.map((l) => ({ article: l.article, quantity: l.quantity, to: l.to || null })) : [],
      coins: share ? Math.min(99_999_900, whole(gp) * 100 + whole(sp) * 10) : 0,
    } })
    table.combatReward = null
  }
</script>

<Modal title="Награда за бой" width={520} onClose={() => (table.combatReward = null)}>
  <form id="reward-form" onsubmit={(e) => { e.preventDefault(); finish(true) }}>
    {#if reward.foes.length}
      <ul>
        {#each reward.foes as foe}<li>{foe.name} · {foe.xp.toLocaleString(locale)} опыта</li>{/each}
      </ul>
      <p>Всего за противников {total.toLocaleString(locale)} опыта.</p>
    {:else}
      <p class="muted">Нет побеждённых противников с наградой.</p>
    {/if}
    {#each reward.awards as award (award.hero)}
      {@const name = nameOf(award.hero)}
      <label class="share"><span>{name}</span>
        <input class="f" type="number" min="0" max="999999" value={xp[award.hero] ?? award.xp} aria-label="Опыт · {name}"
          oninput={(e) => (xp[award.hero] = e.currentTarget.valueAsNumber)} />
      </label>
    {:else}
      <p class="muted">В бою нет героев, которым можно начислить опыт.</p>
    {/each}

    <h4>Добыча</h4>
    {#each loot as l, i (l)}
      <div class="it">
        <ItemArt {link} seed={l.article} name={l.name} size={30} />
        <span class="m">{l.name}{l.quantity > 1 ? ` ×${l.quantity}` : ''}</span>
        <select class="f" aria-label="Кому: {l.name}" bind:value={l.to}>
          <option value="">Общая сумка</option>
          {#each reward.awards as a (a.hero)}<option value={a.hero}>{nameOf(a.hero)}</option>{/each}
        </select>
        <button type="button" class="b sm ghost" aria-label="Убрать: {l.name}" onclick={() => loot.splice(i, 1)}>×</button>
      </div>
    {:else}<p class="muted">Предметов нет.</p>{/each}
    <ArticlePicker {articles} label="Добавить предмет" bind:value={article} />
    <div class="row">
      <label>Сколько<input class="f" type="number" min="1" max="9999" bind:value={quantity} /></label>
      <button type="button" class="b" disabled={!article || !quantity} onclick={add}>Добавить</button>
      <span class="sp"></span>
      <label>Монеты, зм<input class="f" type="number" min="0" max="999999" bind:value={gp} /></label>
      <label>см<input class="f" type="number" min="0" max="9999" bind:value={sp} /></label>
    </div>
    {#if back}
      <label class="check"><input type="checkbox" bind:checked={gather} /> Собрать боеприпасы: {back} из {shot}</label>
      <p class="muted">По правилам за минуту после боя возвращается половина, остальные потеряны.</p>
    {/if}
  </form>
  {#snippet foot()}
    <button class="b" type="button" onclick={() => (table.combatReward = null)}>Отмена</button>
    <button class="b" type="button" onclick={() => finish(false)}>Только опыт</button>
    <button class="b primary" form="reward-form">Раздать</button>
  {/snippet}
</Modal>

<style>
  ul { padding-left: 19px; margin: 0 0 6px; }
  p { margin: 6px 0; }
  h4 { margin: 12px 0 4px; }
  .share { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 6px 0; border-top: 1px solid var(--line); }
  .share input { width: 105px; }
  .it { display: flex; align-items: center; gap: 8px; padding: 4px 0; border-top: 1px solid #ffffff10; font-size: 13px; }
  .m { flex: 1; min-width: 0; }
  .it select { width: 150px; }
  .row { display: flex; flex-wrap: wrap; align-items: end; gap: 8px; margin-top: 6px; }
  .row label { display: grid; gap: 3px; font-size: 12px; }
  .row input { width: 84px; }
  .sp { flex: 1; }
  .check { display: flex; gap: 6px; align-items: center; margin-top: 10px; font-size: 13px; }
</style>
